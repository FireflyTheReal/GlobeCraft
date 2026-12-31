//! The view's bank: none, but in the flight simulator's cockpit.
//!
//! As the field of view (`fov`), a view's [`Basis`](crate::camera::Basis) takes it when it
//! is made and carries it, so that a frame, its picking and its overlays always agree.
//! It belongs to the thread that makes the views (the interface's): others stay level.
use std::cell::Cell;

thread_local! {
    /// Degrees to the right.
    static BANK_DEG: Cell<f64> = const { Cell::new(0.0) };
}

/// How far new views lean to the right (degrees).
pub fn deg() -> f64 {
    BANK_DEG.get()
}

/// Leans the views made from now on so far to the right: the horizon sinks there.
pub fn set(degrees: f64) {
    let degrees = if degrees.is_finite() { degrees } else { 0.0 };
    // One zero: two ways of writing it would be two views.
    let degrees = if degrees == 0.0 { 0.0 } else { degrees };
    BANK_DEG.set(degrees);
}

/// `up` leaned about the way `forward` looks.
pub(crate) fn leaned(forward: glam::DVec3, up: glam::DVec3, degrees: f64) -> glam::DVec3 {
    if degrees == 0.0 {
        return up;
    }
    glam::DQuat::from_axis_angle(forward.normalize(), degrees.to_radians()) * up
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn only_the_thread_that_leans_its_views_has_them_lean() {
        set(20.0);
        let elsewhere = std::thread::spawn(deg).join().unwrap();
        assert_eq!((deg(), elsewhere), (20.0, 0.0));
        set(f64::NAN);
        assert_eq!(deg().to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn leaning_to_the_right_turns_the_top_of_the_view_right() {
        let up = leaned(DVec3::Y, DVec3::Z, 90.0);
        assert!((up - DVec3::X).length() < 1e-12, "{up}");
        assert_eq!(leaned(DVec3::Y, DVec3::Z, 0.0), DVec3::Z);
    }
}
