//! The pictures on the ground (E5): their pictures read on the file service when an
//! overlay shows, and laid over the globe as one of the screen pictures.
use super::App;
use globecraft_core::commands::params::{AddOverlay, TransformOverlay};
use globecraft_core::placemark::{GroundOverlay, PlaceItem, PlaceNode};
use globecraft_data::files::OverlayPicture;
use globecraft_render::screen_raster::{RasterData, Sample};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use std::{collections::HashMap, sync::Arc};

/// A new picture is as wide on the ground as this share of the camera's height.
const NEW_OVERLAY_WIDTH_PER_ALTITUDE: f64 = 0.8;
/// A new picture stays this far from the poles (degrees of latitude).
const MAX_NEW_OVERLAY_LAT_DEG: f64 = 89.0;
/// The pictures `places.addOverlay` opens.
const PICTURE_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// A picture that could not be read is asked for again after this long, doubling
/// with each failure in a row up to [`MAX_PICTURE_RETRY_SECS`] (a server down for a
/// while, a file being copied).
const FIRST_PICTURE_RETRY_SECS: u64 = 30;
const MAX_PICTURE_RETRY_SECS: u64 = 3600;

/// A picture asked for, read, or that could not be read (asked again from `retry`).
enum Picture {
    Asked { failures: u32 },
    Ready(Arc<image::RgbaImage>),
    Failed { failures: u32, retry: Instant },
}

/// The pictures of the overlays shown, by their `href`.
#[derive(Default)]
pub(super) struct OverlayPictures {
    by_href: HashMap<String, Picture>,
    /// Overlays just added, made as tall as their picture once it is read.
    fit: Vec<u64>,
}

/// The corners of a box `width_km` wide centred on `(lat, lon)`, `aspect` times as
/// tall as wide.
fn box_at(lat: f64, lon: f64, width_km: f64, aspect: f64) -> [(f64, f64); 4] {
    let half_lon = width_km
        / 2.0
        / (globecraft_core::KM_PER_DEGREE * lat.to_radians().cos().max(f64::EPSILON));
    let half_lat = width_km * aspect / 2.0 / globecraft_core::KM_PER_DEGREE;
    let limit = MAX_NEW_OVERLAY_LAT_DEG;
    GroundOverlay::box_corners(
        (lat + half_lat).min(limit),
        (lat - half_lat).max(-limit),
        lon + half_lon.min(179.0),
        lon - half_lon.min(179.0),
        0.0,
    )
}

/// A picture's file chosen in a dialog.
pub(super) fn pick_picture() -> Option<String> {
    let dialog = rfd::FileDialog::new().add_filter("PNG, JPEG, WebP", &PICTURE_EXTENSIONS);
    Some(dialog.pick_file()?.to_string_lossy().into_owned())
}

impl App {
    /// The shown overlays with their pictures read, bottom first, as a screen
    /// picture's data and sample; the pictures not read yet are asked for.
    pub(super) fn ground_overlay_sample(&mut self) -> Option<(RasterData, Sample)> {
        let shown: Vec<GroundOverlay> = self
            .places
            .items
            .overlays_on(self.explorer.active)
            .map(|(_, overlay)| overlay.clone())
            .collect();
        let pictures = &mut self.places.pictures.by_href;
        // A picture whose overlays are all hidden lets its pixels go.
        pictures.retain(|href, _| shown.iter().any(|overlay| overlay.href == *href));
        let mut data = RasterData::default();
        let mut laid = Vec::new();
        for overlay in shown {
            match pictures.get(&overlay.href) {
                Some(Picture::Ready(picture)) => {
                    data = data.hold(picture.clone());
                    for (lat, lon) in overlay.corners {
                        data = data.setting(lat.to_bits()).setting(lon.to_bits());
                    }
                    data = data.setting(overlay.opacity.to_bits().into());
                    laid.push((overlay, picture.clone()));
                }
                Some(Picture::Asked { .. }) => {}
                Some(&Picture::Failed { retry, .. }) if retry > Instant::now() => {
                    self.ctx
                        .request_repaint_after(retry.saturating_duration_since(Instant::now()));
                }
                // A full file queue asks again on a later frame.
                found => {
                    let failures = match found {
                        Some(&Picture::Failed { failures, .. }) => failures,
                        _ => 0,
                    };
                    if self.files.jobs.load_overlay(overlay.href.clone()).is_ok() {
                        pictures.insert(overlay.href, Picture::Asked { failures });
                    }
                }
            }
        }
        (!laid.is_empty()).then(|| {
            (
                data,
                globecraft_render::ground_overlays::ground_overlay_sample(laid),
            )
        })
    }

    /// A picture read (or not) for the overlays showing `href`.
    pub(super) fn overlay_picture_loaded(&mut self, href: String, picture: OverlayPicture) {
        let Some(&Picture::Asked { failures }) = self.places.pictures.by_href.get(&href) else {
            return;
        };
        let picture = match picture {
            Ok(picture) => {
                self.fit_new_overlays(&href, &picture);
                Picture::Ready(picture)
            }
            Err(error) => {
                globecraft_data::log_line!("Overlay picture {href} could not be read: {error}");
                self.status = globecraft_core::language::Lang::En.format(
                    "places-overlay-picture-error",
                    &[("error", error.to_string().into())],
                );
                let wait = FIRST_PICTURE_RETRY_SECS
                    .saturating_mul(1 << failures.min(8))
                    .min(MAX_PICTURE_RETRY_SECS);
                Picture::Failed {
                    failures: failures + 1,
                    retry: Instant::now() + Duration::from_secs(wait),
                }
            }
        };
        self.places.pictures.by_href.insert(href, picture);
    }

    /// The overlays just added with `href` made as tall as `picture` for their width.
    fn fit_new_overlays(&mut self, href: &str, picture: &image::RgbaImage) {
        let aspect = f64::from(picture.height()) / f64::from(picture.width().max(1));
        for id in std::mem::take(&mut self.places.pictures.fit) {
            let Some(PlaceNode {
                item: PlaceItem::Overlay(overlay),
                ..
            }) = self.places.items.find_mut(id)
            else {
                continue;
            };
            if overlay.href != href {
                self.places.pictures.fit.push(id);
                continue;
            }
            let (south, north, west, east) = overlay.bounds();
            let centre = ((south + north) / 2.0, (west + east) / 2.0);
            let width_km =
                (east - west) * globecraft_core::KM_PER_DEGREE * centre.0.to_radians().cos();
            overlay.corners = box_at(centre.0, centre.1, width_km, aspect);
        }
    }

    /// `places.addOverlay`: a picture laid at the centre of the view, as wide as a part
    /// of the camera's height, into the selected folder; without a path, a file chosen
    /// in a dialog.
    pub(super) fn add_overlay(&mut self, p: AddOverlay) -> Result<Value, String> {
        let href = match p.path.filter(|path| !path.trim().is_empty()) {
            Some(path) => path.trim().to_owned(),
            None => match pick_picture() {
                Some(path) => path,
                None => return Ok(json!({"added": false})),
            },
        };
        let name = p
            .name
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                let last = href.rsplit(['/', '\\']).next()?;
                let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
                (!stem.is_empty()).then(|| stem.to_owned())
            })
            .unwrap_or_else(|| self.lang.text("places-overlay-fallback-name").into());
        let width_km = self.cam.alt * NEW_OVERLAY_WIDTH_PER_ALTITUDE;
        let node = PlaceNode::overlay(GroundOverlay {
            name: name.clone(),
            desc: String::new(),
            href,
            corners: box_at(self.cam.lat, self.cam.lon, width_km, 1.0),
            opacity: 1.0,
        })
        .on(self.explorer.active);
        let parent = self.places.selection.filter(|id| {
            self.places
                .items
                .find(*id)
                .is_some_and(|node| matches!(node.item, PlaceItem::Folder { link: None, .. }))
        });
        let id = node.id();
        self.places.pictures.fit.push(id);
        self.places.items.insert(parent, node);
        self.places.selection = Some(id);
        self.reveal_places();
        Ok(json!({"added": name}))
    }

    /// `places.transformOverlay`: the named or selected picture moved, scaled and turned.
    pub(super) fn transform_overlay(&mut self, p: TransformOverlay) -> Result<Value, String> {
        let id = self.path_id(p.name.as_deref())?;
        let Some(PlaceNode {
            item: PlaceItem::Overlay(overlay),
            ..
        }) = self.places.items.find_mut(id)
        else {
            return Err("select a picture on the ground in Places first".into());
        };
        let (lat, lon) = overlay.centre();
        let centre = (p.lat.unwrap_or(lat), p.lon.unwrap_or(lon));
        globecraft_core::coordinates::validate_coordinates(centre.0, centre.1)
            .map_err(|error| error.to_string())?;
        let scale = p.scale.unwrap_or(1.0);
        if !(scale.is_finite() && scale > 0.0) {
            return Err("scale must be above 0".into());
        }
        let rotate = p.rotate_deg.unwrap_or_default();
        if !rotate.is_finite() {
            return Err("rotate_deg must be a number".into());
        }
        *overlay = overlay.transformed(centre, scale, rotate);
        let (lat, lon) = overlay.centre();
        Ok(json!({"name": overlay.name, "lat": lat, "lon": lon}))
    }
}
