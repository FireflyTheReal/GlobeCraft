//! What one looks at in a 360° photo as a picture of its own, to save: drawn from the
//! sharpest pieces there are.
use super::{Look, WHOLE};
use emath::{Pos2, Rect, Vec2};
use globecraft_data::street_photos::Picture;
use rayon::prelude::*;

/// A picture and the part of the photo it shows (0 to 1 across and down).
pub struct Layer<'a> {
    pub picture: &'a Picture,
    pub part: Rect,
}

impl<'a> Layer<'a> {
    /// The whole photo.
    pub fn whole(picture: &'a Picture) -> Self {
        Self {
            picture,
            part: WHOLE,
        }
    }

    /// The colour at (`u`, `v`) of the photo; `None` outside this part of it.
    fn at(&self, u: f64, v: f64) -> Option<[f32; 3]> {
        let (width, height) = (self.picture.width as usize, self.picture.height as usize);
        let x = (u - f64::from(self.part.min.x)) / f64::from(self.part.width());
        let y = (v - f64::from(self.part.min.y)) / f64::from(self.part.height());
        if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) || width == 0 || height == 0 {
            return None;
        }
        let (x, y) = (x * width as f64 - 0.5, y * height as f64 - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (across, down) = ((x - left) as f32, (y - top) as f32);
        // The whole photo goes on past its sides.
        let round = self.part.width() >= 1.0;
        let column = |at: f64| {
            if round {
                at.rem_euclid(width as f64) as usize
            } else {
                at.clamp(0.0, width as f64 - 1.0) as usize
            }
        };
        let row = |at: f64| at.clamp(0.0, height as f64 - 1.0) as usize;
        let pixel = |x: f64, y: f64| {
            let at = 4 * (row(y) * width + column(x));
            let pixel = &self.picture.rgba[at..at + 3];
            [pixel[0], pixel[1], pixel[2]].map(f32::from)
        };
        let corners = [
            (pixel(left, top), (1.0 - across) * (1.0 - down)),
            (pixel(left + 1.0, top), across * (1.0 - down)),
            (pixel(left, top + 1.0), (1.0 - across) * down),
            (pixel(left + 1.0, top + 1.0), across * down),
        ];
        let mut colour = [0.0; 3];
        for (from, share) in corners {
            for (to, from) in colour.iter_mut().zip(from) {
                *to += from * share;
            }
        }
        Some(colour)
    }
}

/// What `look` shows of a 360° photo, `width` by `height` pixels; of `layers` the last one
/// that has a place is taken there.
pub fn still(look: Look, (width, height): (u32, u32), layers: &[Layer<'_>]) -> Picture {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(width as f32, height as f32));
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    (rgba.par_chunks_mut((width as usize * 4).max(1)))
        .enumerate()
        .for_each(|(row, pixels)| {
            for (column, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let at = Pos2::new(column as f32 + 0.5, row as f32 + 0.5);
                let (yaw, pitch) = look.toward(rect, at);
                let u = (yaw / 360.0 + 0.5).rem_euclid(1.0);
                let v = (0.5 - pitch / 180.0).clamp(0.0, 1.0 - 1e-9);
                let colour = layers.iter().rev().find_map(|layer| layer.at(u, v));
                let [r, g, b] = colour.unwrap_or_default().map(|c| (c + 0.5) as u8);
                *pixel = [r, g, b, 255];
            }
        });
    Picture {
        width,
        height,
        rgba,
    }
}

/// The whole of a photo from all its pieces, `None` when some are missing.
pub fn stitched(
    grid: globecraft_data::street_photos::Grid,
    pieces: &[(globecraft_data::street_photos::Piece, Picture)],
) -> Option<Picture> {
    let at = |column: u32, row: u32| {
        (pieces.iter())
            .find(|((c, r), _)| (*c, *r) == (column, row))
            .map(|(_, picture)| picture)
    };
    let widths = (0..grid.columns)
        .map(|column| Some(at(column, 0)?.width as usize))
        .collect::<Option<Vec<_>>>()?;
    let heights = (0..grid.rows)
        .map(|row| Some(at(0, row)?.height as usize))
        .collect::<Option<Vec<_>>>()?;
    let (width, height): (usize, usize) = (widths.iter().sum(), heights.iter().sum());
    let mut rgba = vec![0u8; width * height * 4];
    let mut top = 0;
    for row in 0..grid.rows {
        let mut left = 0;
        for column in 0..grid.columns {
            let picture = at(column, row)?;
            let (own_width, own_height) = (picture.width as usize, picture.height as usize);
            // Pieces with a pixel more or less than their neighbours are cut to fit.
            let across = own_width.min(width - left) * 4;
            for line in 0..own_height.min(height - top) {
                let from = line * own_width * 4;
                let to = ((top + line) * width + left) * 4;
                rgba[to..to + across].copy_from_slice(&picture.rgba[from..from + across]);
            }
            left += widths[column as usize];
        }
        top += heights[row as usize];
    }
    Some(Picture {
        width: width as u32,
        height: height as u32,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, colour: impl Fn(u32, u32) -> [u8; 3]) -> Picture {
        let rgba = (0..width * height).flat_map(|at| {
            let [r, g, b] = colour(at % width, at / width);
            [r, g, b, 255]
        });
        Picture {
            width,
            height,
            rgba: rgba.collect(),
        }
    }

    #[test]
    fn pieces_make_the_whole_photo_again() {
        let grid = globecraft_data::street_photos::Grid {
            columns: 2,
            rows: 1,
        };
        let pieces = [
            ((1, 0), picture(3, 2, |_, _| [2, 0, 0])),
            ((0, 0), picture(2, 2, |_, _| [1, 0, 0])),
        ];
        let whole = stitched(grid, &pieces).unwrap();
        assert_eq!((whole.width, whole.height), (5, 2));
        let reds: Vec<u8> = whole.rgba.iter().step_by(4).copied().collect();
        assert_eq!(reds, [1, 1, 2, 2, 2, 1, 1, 2, 2, 2]);
        assert!(stitched(grid, &pieces[..1]).is_none());
    }

    #[test]
    fn a_still_shows_what_one_looks_at_from_the_sharpest_there_is() {
        // Red left of the photo's middle, blue right of it, the sky white.
        let photo = picture(400, 200, |x, y| match (x < 200, y < 50) {
            (_, true) => [255, 255, 255],
            (true, _) => [200, 0, 0],
            (false, _) => [0, 0, 200],
        });
        let at = |still: &Picture, x: u32, y: u32| {
            let at = 4 * (y * still.width + x) as usize;
            [still.rgba[at], still.rgba[at + 1], still.rgba[at + 2]]
        };
        let seen = still(Look::default(), (90, 60), &[Layer::whole(&photo)]);
        assert_eq!(at(&seen, 10, 30), [200, 0, 0]);
        assert_eq!(at(&seen, 80, 30), [0, 0, 200]);
        // Behind, across the photo's edge, blue goes over into red.
        let behind = Look {
            yaw_deg: 180.0,
            ..Look::default()
        };
        let seen = still(behind, (90, 60), &[Layer::whole(&photo)]);
        assert_eq!(at(&seen, 10, 30), [0, 0, 200]);
        assert_eq!(at(&seen, 80, 30), [200, 0, 0]);
        // A sharp green piece over the middle's right.
        let piece = picture(64, 64, |_, _| [0, 180, 0]);
        let sharp = Layer {
            picture: &piece,
            part: Rect::from_min_size(Pos2::new(0.5, 0.25), Vec2::new(0.25, 0.5)),
        };
        let seen = still(Look::default(), (90, 60), &[Layer::whole(&photo), sharp]);
        assert_eq!(at(&seen, 80, 30), [0, 180, 0]);
        assert_eq!(at(&seen, 10, 30), [200, 0, 0]);
    }
}
