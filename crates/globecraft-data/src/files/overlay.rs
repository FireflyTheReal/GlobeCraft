//! The pictures laid on the ground (E5): read from a file, a KMZ's entry or the web,
//! decoded and made no larger than the screen pictures they are drawn into.
use globecraft_core::placemark::KMZ_ENTRY_MARK;
use std::sync::Arc;

/// Bytes read for one picture at most (file, archive entry or download).
pub(crate) const MAX_PICTURE_BYTES: u64 = 256 * 1024 * 1024;
/// A picture's longest side once loaded (pixels): it is drawn into screen pictures
/// at most this wide, and 4096 × 4096 RGBA holds 64 MiB.
pub const MAX_PICTURE_SIDE_PX: u32 = 4096;

/// A picture for an overlay, or why it could not be had.
pub type OverlayPicture = Result<Arc<image::RgbaImage>, crate::Error>;

pub(crate) fn is_web(href: &str) -> bool {
    href.starts_with("http://") || href.starts_with("https://")
}

/// The bytes at `href`, a file's path or `archive.kmz#entry`, at most `limit`. Names
/// written as in a web address (`a%20b.png`) are tried as they are meant, too.
pub(crate) fn read_local(href: &str, limit: u64) -> Result<Vec<u8>, crate::Error> {
    read_named(href, limit).or_else(|error| {
        let plain = percent_decoded(href).filter(|plain| plain != href);
        plain.map_or(Err(error), |plain| read_named(&plain, limit))
    })
}

fn read_named(href: &str, limit: u64) -> Result<Vec<u8>, crate::Error> {
    let lower = href.to_ascii_lowercase();
    if let Some(at) = lower.rfind(KMZ_ENTRY_MARK) {
        let split = at + KMZ_ENTRY_MARK.len();
        let archive = &href[..split - 1];
        return crate::kml::kmz_entry(archive, &href[split..], limit);
    }
    let file = std::fs::File::open(href)?;
    if file.metadata()?.len() > limit {
        return Err(crate::Error::TooLarge { limit });
    }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(file, limit), &mut bytes)?;
    Ok(bytes)
}

/// The bytes at `href`, wherever it is, at most `limit`.
pub(crate) async fn bytes_at(href: String, limit: u64) -> Result<Vec<u8>, crate::Error> {
    if is_web(&href) {
        let client = crate::http::client(crate::http::Policy::UserData)?;
        return crate::http::body(client.get(&href), limit).await;
    }
    crate::cpu::run(crate::cpu::Service::Files, move || read_local(&href, limit)).await
}

fn percent_decoded(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            let digits = std::str::from_utf8(&digits).ok()?;
            out.push(u8::from_str_radix(digits, 16).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}

/// Decoded, with its longest side at most [`MAX_PICTURE_SIDE_PX`].
fn decode(bytes: &[u8]) -> Result<image::RgbaImage, crate::Error> {
    let picture = crate::bounded::image(bytes, crate::bounded::ImageLimit::WORLD)?;
    let side = MAX_PICTURE_SIDE_PX;
    Ok(if picture.width() > side || picture.height() > side {
        picture.resize(side, side, image::imageops::FilterType::Triangle)
    } else {
        picture
    }
    .into_rgba8())
}

/// The picture at `href`: read and decoded on the file service's CPU workers, a web
/// address downloaded first.
pub(super) async fn load(href: &str) -> OverlayPicture {
    let bytes = bytes_at(href.to_owned(), MAX_PICTURE_BYTES).await?;
    let picture = crate::cpu::run(crate::cpu::Service::Files, move || decode(&bytes)).await?;
    Ok(Arc::new(picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_made_no_larger_than_the_screen_pictures() {
        let mut png = Vec::new();
        image::RgbaImage::new(MAX_PICTURE_SIDE_PX * 2, 10)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let picture = decode(&png).unwrap();
        assert_eq!(picture.width(), MAX_PICTURE_SIDE_PX);
    }

    #[test]
    fn a_picture_is_read_from_a_kmz_entry() {
        let dir =
            std::env::temp_dir().join(format!("globecraft-kmz-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("Map.KMZ");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        zip.start_file("files/a.png", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, b"picture").unwrap();
        zip.finish().unwrap();
        let href = format!("{}#files/a.png", archive.display());
        assert_eq!(read_local(&href, MAX_PICTURE_BYTES).unwrap(), b"picture");
        let missing = format!("{}#files/b.png", archive.display());
        assert!(read_local(&missing, MAX_PICTURE_BYTES).is_err());
        std::fs::remove_file(archive).unwrap();
    }
}
