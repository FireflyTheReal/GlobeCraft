//! The wind (desktop D6): particles carried by NOAA GFS's 10 m wind, handed to the
//! host as screen strokes coloured by speed (`globecraft_render::wind` moves them).
use globecraft_render::wind::{WindParticles, WindView};
use std::time::Instant;

/// Floats per stroke: from x, y, to x, y (points), then red, green, blue, alpha (0–255).
pub const STROKE_FLOATS: usize = 8;
/// The colour scale: calm to storm (m/s and colour), as the desktop's legend.
const WIND_SCALE: [(f32, [u8; 3]); 5] = [
    (0.0, [120, 175, 255]),
    (5.0, [110, 220, 170]),
    (10.0, [245, 232, 120]),
    (17.0, [255, 150, 60]),
    (25.0, [235, 60, 95]),
];
const TRAIL_ALPHA: f32 = 0.95;
/// A pause longer than this (the app in the background) is not one step.
const MAX_STEP_S: f32 = 0.25;

/// The particles, when they last moved, and the strokes of that step.
#[derive(Default)]
pub(crate) struct Wind {
    particles: WindParticles,
    stepped: Option<Instant>,
    pub(crate) strokes: Vec<f32>,
}

impl Wind {
    /// Moves the particles on over the frame shown; no field clears them.
    pub(crate) fn step(
        &mut self,
        field: Option<&globecraft_data::wind::WindField>,
        basis: &globecraft_core::camera::Basis,
        rect: emath::Rect,
    ) {
        self.strokes.clear();
        let Some(field) = field else {
            self.stepped = None;
            return;
        };
        let now = Instant::now();
        let elapsed = self
            .stepped
            .map_or(0.0, |then| now.duration_since(then).as_secs_f32())
            .min(MAX_STEP_S);
        self.stepped = Some(now);
        let view = WindView {
            basis,
            rect,
            ground: None,
            visibility: None,
        };
        for stroke in self.particles.step(field, &view, elapsed) {
            let [r, g, b] = colour(stroke.speed_mps);
            self.strokes.extend([
                stroke.from.x,
                stroke.from.y,
                stroke.to.x,
                stroke.to.y,
                f32::from(r),
                f32::from(g),
                f32::from(b),
                (stroke.fade * TRAIL_ALPHA * 255.0).round(),
            ]);
        }
    }
}

/// The colour of a wind of `speed_mps`, between the scale's steps.
fn colour(speed_mps: f32) -> [u8; 3] {
    let upper = WIND_SCALE
        .iter()
        .position(|&(speed, _)| speed > speed_mps)
        .unwrap_or(WIND_SCALE.len() - 1)
        .max(1);
    let ((low, from), (high, to)) = (WIND_SCALE[upper - 1], WIND_SCALE[upper]);
    let share = ((speed_mps - low) / (high - low)).clamp(0.0, 1.0);
    std::array::from_fn(|channel| {
        (f32::from(from[channel]) + (f32::from(to[channel]) - f32::from(from[channel])) * share)
            .round() as u8
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn calm_is_blue_and_storms_red() {
        assert_eq!(super::colour(0.0), [120, 175, 255]);
        assert_eq!(super::colour(40.0), [235, 60, 95]);
        let mut globe = crate::tests::globe();
        globe.call("set_extra", r#"{"id":"wind","on":true}"#);
        assert!(globe.wind_on());
        // No field yet (or none at all offline): no strokes, and no panic.
        let _ = globe.wind_strokes();
    }
}
