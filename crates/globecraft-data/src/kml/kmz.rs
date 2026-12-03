//! Extract the KML document from KMZ imports and write KMZ exports. The
//! extracted text takes the same guarded GeoRust path as a plain KML file.
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Decompressed size accepted for the KML document inside a KMZ. Entry headers
/// are untrusted, so the limit applies to the bytes actually inflated.
const MAX_DOCUMENT_BYTES: u64 = 128 * 1024 * 1024;

/// Return the first `.kml` entry in archive order, matching GeoRust's KMZ reader.
pub(super) fn decode(path: &str) -> Result<String, crate::Error> {
    decode_from(std::fs::File::open(path)?)
}

/// [`decode`] for an archive from any seekable source.
pub(super) fn decode_from(source: impl Read + std::io::Seek) -> Result<String, crate::Error> {
    let mut archive = ZipArchive::new(source)?;
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        if !entry.name()?.to_ascii_lowercase().ends_with(".kml") {
            continue;
        }
        let mut xml = Vec::new();
        entry.take(MAX_DOCUMENT_BYTES + 1).read_to_end(&mut xml)?;
        if xml.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(crate::Error::msg(format!(
                "KMZ document exceeds the {} MiB import limit",
                MAX_DOCUMENT_BYTES / (1024 * 1024)
            )));
        }
        return Ok(super::text_of(xml));
    }
    Err(crate::Error::msg("KMZ archive contains no KML document"))
}

/// The entry `name` of the KMZ at `path` (a picture an overlay shows), at most
/// `limit` bytes inflated.
pub(crate) fn entry(path: &str, name: &str, limit: u64) -> Result<Vec<u8>, crate::Error> {
    let mut archive = ZipArchive::new(std::fs::File::open(path)?)?;
    let name = name.replace('\\', "/");
    let entry = archive.by_name(&name)?;
    let mut bytes = Vec::new();
    entry.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(crate::Error::TooLarge { limit });
    }
    Ok(bytes)
}

/// A KMZ holding the document `xml` and `pictures` (entry name, bytes), stored as
/// they are: pictures come compressed.
pub(super) fn encode(xml: &[u8], pictures: &[(&str, &[u8])]) -> Result<Vec<u8>, crate::Error> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    archive.start_file(
        "doc.kml",
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
    )?;
    archive.write_all(xml)?;
    for (name, bytes) in pictures {
        archive.start_file(
            *name,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )?;
        archive.write_all(bytes)?;
    }
    Ok(archive.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kml::{load_kml, parse_tree, save_kml};
    use globecraft_core::language::Lang;
    use std::{fs::File, io::Read};
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    use zip::ZipArchive;

    static NEXT: AtomicU64 = AtomicU64::new(0);
    const XML: &str = r#"<kml><Document><name>Places</name><visibility>0</visibility><Folder><name>São Paulo</name><Placemark><name>A &amp; B</name><description>Notes</description><Point><coordinates>-46.6,-23.5</coordinates></Point></Placemark></Folder></Document></kml>"#;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "globecraft-kmz-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn archive(&self, entries: &[(&str, &[u8])], method: zip::CompressionMethod) -> PathBuf {
            let path = self.0.join("places.KMZ");
            let mut archive = ZipWriter::new(File::create(&path).unwrap());
            for (name, bytes) in entries {
                archive
                    .start_file(
                        *name,
                        SimpleFileOptions::default().compression_method(method),
                    )
                    .unwrap();
                archive.write_all(bytes).unwrap();
            }
            archive.finish().unwrap();
            path
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn stored_and_deflated_archives_use_the_library_reader_without_extracting_resources() {
        for method in [
            zip::CompressionMethod::Stored,
            zip::CompressionMethod::Deflated,
        ] {
            let fixture = Fixture::new();
            let path = fixture.archive(
                &[
                    ("doc.kml", XML.as_bytes()),
                    ("../outside.txt", b"not extracted"),
                    ("images/pin.png", b"not decoded"),
                ],
                method,
            );
            let places = load_kml(path.to_str().unwrap(), Lang::En).unwrap();
            assert_eq!(places.len(), 1);
            assert_eq!(places.roots[0].name(), "Places");
            assert_eq!(places.first().unwrap().name, "A & B");
            assert_eq!(places.markers(true).count(), 0);
            assert_eq!(std::fs::read_dir(&fixture.0).unwrap().count(), 1);
        }
    }

    #[test]
    fn nested_document_fallback_keeps_archive_order_and_imports_only_one_document() {
        let fixture = Fixture::new();
        let path = fixture.archive(
            &[
                ("nested/first.KML", XML.as_bytes()),
                ("doc.kml", b"invalid KML"),
            ],
            zip::CompressionMethod::Deflated,
        );
        assert_eq!(load_kml(path.to_str().unwrap(), Lang::En).unwrap().len(), 1);
    }

    #[test]
    fn kmz_export_roundtrips_the_same_tree_as_plain_kml() {
        let fixture = Fixture::new();
        let original = parse_tree(XML, Lang::En).unwrap();
        let kmz = fixture.0.join("export.kmz");
        let kml = fixture.0.join("export.kml");
        save_kml(kmz.to_str().unwrap(), &original).unwrap();
        save_kml(kml.to_str().unwrap(), &original).unwrap();
        let mut archive = ZipArchive::new(File::open(&kmz).unwrap()).unwrap();
        assert_eq!(archive.len(), 1);
        assert_eq!(
            archive.by_index(0).unwrap().compression(),
            zip::CompressionMethod::Deflated
        );
        let mut xml = String::new();
        archive
            .by_name("doc.kml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert_eq!(xml, std::fs::read_to_string(kml).unwrap());
        let loaded = load_kml(kmz.to_str().unwrap(), Lang::En).unwrap();
        assert_eq!(loaded.first(), original.first());
        assert_eq!(loaded.markers(true).count(), 0);
        std::fs::remove_file(&kmz).unwrap();
        assert!(matches!(load_kml(kmz.to_str().unwrap(), Lang::En),
            Err(crate::Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound));
    }

    #[test]
    fn kmz_export_packs_the_pictures_of_its_overlays() {
        use globecraft_core::placemark::{GroundOverlay, PlaceNode, Places};
        let fixture = Fixture::new();
        let picture = fixture.0.join("map.png");
        std::fs::write(&picture, b"picture").unwrap();
        let overlay = |name: &str, href: String| {
            PlaceNode::overlay(GroundOverlay {
                name: name.into(),
                desc: String::new(),
                href,
                corners: [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)],
                opacity: 1.0,
            })
        };
        let href = picture.to_string_lossy().into_owned();
        let places = Places {
            roots: vec![
                overlay("A", href.clone()),
                // The same picture again: one entry.
                overlay("B", href.clone()),
                overlay("Web", "https://example.org/a.png".into()),
                overlay(
                    "Lost",
                    fixture.0.join("lost.png").to_string_lossy().into_owned(),
                ),
            ],
        };
        let kmz = fixture.0.join("export.kmz");
        save_kml(kmz.to_str().unwrap(), &places).unwrap();
        let mut archive = ZipArchive::new(File::open(&kmz).unwrap()).unwrap();
        assert_eq!(archive.len(), 2);
        let mut bytes = Vec::new();
        archive
            .by_name("files/1_map.png")
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, b"picture");
        // Read back, the overlays point into the archive; the others stay.
        std::fs::remove_file(&picture).unwrap();
        let loaded = load_kml(kmz.to_str().unwrap(), Lang::En).unwrap();
        let hrefs: Vec<_> = loaded
            .overlays(false)
            .map(|(_, o)| o.href.clone())
            .collect();
        let inside = format!("{}#files/1_map.png", kmz.to_string_lossy());
        assert_eq!(
            hrefs[..3],
            [inside.clone(), inside, "https://example.org/a.png".into()]
        );
        assert!(hrefs[3].ends_with("lost.png"));
        // The original places are left as they were.
        assert_eq!(places.overlays(false).next().unwrap().1.href, href);
    }

    #[test]
    fn invalid_archives_missing_documents_and_invalid_coordinates_report_errors() {
        let fixture = Fixture::new();
        let path = fixture.archive(&[("readme.txt", b"no KML")], zip::CompressionMethod::Stored);
        assert!(
            load_kml(path.to_str().unwrap(), Lang::En)
                .unwrap_err()
                .to_string()
                .contains("no KML document")
        );
        std::fs::write(&path, b"not a ZIP archive").unwrap();
        assert!(matches!(
            load_kml(path.to_str().unwrap(), Lang::En),
            Err(crate::Error::Zip(_))
        ));
        let path = fixture.archive(&[("doc.kml", b"<kml><Placemark><Point><coordinates>bad,2</coordinates></Point></Placemark></kml>")], zip::CompressionMethod::Deflated);
        assert!(load_kml(path.to_str().unwrap(), Lang::En).is_err());
        // Not UTF-8: read as Latin-1, as older programs wrote it, instead of refused.
        let path = fixture.archive(
            &[(
                "doc.kml",
                b"<kml><Placemark><name>Z\xfcrich</name><Point><coordinates>8.54,47.37</coordinates></Point></Placemark></kml>",
            )],
            zip::CompressionMethod::Stored,
        );
        let places = load_kml(path.to_str().unwrap(), Lang::En).unwrap();
        assert_eq!(places.first().unwrap().name, "Z\u{fc}rich");
    }

    #[test]
    fn archived_documents_take_the_guarded_plain_kml_path() {
        let fixture = Fixture::new();
        // Each document panics, loops at EOF or recurses without bound when
        // handed to kml 0.14 directly.
        let empty_point = br#"<kml><Placemark><name>Empty</name><Point></Point></Placemark><Placemark><name>Kept</name><Point><coordinates>1,2</coordinates></Point></Placemark></kml>"#;
        let path = fixture.archive(
            &[("doc.kml", empty_point)],
            zip::CompressionMethod::Deflated,
        );
        let places = load_kml(path.to_str().unwrap(), Lang::En).unwrap();
        let names: Vec<_> = places.markers(false).map(|pm| pm.name.as_str()).collect();
        assert_eq!(names, ["Kept"]);

        let unclosed = b"<kml><Document><Placemark><name>Open</name><Point><coordinates>3,4</coordinates></Point>";
        let path = fixture.archive(&[("doc.kml", unclosed)], zip::CompressionMethod::Deflated);
        let places = load_kml(path.to_str().unwrap(), Lang::En).unwrap();
        assert_eq!(places.first().unwrap().name, "Open");

        let deep = format!(
            "<kml>{}<Placemark><Point><coordinates>1,2</coordinates></Point></Placemark>{}</kml>",
            "<Document>".repeat(10_000),
            "</Document>".repeat(10_000)
        );
        let path = fixture.archive(
            &[("doc.kml", deep.as_bytes())],
            zip::CompressionMethod::Deflated,
        );
        assert!(
            load_kml(path.to_str().unwrap(), Lang::En)
                .unwrap_err()
                .to_string()
                .contains("nesting")
        );
    }

    #[test]
    fn oversized_archived_documents_are_rejected_after_bounded_inflation() {
        let fixture = Fixture::new();
        let path = fixture.0.join("large.kmz");
        let mut archive = ZipWriter::new(File::create(&path).unwrap());
        archive
            .start_file(
                "doc.kml",
                SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .large_file(true),
            )
            .unwrap();
        let chunk = vec![b' '; 1024 * 1024];
        for _ in 0..=MAX_DOCUMENT_BYTES / chunk.len() as u64 {
            archive.write_all(&chunk).unwrap();
        }
        archive.finish().unwrap();
        assert!(
            load_kml(path.to_str().unwrap(), Lang::En)
                .unwrap_err()
                .to_string()
                .contains("import limit")
        );
    }
}
