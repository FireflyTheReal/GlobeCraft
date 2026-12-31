//! Street view in a cardboard viewer: a picture for each eye, and the ways on as marks on
//! the street to look at.
use super::Seen;
use crate::Globe;
use emath::{Rect, Vec2};
use glam::DVec3;
use globecraft_data::street_photos::{SharpPhoto, walk};
use globecraft_render::panorama::ground::CAMERA_HEIGHT_M;
use globecraft_render::panorama::{self, Look, eyes, ground};
use serde_json::{Value, json};

/// The marks lie this far away on the street (metres).
const MARK_AT_M: f64 = 5.0;
/// A way on is meant within this angle of where one looks (degrees).
const AHEAD_WITHIN_DEG: f64 = 50.0;

/// The head, and the screen in the viewer: `seen`'s size is the whole screen's.
#[derive(Clone, Copy)]
pub struct Head {
    pub seen: Seen,
    /// How far it leans to the right (degrees).
    pub roll_deg: f64,
    /// The screen's pixels in a millimetre.
    pub per_mm: f32,
}

impl Head {
    fn look(self) -> Look {
        self.seen.look()
    }

    fn screen(self) -> eyes::Screen {
        eyes::Screen {
            size: Vec2::new(self.seen.width, self.seen.height),
            per_mm: self.per_mm,
        }
    }
}

fn eye(right: bool) -> eyes::Eye {
    if right {
        eyes::Eye::Right
    } else {
        eyes::Eye::Left
    }
}

impl Globe {
    fn eyes(&self, head: Head) -> Option<eyes::Seen<'_>> {
        let street = self.street.as_ref()?;
        let shown = street.shown.as_ref()?;
        Some(eyes::Seen {
            look: head.look(),
            roll_deg: head.roll_deg,
            around: street.surroundings.around.as_ref()?,
            facing_deg: shown.facing().unwrap_or_default(),
        })
    }

    /// The photo (-1) or one of its pieces as an eye is to see it: triangles as
    /// `street_mesh` gives them.
    pub fn street_eye(&self, piece: i32, right: bool, head: Head) -> Vec<f32> {
        let Some(seen) = self.eyes(head) else {
            return Vec::new();
        };
        let shown = self
            .street
            .as_ref()
            .and_then(|street| street.shown.as_ref());
        let Some(shown) = shown else {
            return Vec::new();
        };
        if !shown.photo().panorama {
            if piece != super::WHOLE {
                return Vec::new();
            }
            let picture = &shown.details.picture;
            let size = Vec2::new(picture.width as f32, picture.height as f32);
            let look = ground::flat_look(size, shown.details.field_deg);
            return super::flat_mesh(&seen.flat(head.screen(), eye(right), look, size));
        }
        let part: Rect = if piece == super::WHOLE {
            panorama::WHOLE
        } else {
            let grid = shown.sharp.as_ref().and_then(SharpPhoto::grid);
            let (Some(grid), Ok(piece)) = (grid, u32::try_from(piece)) else {
                return Vec::new();
            };
            panorama::part(grid, (piece % grid.columns, piece / grid.columns))
        };
        super::flat_mesh(&seen.mesh(head.screen(), eye(right), part))
    }

    /// The ways on: each one's bearing, where the left and the right eye see its mark, and
    /// how far that is from the middle of the view (degrees).
    pub fn street_eye_marks(&self, head: Head) -> Value {
        let marks = self
            .eyes(head)
            .zip(self.street.as_ref())
            .map(|(seen, street)| {
                let (yaw, pitch) = (
                    head.seen.yaw_deg.to_radians(),
                    head.seen.pitch_deg.to_radians(),
                );
                let forward = DVec3::new(
                    pitch.cos() * yaw.sin(),
                    pitch.sin(),
                    pitch.cos() * yaw.cos(),
                );
                // Where the photo's middle is unknown, so is where its ways lead.
                let ways = (street.shown.as_ref())
                    .filter(|shown| shown.facing().is_some())
                    .map(|shown| shown.ways());
                (ways.into_iter().flatten())
                    .filter_map(|way| {
                        let yaw = (way.bearing_deg - seen.facing_deg).to_radians();
                        let at = DVec3::new(
                            yaw.sin() * MARK_AT_M,
                            -CAMERA_HEIGHT_M,
                            yaw.cos() * MARK_AT_M,
                        );
                        let [left, right] = [eyes::Eye::Left, eyes::Eye::Right]
                            .map(|eye| seen.point(head.screen(), eye, at));
                        let (left, right) = (left?, right?);
                        let off = at.normalize().dot(forward).clamp(-1.0, 1.0).acos();
                        Some(json!({
                            "bearing": way.bearing_deg, "off": off.to_degrees(),
                            "left": [left.x, left.y], "right": [right.x, right.y],
                        }))
                    })
                    .collect::<Vec<_>>()
            });
        json!({"marks": marks.unwrap_or_default()})
    }

    /// Goes on along the way nearest to `bearing_deg`, if one leads about there.
    pub fn go_ahead(&mut self, bearing_deg: f64) -> bool {
        let Some(street) = &mut self.street else {
            return false;
        };
        let ways = street.shown.as_ref().map(|shown| shown.ways());
        let to = (ways.into_iter().flatten())
            .map(|way| (walk::apart(way.bearing_deg, bearing_deg), way))
            .filter(|(aside, _)| *aside <= AHEAD_WITHIN_DEG)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, way)| way.photo);
        street.go(&self.runtime, to)
    }
}
