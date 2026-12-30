//! One brightness from photo to photo: a dark one is brightened, its shadows most, and a
//! glaring one eased, by one curve for the whole photo and its sharper pieces.
use globecraft_data::street_photos::Picture;

/// The middle brightness a photo is brought toward (0 to 1), and how much of the way.
const MIDDLE: f32 = 0.42;
const SHARE: f32 = 0.8;
/// The curve bends no more than this (a power of the brightness).
const POWER: (f32, f32) = (0.52, 1.3);
/// Shadows are raised by up to this much more, where the photo is contrasty.
const SHADOWS: f32 = 0.35;
/// No pixel gets more than so many times as bright: noise would.
const MOST_GAIN: f32 = 3.2;
/// Every so many pixels one is looked at.
const EVERY: usize = 37;

fn brightness([r, g, b]: [u8; 3]) -> usize {
    (usize::from(r) * 54 + usize::from(g) * 183 + usize::from(b) * 19) >> 8
}

/// What a photo's brightnesses become.
#[derive(Clone, Debug, PartialEq)]
pub struct Tone {
    /// For each brightness the factor on its colours, in 256ths.
    gains: [u16; 256],
}

impl Tone {
    /// The tone that evens out `picture`.
    pub fn of(picture: &Picture) -> Self {
        let mut counts = [0u32; 256];
        for pixel in picture.rgba.as_chunks::<4>().0.iter().step_by(EVERY) {
            counts[brightness([pixel[0], pixel[1], pixel[2]])] += 1;
        }
        // Black patches (the camera's own place) say nothing of the light.
        counts[..3].fill(0);
        let all: u32 = counts.iter().sum();
        let at = |share: f32| {
            let mut left = (all as f32 * share) as u32;
            let level = counts.iter().position(|&count| {
                let there = left < count;
                left = left.saturating_sub(count);
                there
            });
            level.unwrap_or(128).max(1) as f32 / 255.0
        };
        let (dark, middle, light) = (at(0.15), at(0.5), at(0.9));
        let wanted = middle + (MIDDLE - middle) * SHARE;
        let power = (wanted.ln() / middle.min(0.98).ln()).clamp(POWER.0, POWER.1);
        let contrast = ((light - dark) / 0.6).clamp(0.0, 1.0);
        let gains = std::array::from_fn(|level| {
            let from = (level as f32 / 255.0).max(1.0 / 255.0);
            let shadow = SHADOWS * contrast * (1.0 - from).powi(4) * from;
            let to = (from.powf(power) + shadow).min(1.0);
            ((to / from).min(MOST_GAIN) * 256.0) as u16
        });
        Self { gains }
    }

    /// Changes the pixels (red, green, blue, opacity).
    pub fn apply(&self, rgba: &mut [u8]) {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let gain = u32::from(self.gains[brightness([pixel[0], pixel[1], pixel[2]])]);
            let most = u32::from(pixel[0].max(pixel[1]).max(pixel[2])).max(1);
            // A bright colour keeps its hue instead of turning white.
            let gain = gain.min(255 * 256 / most);
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * gain) >> 8) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(level: impl Fn(usize) -> u8) -> Picture {
        let rgba = (0..256 * 128).flat_map(|at| {
            let level = level(at);
            [level, level, level, 255]
        });
        Picture {
            width: 256,
            height: 128,
            rgba: rgba.collect(),
        }
    }

    fn mean(picture: &Picture) -> f32 {
        let levels = picture.rgba.iter().step_by(4);
        levels.map(|&level| f32::from(level)).sum::<f32>() / (256.0 * 128.0)
    }

    #[test]
    fn dark_and_glaring_photos_meet() {
        let evened = |mut photo: Picture| {
            Tone::of(&photo).apply(&mut photo.rgba);
            mean(&photo)
        };
        let dark = |at: usize| (at % 70) as u8;
        let glaring = |at: usize| 150 + (at % 105) as u8;
        let (before, after) = (
            mean(&picture(glaring)) - mean(&picture(dark)),
            evened(picture(glaring)) - evened(picture(dark)),
        );
        assert!(after < 0.65 * before && after > 0.0, "{before} {after}");
        // A photo in even light stays about as it is.
        let even = |at: usize| (at % 215) as u8;
        assert!((evened(picture(even)) - mean(&picture(even))).abs() < 16.0);
    }

    #[test]
    fn brightnesses_keep_their_order_and_colours_their_hue() {
        let tone = Tone::of(&picture(|at| (at % 60) as u8));
        let mut last = 0;
        for level in 0..=255u8 {
            let mut pixel = [level, level, level, 7];
            tone.apply(&mut pixel);
            assert!(pixel[0] >= last && pixel[3] == 7, "{level}: {pixel:?}");
            last = pixel[0];
        }
        let mut red = [120, 40, 20, 255];
        tone.apply(&mut red);
        assert!(red[0] > 2 * red[1] && red[1] > red[2]);
    }
}
