//! Places on the frame shown: the relief raises them, as the desktop raises its markers
//! and picks on the raised ground. Without it a point in tilted mountains stood where
//! the ground at sea level would be: Zermatt's, 95 points under the village.
use crate::{Globe, Shown};
use emath::{Pos2, pos2};
use globecraft_core::EARTH_RADIUS_KM;
use globecraft_render::overlays::{
    Ground, GroundHeights, OverlayGround, ground_position, pick_on_ground,
};

/// Farther out than this the relief moves nothing by a point.
const RELIEF_MATTERS_BELOW_KM: f64 = 2_000.0;

/// Puts places on the frame shown. Made once for many of them: it keeps the elevation
/// tiles it reads.
pub(crate) struct Placer<'a> {
    shown: &'a Shown,
    ground: Option<GroundHeights<'a>>,
}

impl Placer<'_> {
    fn ground(&self) -> Option<&dyn Ground> {
        self.ground.as_ref().map(|ground| ground as &dyn Ground)
    }

    /// Where (`lat`, `lon`) is, in points, also off the frame's edges; None behind the
    /// globe.
    pub(crate) fn anywhere(&self, lat: f64, lon: f64) -> Option<(f32, f32)> {
        let basis = &self.shown.basis;
        let at = basis.project(
            ground_position(basis, self.ground(), lat, lon),
            self.shown.rect,
        )?;
        Some((at.x, at.y))
    }

    /// As [`Self::anywhere`], on the frame only.
    pub(crate) fn on_frame(&self, lat: f64, lon: f64) -> Option<(f32, f32)> {
        self.anywhere(lat, lon)
            .filter(|&(x, y)| self.shown.rect.contains(pos2(x, y)))
    }

    /// Where a craft `height_km` over the sea at (`lat`, `lon`) is, also off the edges.
    pub(crate) fn in_the_air(&self, lat: f64, lon: f64, height_km: f64) -> Option<(f32, f32)> {
        let basis = &self.shown.basis;
        let up = globecraft_core::math::ll_to_v3(lat, lon) * (height_km / EARTH_RADIUS_KM);
        let at = basis.project(basis.surface_position(lat, lon) + up, self.shown.rect)?;
        Some((at.x, at.y))
    }

    pub(crate) fn contains(&self, (x, y): (f32, f32)) -> bool {
        self.shown.rect.contains(pos2(x, y))
    }

    /// The place under `at`, on the relief.
    pub(crate) fn pick(&self, at: Pos2) -> Option<(f64, f64)> {
        let Shown { basis, rect, .. } = self.shown;
        match self.ground() {
            Some(ground) => pick_on_ground(basis, *rect, at, ground, ground.max_height()),
            None => basis.pick(*rect, at),
        }
    }
}

impl Globe {
    /// Places things on the frame shown; None before the first frame.
    pub(crate) fn placer(&self) -> Option<Placer<'_>> {
        let shown = self.shown.as_ref()?;
        let relief = self.layers.relief && shown.alt_km < RELIEF_MATTERS_BELOW_KM;
        let ground = relief.then_some(OverlayGround {
            exaggeration: self.exaggeration,
            generation: self.cache.elevation_generation(),
        });
        Some(Placer {
            shown,
            ground: GroundHeights::new(Some(&self.cache), ground, shown.alt_km),
        })
    }

    /// Where (`lat`, `lon`) is on the frame shown, in points; None behind the globe.
    pub fn project(&self, lat: f64, lon: f64) -> Option<(f32, f32)> {
        self.placer()?.on_frame(lat, lon)
    }
}
