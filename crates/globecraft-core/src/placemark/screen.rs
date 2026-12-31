//! Pictures that stay on the screen while the globe moves (KML `ScreenOverlay`): logos
//! and legends, fixed to a corner by a point of theirs.

/// A length across or up the screen or the picture (KML's `x` or `y` with its units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Along {
    Share(f64),
    Pixels(f64),
    /// Pixels from the right or the top.
    PixelsBack(f64),
}

impl Along {
    /// KML's number and its word for the units.
    pub fn code(self) -> (f64, &'static str) {
        match self {
            Self::Share(value) => (value, "fraction"),
            Self::Pixels(value) => (value, "pixels"),
            Self::PixelsBack(value) => (value, "insetPixels"),
        }
    }

    pub fn from_code(value: f64, units: &str) -> Self {
        match units.trim() {
            "pixels" => Self::Pixels(value),
            "insetPixels" => Self::PixelsBack(value),
            _ => Self::Share(value),
        }
    }

    /// Where it is on something `whole` long.
    fn on(self, whole: f64) -> f64 {
        match self {
            Self::Share(share) => share * whole,
            Self::Pixels(pixels) => pixels,
            Self::PixelsBack(pixels) => whole - pixels,
        }
    }

    /// The length asked for: `None` for the picture's own (KML's -1), zero to follow the
    /// other side.
    fn length(self, whole: f64) -> Option<f64> {
        let (value, _) = self.code();
        (value >= 0.0).then_some(match self {
            Self::Share(share) => share * whole,
            Self::Pixels(pixels) | Self::PixelsBack(pixels) => pixels,
        })
    }
}

/// A picture on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenPicture {
    pub name: String,
    pub desc: String,
    /// As a picture on the ground's `href`.
    pub href: String,
    /// The point of the picture that lies on the point of the screen: across from the
    /// left, up from the bottom.
    pub anchor: [Along; 2],
    pub screen: [Along; 2],
    pub size: [Along; 2],
    /// Counter-clockwise, round `turn` on the screen.
    pub rotation_deg: f64,
    pub turn: [Along; 2],
    pub opacity: f32,
}

impl Default for ScreenPicture {
    fn default() -> Self {
        Self {
            name: String::new(),
            desc: String::new(),
            href: String::new(),
            anchor: [Along::Share(0.0); 2],
            screen: [Along::Share(0.0); 2],
            size: [Along::Pixels(-1.0); 2],
            rotation_deg: 0.0,
            turn: [Along::Share(0.5); 2],
            opacity: 1.0,
        }
    }
}

impl ScreenPicture {
    /// The corners of a picture of `picture` pixels on a screen of `screen` points, down
    /// from its top: upper left, upper right, lower right, lower left.
    pub fn corners(&self, picture: (f64, f64), screen: (f64, f64)) -> [(f64, f64); 4] {
        let own = [picture.0.max(1.0), picture.1.max(1.0)];
        let whole = [screen.0, screen.1];
        let asked = [0, 1].map(|i| self.size[i].length(whole[i]).unwrap_or(own[i]));
        let ratio = own[0] / own[1];
        let [width, height] = match asked {
            [0.0, 0.0] => own,
            [0.0, height] => [height * ratio, height],
            [width, 0.0] => [width, width / ratio],
            both => both,
        };
        let size = [width, height];
        let low = [0, 1].map(|i| self.screen[i].on(whole[i]) - self.anchor[i].on(size[i]));
        let [turn_x, turn_y] = [0, 1].map(|i| self.turn[i].on(whole[i]));
        // Without a turn the point it goes round does not matter.
        let (sin, cos) = self.rotation_deg.to_radians().sin_cos();
        [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)].map(|(x, y)| {
            let (x, y) = (low[0] + x * width - turn_x, low[1] + y * height - turn_y);
            let (x, y) = (x * cos - y * sin + turn_x, x * sin + y * cos + turn_y);
            (x, whole[1] - y)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f64, f64) = (1000.0, 500.0);

    #[test]
    fn a_logo_in_the_upper_left_corner_keeps_its_size() {
        let logo = ScreenPicture {
            anchor: [Along::Share(0.0), Along::Share(1.0)],
            screen: [Along::Share(0.0), Along::Share(1.0)],
            ..Default::default()
        };
        let corners = logo.corners((200.0, 100.0), SCREEN);
        assert_eq!(
            corners,
            [(0.0, 0.0), (200.0, 0.0), (200.0, 100.0), (0.0, 100.0)]
        );
    }

    #[test]
    fn sizes_keep_the_shape_and_insets_count_from_the_far_side() {
        // As wide as half the screen, its lower right corner 10 from the screen's.
        let legend = ScreenPicture {
            anchor: [Along::Share(1.0), Along::Share(0.0)],
            screen: [Along::PixelsBack(10.0), Along::Pixels(10.0)],
            size: [Along::Share(0.5), Along::Share(0.0)],
            ..Default::default()
        };
        let [upper_left, _, lower_right, _] = legend.corners((200.0, 100.0), SCREEN);
        assert_eq!(upper_left, (490.0, 240.0));
        assert_eq!(lower_right, (990.0, 490.0));
    }

    #[test]
    fn a_turned_one_goes_round_the_point_given() {
        let turned = ScreenPicture {
            anchor: [Along::Share(0.5); 2],
            screen: [Along::Share(0.5); 2],
            rotation_deg: 90.0,
            ..Default::default()
        };
        let corners = turned.corners((200.0, 100.0), SCREEN);
        // Its upper left corner is now the lower left one.
        let (x, y) = corners[0];
        assert!(
            (x - 450.0).abs() < 1e-9 && (y - 350.0).abs() < 1e-9,
            "{corners:?}"
        );
    }
}
