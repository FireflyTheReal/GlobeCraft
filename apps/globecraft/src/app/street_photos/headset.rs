//! A photo in a virtual reality headset on this computer (`photo.headset`): what stands
//! around its wearer, handed to `globecraft_headset`, while the large view follows the head.
use super::large::View;
use super::{Shown, Tone};
use crate::app::App;
use eframe::egui::{self, Rect, vec2};
use glam::DVec3;
use globecraft_data::buildings::BuildingTile;
use globecraft_data::street_photos::{Photo, walk};
use globecraft_headset::{Corner, Headset, Mark, Picture, Round, State, Surface, Trouble};
use globecraft_render::panorama::around::Around;
use globecraft_render::panorama::ground::{CAMERA_HEIGHT_M, flat_look};
use globecraft_render::panorama::{self, Look, eyes};
use serde_json::{Value, json};
use std::sync::Arc;

/// The rings on the street lie this far ahead (metres), as on the phone.
const MARK_AT_M: f64 = 5.0;
/// The photo waits this long at most for the houses it is laid over (seconds).
const HOUSES_WAIT_S: f64 = 1.5;
/// What the large view shows of what the wearer sees (degrees).
const FIELD_DEG: f64 = 90.0;
/// An ordinary photo farther aside than this is brought before the wearer (degrees).
const BEFORE_EYES_DEG: f64 = 25.0;
/// Ended by the app, the headset has this long to stop using the graphics chip.
const CLOSE_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The headset and what it shows.
pub(super) struct Worn {
    headset: Headset,
    /// The last state told to the user.
    told: State,
    shown: Option<Around360>,
}

/// The photo in the headset.
struct Around360 {
    texture: egui::TextureId,
    around: Around,
    facing_deg: f64,
    marks: Option<Vec<f64>>,
}

/// The photo and what is known around it.
#[derive(Clone, Copy)]
pub(super) struct There<'a> {
    pub(super) photo: &'a Photo,
    pub(super) houses: &'a [Arc<BuildingTile>],
    /// More houses are on their way.
    pub(super) loading: bool,
    pub(super) even_light: bool,
}

impl Worn {
    /// Hands over what is new, turns the large view with the head, and gives the bearing of
    /// the way the wearer chose, if one was.
    pub(super) fn follow(
        &mut self,
        ctx: &egui::Context,
        there: There<'_>,
        shown: &mut Shown,
        view: &mut View,
    ) -> Option<f64> {
        let photo = there.photo;
        let facing = walk::facing(photo, shown.previous.as_ref(), shown.next.as_ref());
        let head = self.headset.head();
        let texture = shown.texture.id();
        if self.shown.as_ref().is_none_or(|now| now.texture != texture) {
            let now = ctx.input(|input| input.time);
            let waited = now - *shown.since.get_or_insert(now);
            if there.loading && waited < HOUSES_WAIT_S {
                ctx.request_repaint_after_secs((HOUSES_WAIT_S - waited) as f32);
                return None;
            }
            // Where nobody knows its bearing, a photo looks where the wearer does.
            let looks = head.map(|head| head.bearing_deg);
            let facing_deg = facing.or(looks).unwrap_or_default();
            let around = Around::new(there.houses, (photo.lat, photo.lon), facing_deg);
            let aside = looks.is_some_and(|looks| walk::apart(looks, facing_deg) > BEFORE_EYES_DEG);
            let ahead = (!photo.panorama && aside).then_some(facing_deg);
            if let Some(surface) = whole(photo, shown, &around, facing_deg, there.even_light) {
                self.headset.show(surface, ahead);
            }
            if let Some(sharp) = shown.sharp.as_mut().filter(|_| photo.panorama) {
                sharp.copy_pieces();
            }
            self.shown = Some(Around360 {
                texture,
                around,
                facing_deg,
                marks: None,
            });
        }
        let now = self.shown.as_mut()?;
        if let Some(sharp) = &mut shown.sharp
            && let Some(grid) = sharp.grid()
        {
            for (piece, picture) in sharp.copies.iter_mut().flat_map(std::mem::take) {
                let part = panorama::part(grid, piece);
                self.headset
                    .add(round(&now.around, now.facing_deg, part, picture));
            }
        }
        // Without its bearing nobody knows where its ways lead.
        let ways: Vec<f64> = if facing.is_some() {
            (view.ways(photo, shown).iter())
                .map(|way| way.bearing_deg)
                .collect()
        } else {
            Vec::new()
        };
        if now.marks.as_ref() != Some(&ways) {
            let mark = |&bearing_deg: &f64| Mark {
                bearing_deg,
                metres: MARK_AT_M,
                below_m: CAMERA_HEIGHT_M,
            };
            self.headset.set_marks(ways.iter().map(mark).collect());
            now.marks = Some(ways);
        }
        if let Some(head) = head.filter(|_| photo.panorama) {
            view.look = Look {
                yaw_deg: (head.bearing_deg - now.facing_deg).rem_euclid(360.0),
                pitch_deg: head.pitch_deg,
                field_deg: FIELD_DEG,
            };
        }
        let went = self.headset.went();
        if went.is_some() {
            // The headset has put them away; if no photo comes, they are to come back.
            now.marks = None;
        }
        went
    }
}

/// The whole photo on its surface.
fn whole(
    photo: &Photo,
    shown: &Shown,
    around: &Around,
    facing_deg: f64,
    even_light: bool,
) -> Option<Surface> {
    let from = &shown.details.picture;
    if from.rgba.is_empty() {
        return None;
    }
    let mut rgba = from.rgba.clone();
    if even_light {
        Tone::of(from).apply(&mut rgba);
    }
    let picture = Picture {
        width: from.width,
        height: from.height,
        rgba: Arc::new(rgba),
    };
    if photo.panorama {
        return Some(round(around, facing_deg, panorama::WHOLE, picture));
    }
    let size = vec2(from.width as f32, from.height as f32);
    let points = eyes::flat_grid(flat_look(size, shown.field_deg), size).collect();
    let cells = [eyes::FLAT_CELLS; 2];
    Some(surface(points, cells, facing_deg, picture))
}

/// A part of a 360° photo on its surface.
fn round(around: &Around, facing_deg: f64, part: Rect, picture: Picture) -> Surface {
    let (points, cells) = eyes::round_grid(around, facing_deg, part);
    Surface {
        round: Some(Round {
            middle_deg: facing_deg,
            part: [part.min.x, part.min.y, part.width(), part.height()],
        }),
        ..surface(points, cells, facing_deg, picture)
    }
}

/// Points of a photo's own frame, row after row, in the headset's: x east, y up, z south.
fn surface(
    points: Vec<(DVec3, [f32; 2])>,
    [columns, rows]: [usize; 2],
    facing_deg: f64,
    picture: Picture,
) -> Surface {
    let (sine, cosine) = facing_deg.to_radians().sin_cos();
    let corners = (points.into_iter())
        .map(|(at, place)| {
            let east = at.x * cosine + at.z * sine;
            let north = at.z * cosine - at.x * sine;
            Corner {
                at: [east as f32, at.y as f32, -north as f32],
                place,
            }
        })
        .collect();
    let side = columns as u32 + 1;
    let triangles = (0..rows as u32)
        .flat_map(|row| (0..columns as u32).map(move |column| row * side + column))
        .flat_map(|at| [at, at + 1, at + side + 1, at, at + side + 1, at + side])
        .collect();
    Surface {
        picture,
        corners,
        triangles,
        round: None,
    }
}

impl App {
    /// `photo.headset`: shows the large photo in the headset too, or no longer.
    pub(super) fn photo_in_headset(&mut self, on: Option<bool>) -> Result<Value, String> {
        let photos = &mut self.map_data.photos;
        let on = on.unwrap_or(photos.headset.is_none());
        if !on {
            photos.headset = None;
            if let Some(sharp) = shown_mut(photos).and_then(|shown| shown.sharp.as_mut()) {
                sharp.copies = None;
            }
            return Ok(json!({"on": false}));
        }
        if photos.headset.is_some() {
            return Ok(json!({"on": true}));
        }
        if !globecraft_headset::POSSIBLE {
            return Err(self.lang.text("photo-headset-no-software").to_owned());
        }
        let selected = (photos.selected.as_ref())
            .filter(|selected| selected.large)
            .ok_or("no photo is shown large (photo.near)")?;
        let ahead_deg = (selected.shown.as_ref())
            .and_then(|shown| shown.as_ref().ok())
            .and_then(|shown| selected.view.bearing_deg(&selected.photo, shown))
            .unwrap_or_default();
        let ctx = self.ctx.clone();
        photos.headset = Some(Worn {
            headset: Headset::start(ahead_deg, move || ctx.request_repaint()),
            told: State::Starting,
            shown: None,
        });
        self.status = self.lang.text("photo-headset-starting").to_owned();
        Ok(json!({"on": true}))
    }

    /// Tells how the headset gets on, and lets it go when it is over or no photo is large.
    pub(super) fn poll_headset(&mut self) {
        let photos = &mut self.map_data.photos;
        let Some(worn) = &mut photos.headset else {
            return;
        };
        let state = worn.headset.state();
        let large = (photos.selected.as_ref()).is_some_and(|selected| selected.large);
        let over = !large || matches!(state, State::Ended(_));
        if state != worn.told {
            worn.told.clone_from(&state);
            self.status = match state {
                State::Starting => return,
                State::Shown => self.lang.text("photo-headset-shown").to_owned(),
                State::Ended(None) => String::new(),
                State::Ended(Some(Trouble::NoRuntime)) => {
                    self.lang.text("photo-headset-no-software").to_owned()
                }
                State::Ended(Some(Trouble::NoHeadset)) => {
                    self.lang.text("photo-headset-missing").to_owned()
                }
                State::Ended(Some(Trouble::Other(error))) => self
                    .lang
                    .format("photo-headset-failed", &[("error", error.into())]),
            };
        }
        if over {
            let _ = self.photo_in_headset(Some(false));
        }
    }

    /// Before the program ends: the headset stops using the graphics chip.
    pub(in crate::app) fn close_headset(&mut self) {
        if let Some(worn) = self.map_data.photos.headset.take() {
            worn.headset.close(CLOSE_LIMIT);
        }
    }
}

fn shown_mut(photos: &mut super::StreetPhotoState) -> Option<&mut Shown> {
    photos.selected.as_mut()?.shown.as_mut()?.as_mut().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_stands_the_way_it_looked() {
        // A point 3 m ahead of a photo that looked east, and one 2 m to its right.
        let points = vec![
            (DVec3::new(0.0, 1.0, 3.0), [0.0; 2]),
            (DVec3::new(2.0, 0.0, 0.0), [1.0, 0.0]),
            (DVec3::ZERO, [0.0, 1.0]),
            (DVec3::ZERO, [1.0; 2]),
        ];
        let picture = Picture {
            width: 1,
            height: 1,
            rgba: Arc::new(vec![0; 4]),
        };
        let surface = surface(points, [1, 1], 90.0, picture);
        let near = |at: [f32; 3], wanted: [f32; 3]| {
            at.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-5)
        };
        assert!(near(surface.corners[0].at, [3.0, 1.0, 0.0]));
        assert!(near(surface.corners[1].at, [0.0, 0.0, 2.0]));
        assert_eq!(surface.triangles, [0, 1, 3, 0, 3, 2]);
    }

    /// Both eyes' pictures of a panorama, side by side, as the headset gets them:
    /// `GLOBECRAFT_PANORAMA=in.png GLOBECRAFT_PICTURE=out.png`.
    #[test]
    #[ignore = "draws a picture to look at"]
    fn what_the_eyes_see() {
        use globecraft_headset::paint::Painter;
        use globecraft_headset::view::{Eye, Stand};
        const SIZE: u32 = 768;
        let file = |name: &str| std::env::var(name).expect(name);
        let from = image::open(file("GLOBECRAFT_PANORAMA")).unwrap().to_rgba8();
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let mut painter = Painter::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        // Its middle looks east, along a street.
        let around = Around::new(&[], (50.9, 11.6), 90.0);
        let picture = Picture {
            width: from.width(),
            height: from.height(),
            rgba: Arc::new(from.into_raw()),
        };
        painter.add(&round(&around, 90.0, panorama::WHOLE, picture));
        let marks = [90.0, 270.0, 150.0].map(|bearing_deg| Mark {
            bearing_deg,
            metres: MARK_AT_M,
            below_m: CAMERA_HEIGHT_M,
        });
        painter.set_marks(&marks, Some((0, 0.4)));
        let turned = glam::Quat::from_rotation_x(-0.35);
        let stand = Stand::facing(glam::Vec3::ZERO, turned, 100.0);
        let mut both = image::RgbaImage::new(2 * SIZE, SIZE);
        for eye in 0..2 {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let aside = if eye == 0 { -0.032 } else { 0.032 };
            let seen = stand.seen_by(&Eye {
                at: turned * glam::Vec3::X * aside,
                turned,
                sees: [-1.1, 1.1, 1.1, -1.1],
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            let view = texture.create_view(&Default::default());
            painter.draw(&mut encoder, eye, &view, seen, 1.0);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(SIZE * SIZE * 4),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let layout = wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE * 4),
                rows_per_image: None,
            };
            let to = wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout,
            };
            encoder.copy_texture_to_buffer(texture.as_image_copy(), to, texture.size());
            queue.submit([encoder.finish()]);
            buffer.slice(..).map_async(wgpu::MapMode::Read, |_| ());
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let bytes = buffer.slice(..).get_mapped_range().unwrap().to_vec();
            let half = image::RgbaImage::from_raw(SIZE, SIZE, bytes).unwrap();
            image::imageops::replace(&mut both, &half, i64::from(eye as u32 * SIZE), 0);
        }
        both.save(file("GLOBECRAFT_PICTURE")).unwrap();
    }
}
