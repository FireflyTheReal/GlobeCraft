//! Posters (E10): the globe laid out with its title, legend, scale and credits, saved
//! as a PNG or as a one-page A3 PDF holding that picture. The PDF takes the PNG's own
//! compressed rows (PNG's predictors, which PDF's Flate filter reads), so it needs no
//! further encoder.
use std::io::Write;
use std::path::{Path, PathBuf};

/// The PDF's page: A3 (297 × 420 mm), turned to the picture, whatever the
/// screen's size, with a 1 cm margin.
const PAGE_SHORT_POINTS: f64 = 841.89;
const PAGE_LONG_POINTS: f64 = 1190.55;
const PAGE_MARGIN_POINTS: f64 = 28.35;

/// The page (width, height) and where the picture of `width` × `height` pixels
/// stands on it (left, bottom, width, height), all in points: as large as fits
/// inside the margins, centred.
fn page_layout(width: u32, height: u32) -> ((f64, f64), [f64; 4]) {
    let page = if width >= height {
        (PAGE_LONG_POINTS, PAGE_SHORT_POINTS)
    } else {
        (PAGE_SHORT_POINTS, PAGE_LONG_POINTS)
    };
    let (room_w, room_h) = (
        page.0 - 2.0 * PAGE_MARGIN_POINTS,
        page.1 - 2.0 * PAGE_MARGIN_POINTS,
    );
    let fit = (room_w / f64::from(width.max(1))).min(room_h / f64::from(height.max(1)));
    let (w, h) = (f64::from(width) * fit, f64::from(height) * fit);
    (page, [(page.0 - w) / 2.0, (page.1 - h) / 2.0, w, h])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PosterFormat {
    Png,
    Pdf,
}

impl PosterFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Pdf => "pdf",
        }
    }
}

/// The picture (`rgb`, 3 bytes a pixel, rows top first) as PNG bytes.
fn png_bytes(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, crate::Error> {
    let mut png = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut png),
        rgb,
        width,
        height,
        image::ExtendedColorType::Rgb8,
    )
    .map_err(|error| crate::Error::msg(format!("poster PNG: {error}")))?;
    Ok(png)
}

/// The zlib stream of a PNG's `IDAT` chunks.
fn png_rows(png: &[u8]) -> Result<Vec<u8>, crate::Error> {
    let mut rows = Vec::new();
    let mut at = 8;
    while at + 8 <= png.len() {
        let length = u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]) as usize;
        let kind = &png[at + 4..at + 8];
        let data = png
            .get(at + 8..at + 8 + length)
            .ok_or_else(|| crate::Error::msg("poster PNG: cut short"))?;
        if kind == b"IDAT" {
            rows.extend_from_slice(data);
        }
        at += 12 + length;
    }
    Ok(rows)
}

/// A PDF text string: UTF-16 with its byte-order mark, in hex.
fn pdf_text(text: &str) -> String {
    let mut hex = String::from("<FEFF");
    for unit in text.encode_utf16() {
        hex.push_str(&format!("{unit:04X}"));
    }
    hex.push('>');
    hex
}

/// A one-page A3 PDF showing the picture (see [`page_layout`]).
fn pdf_bytes(width: u32, height: u32, rgb: &[u8], title: &str) -> Result<Vec<u8>, crate::Error> {
    let rows = png_rows(&png_bytes(width, height, rgb)?)?;
    let ((page_w, page_h), [left, bottom, picture_w, picture_h]) = page_layout(width, height);
    let content =
        format!("q {picture_w:.2} 0 0 {picture_h:.2} {left:.2} {bottom:.2} cm /Picture Do Q");
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    let mut object = |out: &mut Vec<u8>, head: String, stream: Option<&[u8]>| {
        offsets.push(out.len());
        let number = offsets.len();
        out.extend_from_slice(format!("{number} 0 obj\n{head}\n").as_bytes());
        if let Some(stream) = stream {
            out.extend_from_slice(b"stream\n");
            out.extend_from_slice(stream);
            out.extend_from_slice(b"\nendstream\n");
        }
        out.extend_from_slice(b"endobj\n");
    };
    object(&mut out, "<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    object(
        &mut out,
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        None,
    );
    object(
        &mut out,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] \
             /Resources << /XObject << /Picture 4 0 R >> >> /Contents 5 0 R >>"
        ),
        None,
    );
    object(
        &mut out,
        format!(
            "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} \
             /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode \
             /DecodeParms << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {width} >> \
             /Length {} >>",
            rows.len()
        ),
        Some(&rows),
    );
    object(
        &mut out,
        format!("<< /Length {} >>", content.len()),
        Some(content.as_bytes()),
    );
    object(
        &mut out,
        format!("<< /Title {} /Producer (GlobeCraft) >>", pdf_text(title)),
        None,
    );
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info {} 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1,
            offsets.len()
        )
        .as_bytes(),
    );
    Ok(out)
}

/// Writes the poster to `path` (through a temporary file beside it): the picture
/// (`rgb`, rows top first) as a PNG, or a PDF page titled `title`.
pub fn write_poster(
    path: &Path,
    width: u32,
    height: u32,
    rgb: &[u8],
    title: &str,
    format: PosterFormat,
) -> Result<PathBuf, crate::Error> {
    if rgb.len() != width as usize * height as usize * 3 {
        return Err(crate::Error::msg(
            "poster: the picture's size does not match",
        ));
    }
    let bytes = match format {
        PosterFormat::Png => png_bytes(width, height, rgb)?,
        PosterFormat::Pdf => pdf_bytes(width, height, rgb, title)?,
    };
    let partial = path.with_extension("partial");
    let mut file = std::fs::File::create(&partial)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    std::fs::rename(&partial, path)?;
    Ok(path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> (u32, u32, Vec<u8>) {
        let (width, height) = (40, 20);
        let rgb = (0..width * height)
            .flat_map(|i| [(i % 256) as u8, 100, 200])
            .collect();
        (width, height, rgb)
    }

    #[test]
    fn a_pdf_poster_holds_its_picture_with_a_true_cross_reference() {
        let (width, height, rgb) = picture();
        let pdf = pdf_bytes(width, height, &rgb, "Alps «2026»").unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));
        // Every object starts where the cross-reference table says (bytes: the
        // picture's stream is binary).
        let find = |needle: &[u8]| {
            pdf.windows(needle.len())
                .rposition(|w| w == needle)
                .unwrap()
        };
        let tail = std::str::from_utf8(&pdf[find(b"startxref\n")..]).unwrap();
        let xref_at: usize = tail.lines().nth(1).unwrap().parse().unwrap();
        assert!(pdf[xref_at..].starts_with(b"xref"));
        let table = std::str::from_utf8(&pdf[xref_at..]).unwrap();
        for (number, line) in table.lines().skip(3).take(6).enumerate() {
            let offset: usize = line[..10].parse().unwrap();
            let head = format!("{} 0 obj", number + 1);
            assert!(pdf[offset..].starts_with(head.as_bytes()), "{number}");
        }
        let text = String::from_utf8_lossy(&pdf);
        // The picture's rows are the PNG's, decoded as PNG decodes them.
        let png = png_bytes(width, height, &rgb).unwrap();
        let back = image::load_from_memory(&png).unwrap().to_rgb8();
        assert_eq!(back.as_raw(), &rgb);
        assert!(text.contains(&format!("/Length {}", png_rows(&png).unwrap().len())));
        assert!(text.contains("/Title <FEFF0041006C"));
    }

    #[test]
    fn the_pdf_page_is_a3_turned_to_the_picture_whatever_its_size() {
        for (width, height) in [(1600, 900), (6400, 3600)] {
            let ((page_w, page_h), [left, bottom, w, h]) = page_layout(width, height);
            assert_eq!((page_w, page_h), (PAGE_LONG_POINTS, PAGE_SHORT_POINTS));
            assert!((w - (page_w - 2.0 * PAGE_MARGIN_POINTS)).abs() < 1e-6);
            assert!((left - PAGE_MARGIN_POINTS).abs() < 1e-6);
            assert!(bottom > PAGE_MARGIN_POINTS && (h / w - 900.0 / 1600.0).abs() < 1e-9);
        }
        let ((page_w, page_h), [_, bottom, _, h]) = page_layout(900, 1600);
        assert_eq!((page_w, page_h), (PAGE_SHORT_POINTS, PAGE_LONG_POINTS));
        assert!((h - (page_h - 2.0 * PAGE_MARGIN_POINTS)).abs() < 1e-6);
        assert!((bottom - PAGE_MARGIN_POINTS).abs() < 1e-6);
    }

    #[test]
    fn a_poster_is_written_whole() {
        let (width, height, rgb) = picture();
        let dir = std::env::temp_dir().join(format!("globecraft-poster-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for format in [PosterFormat::Png, PosterFormat::Pdf] {
            let path = dir.join(format!("poster.{}", format.extension()));
            write_poster(&path, width, height, &rgb, "T", format).unwrap();
            assert!(std::fs::metadata(&path).unwrap().len() > 100);
            assert!(!path.with_extension("partial").exists());
            std::fs::remove_file(path).unwrap();
        }
        assert!(
            write_poster(
                &dir.join("x.png"),
                width,
                height,
                &rgb[1..],
                "T",
                PosterFormat::Png
            )
            .is_err()
        );
    }
}
