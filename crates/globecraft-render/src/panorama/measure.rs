//! Measuring in a street-level photo: a point of it is on the street or on a building's
//! wall, whose distance the map's buildings tell; between two points is a length, and
//! over a point is a height.
use super::around::{Around, FAR_M};
use super::ground::CAMERA_HEIGHT_M;
use glam::DVec3;

/// A second point this near over the first one (degrees aside) is on the same wall or post:
/// a height is meant.
const UPRIGHT_WITHIN_DEG: f64 = 3.0;
/// Farther than this a length is no more than a guess (metres).
const FARTHEST_M: f64 = 120.0;

/// A direction in a photo: degrees right of its middle, and up from the horizon.
pub type Toward = (f64, f64);

/// What lies between two points of a photo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub metres: f64,
    /// Along the ground, and upward.
    pub across_m: f64,
    pub up_m: f64,
    /// It is a height: the second point stands over the first.
    pub upright: bool,
    /// About how far it may be off (metres): the camera's height is a guess, and a
    /// building's place on the map a few decimetres off.
    pub within_m: f64,
}

fn direction((yaw_deg, pitch_deg): Toward) -> DVec3 {
    let (yaw, pitch) = (yaw_deg.to_radians(), pitch_deg.to_radians());
    DVec3::new(
        pitch.cos() * yaw.sin(),
        pitch.sin(),
        pitch.cos() * yaw.cos(),
    )
}

/// Measures in a photo whose middle looks `facing_deg`, by what stands `around` it.
#[derive(Clone, Copy)]
pub struct Ruler<'a> {
    pub around: &'a Around,
    pub facing_deg: f64,
}

/// A point of a photo in space.
#[derive(Clone, Copy, Debug)]
struct Point {
    /// Metres from the camera, in the photo's frame.
    at: DVec3,
    /// How far away along the ground, and the share that may be off.
    metres: f64,
    doubt: f64,
}

impl Ruler<'_> {
    /// The point seen there; `None` in the sky and where nothing is known of it.
    fn point(&self, toward: Toward) -> Option<Point> {
        let direction = direction(toward);
        let level = direction.x.hypot(direction.z).max(1e-6);
        let up = direction.y / level;
        let metres = self.around.metres(toward.0 + self.facing_deg, up);
        if metres > FARTHEST_M.min(FAR_M - 1.0) {
            return None;
        }
        let ground = up < 0.0 && CAMERA_HEIGHT_M / -up <= metres + 1e-9;
        if !ground && !self.around.known() {
            return None;
        }
        Some(Point {
            at: direction * (metres / level),
            metres,
            // A camera stands 1.6 to 2.8 m high; a wall is known to about a metre.
            doubt: if ground {
                0.2
            } else {
                (1.2 / metres).clamp(0.05, 0.4)
            },
        })
    }

    /// Whether a point can be measured from there.
    pub fn known(&self, toward: Toward) -> bool {
        self.point(toward).is_some()
    }

    /// From one point of the photo to another.
    pub fn between(&self, from: Toward, to: Toward) -> Option<Measured> {
        let start = self.point(from)?;
        let aside = ((to.0 - from.0 + 180.0).rem_euclid(360.0) - 180.0).abs();
        let upright = to.1 > from.1 && aside <= UPRIGHT_WITHIN_DEG;
        let end = if upright {
            let direction = direction(to);
            let level = direction.x.hypot(direction.z).max(1e-6);
            Point {
                at: direction * (start.metres / level),
                ..start
            }
        } else {
            self.point(to)?
        };
        let way = end.at - start.at;
        let across_m = way.x.hypot(way.z);
        let metres = if upright { way.y } else { way.length() };
        Some(Measured {
            metres,
            across_m,
            up_m: way.y,
            upright,
            within_m: metres * start.doubt.max(end.doubt),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::step::tests::house;
    use super::*;

    #[test]
    fn heights_and_lengths_come_out_as_they_stand() {
        let around = Around::new(&house(), (48.0, 11.0), 0.0);
        // The photo faces east: the house, 20 m to the north, is on its left.
        let ruler = Ruler {
            around: &around,
            facing_deg: 90.0,
        };
        let wall = around.toward(0.0)[0].metres;
        let foot = -(CAMERA_HEIGHT_M / wall).atan().to_degrees();
        let top = ((10.0 - CAMERA_HEIGHT_M) / wall).atan().to_degrees();
        let height = ruler.between((-90.0, foot), (-89.0, top)).unwrap();
        assert!(
            height.upright && (height.metres - 10.0).abs() < 0.2,
            "{height:?}"
        );
        // Along the ground from 5 m ahead to 5 m on the right.
        let near = -(CAMERA_HEIGHT_M / 5.0_f64).atan().to_degrees();
        let length = ruler.between((0.0, near), (90.0, near)).unwrap();
        assert!(!length.upright && (length.metres - 50.0_f64.sqrt()).abs() < 1e-6);
        assert!(length.within_m > 0.5 && length.within_m < 2.0);
        // The sky has no distance, and nor has a wall nobody knows.
        assert!(ruler.between((-90.0, 60.0), (0.0, near)).is_none());
        let unknown = Around::new(&[], (48.0, 11.0), 0.0);
        let ruler = Ruler {
            around: &unknown,
            facing_deg: 0.0,
        };
        assert!(!ruler.known((90.0, 5.0)) && ruler.known((90.0, -45.0)));
    }
}
