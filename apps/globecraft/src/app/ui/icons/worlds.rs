//! The planets' icons, each known by its own marks, not by its colour alone (Monochrome
//! Icons): craters, clouds, a polar cap, belts, rings. Moons share "moon", the small
//! bodies "asteroid" and "comet".
use super::P;
use eframe::egui::Color32;

/// The middle and the radius of a planet without rings, as the Earth's and the Moon's.
const MIDDLE: f32 = 12.0;
const RADIUS: f32 = 9.0;

fn dark(alpha: u8) -> Color32 {
    Color32::from_black_alpha(alpha)
}
fn light(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

impl P<'_> {
    /// What of a disc of `radius` lies between two heights.
    fn belt(&self, radius: f32, (top, bottom): (f32, f32), colour: Color32) {
        const POINTS: usize = 8;
        let half = |y: f32| (radius * radius - (y - MIDDLE).powi(2)).max(0.0).sqrt();
        let heights = (0..=POINTS).map(|i| top + (bottom - top) * i as f32 / POINTS as f32);
        let right = heights.clone().map(|y| (MIDDLE + half(y), y));
        let left = heights.rev().map(|y| (MIDDLE - half(y), y));
        self.fill(&right.chain(left).collect::<Vec<_>>(), colour);
    }

    fn disc(&self, radius: f32, colour: Color32) {
        self.circle(MIDDLE, MIDDLE, radius, Some(colour), None);
    }

    fn rim(&self, radius: f32) {
        self.circle(MIDDLE, MIDDLE, radius, None, Some((1.2, self.ink)));
    }

    /// Half of a ring round the middle, from `from` over 180°, leaning by `lean` degrees.
    fn half_ring(&self, (long, short): (f32, f32), lean: f32, from: f32, width: f32) {
        let (sin, cos) = lean.to_radians().sin_cos();
        let points: Vec<(f32, f32)> = (0..=20)
            .map(|i| {
                let (y, x) = (from + i as f32 * 9.0).to_radians().sin_cos();
                let (x, y) = (long * x, short * y);
                (MIDDLE + x * cos - y * sin, MIDDLE + x * sin + y * cos)
            })
            .collect();
        self.line(&points, width, self.ink);
    }
}

/// Paints the planet `name`; whether there is one of that name.
pub(super) fn paint(p: &P<'_>, name: &str) -> bool {
    match name {
        // Grey and small, with a crater whose rays reach far.
        "mercury" => {
            const SMALL: f32 = 7.0;
            p.disc(SMALL, Color32::from_rgb(0xA8, 0x9C, 0x8E));
            for (x, y) in [(6.6, 10.0), (9.0, 17.0), (17.2, 11.0), (14.5, 6.6)] {
                p.line(&[(10.6, 11.6), (x, y)], 1.0, light(150));
            }
            p.circle(10.6, 11.6, 1.5, Some(light(230)), None);
            p.circle(15.0, 15.0, 1.7, Some(dark(80)), None);
            p.rim(SMALL);
        }
        // Clouds in bows drawn out from the equator.
        "venus" => {
            p.disc(RADIUS, Color32::from_rgb(0xE8, 0xC4, 0x74));
            for (tip, reach) in [(7.0, 3.0), (11.0, 4.0), (15.5, 3.0)] {
                let bow = [
                    (MIDDLE - 7.2, tip + reach),
                    (MIDDLE - 2.0, tip + 0.6),
                    (MIDDLE + 3.0, tip + 0.4),
                    (MIDDLE + 7.4, tip + reach * 0.7),
                ];
                p.line(&bow, 1.5, dark(70));
            }
            p.rim(RADIUS);
        }
        // Red, with a white cap and the long scar of its canyons.
        "mars" => {
            p.disc(RADIUS, Color32::from_rgb(0xCF, 0x5B, 0x34));
            p.belt(RADIUS, (MIDDLE - RADIUS, 5.4), light(235));
            let canyons = [
                (6.0, 12.4),
                (9.5, 11.4),
                (12.5, 12.6),
                (16.0, 12.0),
                (18.0, 13.2),
            ];
            p.line(&canyons, 1.7, dark(130));
            p.circle(8.4, 8.4, 1.2, Some(dark(90)), None);
            p.rim(RADIUS);
        }
        // Belts, and the great spot.
        "jupiter" => {
            p.disc(RADIUS, Color32::from_rgb(0xE6, 0xC0, 0x92));
            for belt in [(5.6, 7.4), (9.4, 11.6), (17.4, 18.8)] {
                p.belt(
                    RADIUS,
                    belt,
                    Color32::from_rgba_unmultiplied(120, 60, 24, 150),
                );
            }
            p.belt(RADIUS, (13.6, 14.6), dark(45));
            p.circle(
                15.2,
                14.4,
                2.0,
                Some(Color32::from_rgb(0xC8, 0x4A, 0x2C)),
                Some((0.9, p.ink)),
            );
            p.rim(RADIUS);
        }
        // Wide rings, leaning.
        "saturn" => {
            const BALL: f32 = 5.6;
            p.half_ring((11.0, 3.6), -16.0, 180.0, 1.9);
            p.disc(BALL, Color32::from_rgb(0xE3, 0xBE, 0x72));
            p.belt(BALL, (9.6, 11.0), dark(60));
            p.rim(BALL);
            p.half_ring((11.0, 3.6), -16.0, 0.0, 1.9);
        }
        // It rolls along its way: a thin ring upright.
        "uranus" => {
            const BALL: f32 = 6.6;
            p.half_ring((10.8, 2.9), 98.0, 180.0, 1.1);
            p.disc(BALL, Color32::from_rgb(0x8F, 0xD6, 0xDC));
            p.circle(10.0, 9.8, 2.0, Some(light(110)), None);
            p.rim(BALL);
            p.half_ring((10.8, 2.9), 98.0, 0.0, 1.1);
        }
        // Deep blue, with a dark spot and streaks of cloud.
        "neptune" => {
            p.disc(RADIUS, Color32::from_rgb(0x2F, 0x62, 0xD0));
            p.belt(RADIUS, (7.2, 8.6), dark(50));
            p.circle(9.6, 13.0, 2.2, Some(dark(130)), None);
            for streak in [
                [(8.2, 16.3), (12.0, 15.9)],
                [(13.4, 10.6), (17.8, 10.0)],
                [(12.6, 18.2), (15.8, 17.6)],
            ] {
                p.line(&streak, 1.2, light(210));
            }
            p.rim(RADIUS);
        }
        // The pale plain in the shape of a heart.
        "pluto" => {
            const SMALL: f32 = 7.6;
            p.disc(SMALL, Color32::from_rgb(0xB5, 0x90, 0x70));
            p.belt(SMALL, (MIDDLE - SMALL, 7.0), dark(60));
            let pale = light(225);
            p.circle(11.0, 12.6, 2.4, Some(pale), None);
            p.circle(14.8, 12.6, 2.4, Some(pale), None);
            p.fill(&[(8.8, 13.6), (17.0, 13.6), (12.9, 18.2)], pale);
            p.rim(SMALL);
        }
        _ => return false,
    }
    true
}
