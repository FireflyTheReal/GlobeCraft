//! The photo shown as something to keep: a link to it, a place in My Places, or a picture
//! with whose it is and its licence written under it.
use super::SelectedPhoto;
use crate::app::App;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use eframe::egui;
use emath::Vec2;
use globecraft_core::view_link::{PhotoLink, ViewLink};
use globecraft_data::street_photos::dates::day;
use globecraft_data::street_photos::{Looking, PhotoDetails, PhotoSource, Picture, gather};
use globecraft_render::panorama::still::{Layer, still, stitched};
use globecraft_render::panorama::{self, Look};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// A saved view is this large (pixels), a phone's or a computer's full screen.
const VIEW_PX: (u32, u32) = (2560, 1440);
/// The strip with the credit under it: its letters' height as a share of the picture's.
const CREDIT_SHARE: f32 = 0.022;
const JPEG_QUALITY: u8 = 92;

impl SelectedPhoto {
    /// Which way one looks, degrees clockwise from north, as far as that is known.
    pub(super) fn bearing_deg(&self) -> Option<f64> {
        match &self.shown {
            Some(Ok(shown)) => self.view.bearing_deg(&self.photo, shown),
            _ => None,
        }
    }

    fn looking(&self) -> Looking {
        Looking {
            bearing_deg: self.bearing_deg(),
            yaw_deg: self.view.look.yaw_deg,
            pitch_deg: self.view.look.pitch_deg,
            field_deg: self.view.look.field_deg,
        }
    }

    /// The photo and how one looks at it, for a link; a file of this computer means
    /// nothing elsewhere.
    fn photo_link(&self) -> Option<PhotoLink> {
        let looking = self.looking();
        let photo = &self.photo;
        (photo.source != PhotoSource::Own).then(|| PhotoLink {
            source: photo.source.code().to_owned(),
            id: photo.id.to_string(),
            bearing_deg: looking.bearing_deg,
            pitch_deg: looking.pitch_deg,
            field_deg: looking.field_deg,
        })
    }

    /// A GlobeCraft link that opens the photo again.
    fn link(&self) -> String {
        let looking = self.looking();
        let photo = &self.photo;
        ViewLink {
            lat: photo.lat,
            lon: photo.lon,
            altitude_km: Some(super::figure::LANDING_ALTITUDE_KM),
            heading_deg: looking.bearing_deg.map(|deg| deg.rem_euclid(360.0)),
            photo: self.photo_link(),
            ..ViewLink::default()
        }
        .to_link()
    }
}

/// Whose a photo is, its licence, where it is held and its day.
fn credit(details: &PhotoDetails, own: &str) -> String {
    let photo = &details.photo;
    let mut parts: Vec<String> = Vec::new();
    if photo.source == PhotoSource::Own {
        parts.push(own.to_owned());
    } else {
        parts.extend(details.author.clone());
        parts.push(details.licence.clone());
        parts.push(photo.source.name().to_owned());
    }
    parts.extend(day(photo));
    parts.retain(|part| !part.trim().is_empty());
    parts.join(" · ")
}

/// `text` as a name for a file.
fn file_name(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " .-_()".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(90).collect();
    format!("{}.jpg", name.trim_end_matches(['.', ' ']))
}

/// `picture` with a strip under it that says `text`, in the font `bytes`.
fn with_credit(mut picture: Picture, text: &str, bytes: &[u8]) -> Result<Picture, String> {
    let font = FontRef::try_from_slice(bytes).map_err(|error| error.to_string())?;
    let (width, height) = (picture.width as usize, picture.height as usize);
    let wanted = (height as f32 * CREDIT_SHARE).max(12.0);
    let pad = wanted * 0.6;
    let advance = |size: f32| {
        let font = font.as_scaled(PxScale::from(size));
        text.chars()
            .map(|c| font.h_advance(font.glyph_id(c)))
            .sum::<f32>()
    };
    // A long line of names is written smaller, not cut.
    let room = width as f32 - 2.0 * pad;
    let size = wanted * (room / advance(wanted).max(1.0)).min(1.0);
    let strip = (wanted + 2.0 * pad).ceil() as usize;
    let ink = [18u8, 24, 30, 255];
    picture
        .rgba
        .extend(ink.iter().copied().cycle().take(strip * width * 4));
    let scaled = font.as_scaled(PxScale::from(size));
    let baseline = height as f32 + (strip as f32 + scaled.ascent() + scaled.descent()) / 2.0;
    let mut x = pad;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        let glyph = id.with_scale_and_position(size, ab_glyph::point(x, baseline));
        x += scaled.h_advance(id);
        let Some(outline) = font.outline_glyph(glyph) else {
            continue;
        };
        let bounds = outline.px_bounds();
        outline.draw(|dx, dy, share| {
            let (px, py) = (bounds.min.x + dx as f32, bounds.min.y + dy as f32);
            if px < 0.0 || py < height as f32 {
                return;
            }
            let (px, py) = (px as usize, py as usize);
            if px >= width || py >= height + strip {
                return;
            }
            let at = (py * width + px) * 4;
            for channel in &mut picture.rgba[at..at + 3] {
                let from = f32::from(*channel);
                *channel = (from + (235.0 - from) * share.clamp(0.0, 1.0)) as u8;
            }
        });
    }
    picture.height += strip as u32;
    Ok(picture)
}

fn write_jpeg(path: &Path, picture: &Picture) -> Result<(), String> {
    let rgb: Vec<u8> = (picture.rgba.as_chunks::<4>().0.iter())
        .flat_map(|&[r, g, b, _]| [r, g, b])
        .collect();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode(
            &rgb,
            picture.width,
            picture.height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|error| error.to_string())?;
    std::fs::write(path, out).map_err(|error| error.to_string())
}

/// What is to be saved.
struct Wanted {
    details: std::sync::Arc<PhotoDetails>,
    look: Look,
    whole: bool,
    even_light: bool,
    credit: String,
}

/// The picture to save: the sharpest there is, as large as asked for. What takes long to
/// reckon runs where `blocking` puts it.
async fn made<Job, Done>(wanted: Wanted, blocking: Job) -> Result<Picture, String>
where
    Job: FnOnce(Box<dyn FnOnce() -> Result<Picture, String> + Send>) -> Done,
    Done: Future<Output = Result<Picture, String>>,
{
    let Wanted {
        details,
        look,
        whole,
        even_light,
        credit,
    } = wanted;
    let rect = emath::Rect::from_min_size(
        emath::Pos2::ZERO,
        Vec2::new(VIEW_PX.0 as f32, VIEW_PX.1 as f32),
    );
    let round = details.photo.panorama;
    let pieces = match details.sharp.clone() {
        Some(sharp) => gather(sharp, |grid| {
            panorama::pieces(grid)
                .filter(|&piece| {
                    whole || !round || {
                        let part = panorama::part(grid, piece);
                        !panorama::mesh(look, rect, part).1.is_empty()
                    }
                })
                .collect()
        })
        .await
        .ok(),
        None => None,
    };
    let job = move || {
        let tone = even_light.then(|| panorama::tone::Tone::of(&details.picture));
        let mut picture = if round && !whole {
            let mut layers = vec![Layer::whole(&details.picture)];
            if let Some((grid, pieces)) = &pieces {
                layers.extend(pieces.iter().map(|(piece, picture)| Layer {
                    picture,
                    part: panorama::part(*grid, *piece),
                }));
            }
            still(look, VIEW_PX, &layers)
        } else {
            (pieces.as_ref())
                .and_then(|(grid, pieces)| stitched(*grid, pieces))
                .unwrap_or_else(|| details.picture.clone())
        };
        if let Some(tone) = tone {
            tone.apply(&mut picture.rgba);
        }
        with_credit(picture, &credit, crate::app::fonts::OPEN_SANS)
    };
    blocking(Box::new(job)).await
}

/// A photo being saved: where, and how it went.
pub(in crate::app) type Saving = Receiver<Result<PathBuf, String>>;

impl App {
    fn photo_shown(&self) -> Result<&SelectedPhoto, String> {
        (self.map_data.photos.selected.as_ref())
            .ok_or_else(|| "no photo is shown (photo.select)".to_owned())
    }

    /// The photo shown large, for a link to the view.
    pub(in crate::app) fn photo_link(&self) -> Option<PhotoLink> {
        (self.map_data.photos.selected.as_ref())
            .filter(|selected| selected.large)
            .and_then(SelectedPhoto::photo_link)
    }

    /// `photo.copyLink`: its service's page for everybody, looking the same way.
    pub(super) fn copy_photo_link(&mut self) -> Result<Value, String> {
        let selected = self.photo_shown()?;
        let page = selected.photo.page_looking(selected.looking());
        let (link, says) = if page.is_empty() {
            // A file of this computer: only its place means something elsewhere.
            (selected.link(), "view-link-copied-status")
        } else {
            (page, "photo-link-copied")
        };
        self.ctx.copy_text(link.clone());
        self.status = self.lang.text(says).into();
        Ok(json!({"link": link}))
    }

    /// `photo.keep`: a place where the photo was taken, with its day and links.
    pub(super) fn keep_photo(&mut self) -> Result<Value, String> {
        let selected = self.photo_shown()?;
        let photo = selected.photo.clone();
        let page = photo.page_looking(selected.looking());
        let links = [page, selected.link()];
        let street = (self.map_data.photos.coverage)
            .street(photo.lat, photo.lon)
            .map(str::to_owned)
            .or_else(|| day(&photo))
            .unwrap_or_else(|| photo.source.name().to_owned());
        let name = (self.lang).format("photo-kept-name", &[("street", street.into())]);
        let mut lines: Vec<String> = Vec::new();
        if let Some(date) = day(&photo) {
            lines.push(self.lang.format("photo-taken", &[("date", date.into())]));
        }
        lines.extend(links.into_iter().filter(|link| !link.is_empty()));
        self.run(
            "places.add",
            json!({"lat": photo.lat, "lon": photo.lon, "name": name, "description": lines.join("\n")}),
        )?;
        self.status = (self.lang).format("photo-kept", &[("name", name.clone().into())]);
        Ok(json!({"added": name}))
    }

    /// `photo.save`: asks where, and writes the picture in the background.
    pub(super) fn save_photo(&mut self, whole: bool) -> Result<Value, String> {
        let wanted = self.photo_wanted(whole)?;
        let dialog = rfd::FileDialog::new()
            .add_filter("JPEG", &["jpg", "jpeg"])
            .set_file_name(file_name(&wanted.credit))
            .set_title(self.lang.text("cmd-photo-save"));
        let Some(path) = dialog.save_file() else {
            return Ok(json!({"saved": false}));
        };
        self.write_photo(path.clone(), wanted);
        Ok(json!({"saving": path}))
    }

    /// What is saved of the photo shown.
    fn photo_wanted(&self, whole: bool) -> Result<Wanted, String> {
        let selected = self.photo_shown()?;
        let Some(Ok(shown)) = &selected.shown else {
            return Err("the photo is still loading".into());
        };
        let details = std::sync::Arc::clone(&shown.details);
        Ok(Wanted {
            credit: credit(&details, self.lang.text("photo-save-own")),
            details,
            look: selected.view.look,
            whole,
            even_light: self.settings.street_view.even_light,
        })
    }

    /// As `photo.save`, without the dialog (tests).
    #[cfg(test)]
    pub(in crate::app) fn save_shown_photo(&mut self, path: PathBuf, whole: bool) {
        let wanted = self.photo_wanted(whole).expect("a photo");
        self.write_photo(path, wanted);
    }

    fn write_photo(&mut self, path: PathBuf, wanted: Wanted) {
        let (sender, receiver) = channel();
        let ctx = self.ctx.clone();
        let handle = self.runtime.handle().clone();
        self.runtime.spawn(async move {
            let blocking = |job: Box<dyn FnOnce() -> Result<Picture, String> + Send>| {
                let done = handle.spawn_blocking(job);
                async move { done.await.map_err(|error| error.to_string())? }
            };
            let result = match made(wanted, blocking).await {
                Ok(picture) => write_jpeg(&path, &picture).map(|()| path),
                Err(error) => Err(error),
            };
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.map_data.photos.saving = Some(receiver);
    }

    /// Says how the saving went, once it is over.
    pub(super) fn poll_saved_photo(&mut self) {
        let Some(result) =
            (self.map_data.photos.saving.as_ref()).and_then(|saving| saving.try_recv().ok())
        else {
            return;
        };
        self.map_data.photos.saving = None;
        self.status = match result {
            Ok(path) => {
                let file = path.display().to_string();
                self.lang.format("photo-saved", &[("file", file.into())])
            }
            Err(error) => (self.lang).format("photo-save-error", &[("error", error.into())]),
        };
    }

    /// Opens the photo a link names, near the link's place.
    pub(in crate::app) fn open_photo_link(
        &mut self,
        link: &PhotoLink,
        place: (f64, f64),
    ) -> Result<Value, String> {
        let source = PhotoSource::from_code(&link.source)
            .filter(|source| *source != PhotoSource::Own)
            .ok_or("the link names no photo service")?;
        let photo = globecraft_data::street_photos::Photo::named(source, &link.id, place)
            .ok_or("the link's photo has no proper id")?;
        let answer = self.land_on(photo);
        if let Some(selected) = &mut self.map_data.photos.selected {
            selected.aim = Some(super::Aim {
                bearing_deg: link.bearing_deg,
                pitch_deg: link.pitch_deg,
                field_deg: Some(link.field_deg),
                place: None,
            });
        }
        Ok(answer)
    }
}

/// The menu of what can be saved; `whole` when that was picked.
pub(super) fn save_menu(ui: &mut egui::Ui, lang: globecraft_core::language::Lang) -> Option<bool> {
    let mut picked = None;
    for (id, whole) in [("photo-save-view", false), ("photo-save-whole", true)] {
        if ui.button(lang.text(id)).clicked() {
            picked = Some(whole);
            ui.close();
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_credit_stands_under_the_picture() {
        let picture = Picture {
            width: 600,
            height: 400,
            rgba: [200, 100, 50, 255].repeat(600 * 400),
        };
        let text = "Ada · CC BY-SA 4.0 · Panoramax · 2026-10-02";
        let saved = with_credit(picture.clone(), text, crate::app::fonts::OPEN_SANS).unwrap();
        assert_eq!(saved.width, 600);
        assert!(saved.height > 400 && saved.height < 450);
        assert_eq!(saved.rgba.len(), 600 * saved.height as usize * 4);
        // The photo itself is untouched, and light letters stand in the strip.
        assert_eq!(saved.rgba[..picture.rgba.len()], picture.rgba);
        let strip = &saved.rgba[picture.rgba.len()..];
        // So small most of a letter is its soft edge: what counts is that all of them are there.
        let written = strip.iter().step_by(4).filter(|&&red| red > 60).count();
        let brightest = strip.iter().step_by(4).max();
        assert!(
            written > 400 && brightest > Some(&200),
            "{written} {brightest:?}"
        );
        // A very long line of names still fits.
        assert!(with_credit(picture, &text.repeat(9), crate::app::fonts::OPEN_SANS).is_ok());
    }

    #[test]
    fn a_file_name_has_nothing_a_system_refuses() {
        assert_eq!(
            file_name("Ada/Bob · CC BY-SA 4.0 · \"Panoramax\": 2026-10-02"),
            "Ada Bob CC BY-SA 4.0 Panoramax 2026-10-02.jpg"
        );
        assert!(file_name(&"a ".repeat(400)).len() < 100);
    }
}
