//! The view's vertical field of view: 45° unless the user sets another (Settings › View).
//!
//! A view's [`Basis`](crate::camera::Basis) takes it when it is made and carries it, so a
//! frame, its picking and its overlays always agree. Code without a basis (distances per
//! screen point, the ground a view may need) reads [`half_tan`].

use crate::VERTICAL_FOV_HALF_TAN;
use std::sync::atomic::{AtomicU64, Ordering};

/// The field of view the app starts with, in degrees.
pub const DEFAULT_DEG: f64 = 45.0;
/// The narrowest and the widest the user can choose, in degrees.
pub const MIN_DEG: f64 = 20.0;
pub const MAX_DEG: f64 = 100.0;

/// The tangent of half the field of view, as `f64` bits; 0 until one is set.
static HALF_TAN: AtomicU64 = AtomicU64::new(0);

/// The tangent of half the field of view new views take.
pub fn half_tan() -> f64 {
    match HALF_TAN.load(Ordering::Relaxed) {
        0 => VERTICAL_FOV_HALF_TAN,
        bits => f64::from_bits(bits),
    }
}

/// Sets the field of view of the views made from now on.
pub fn set(degrees: f64) {
    HALF_TAN.store(half_tan_of(degrees).to_bits(), Ordering::Relaxed);
}

/// The tangent of half a field of view of `degrees`, kept within the limits.
pub fn half_tan_of(degrees: f64) -> f64 {
    let degrees = if degrees.is_finite() {
        degrees.clamp(MIN_DEG, MAX_DEG)
    } else {
        DEFAULT_DEG
    };
    // The default stays the constant to the last bit: pictures are compared by it.
    if degrees == DEFAULT_DEG {
        return VERTICAL_FOV_HALF_TAN;
    }
    (degrees / 2.0).to_radians().tan()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_of_view_are_kept_within_the_limits() {
        assert_eq!(half_tan_of(45.0), VERTICAL_FOV_HALF_TAN);
        assert_eq!(half_tan_of(f64::NAN), VERTICAL_FOV_HALF_TAN);
        assert!((half_tan_of(90.0) - 1.0).abs() < 1e-12);
        assert_eq!(half_tan_of(5.0), half_tan_of(MIN_DEG));
        assert_eq!(half_tan_of(170.0), half_tan_of(MAX_DEG));
    }
}
