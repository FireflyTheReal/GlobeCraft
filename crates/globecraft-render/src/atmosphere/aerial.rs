//! The air between a camera inside it and the ground it sees (aerial perspective),
//! integrated along the view rays once per frame into a small table, as Hillaire's
//! "A Scalable and Production Ready Sky and Atmosphere Rendering Technique" (2020)
//! does with its aerial-perspective volume. The scattering table's way (all the air
//! along the ray, less what lies beyond the point) cancels two large values for rays
//! that skim the horizon: distant ground there showed a bright band with streaks
//! through it, strongest at twilight (Julien's screenshots of 2026-11-22, Mt Odake and
//! the Alps).
use super::{GROUND_KM, Tables, along, phases};
use glam::{Vec3, Vec4};
use rayon::prelude::*;
use std::sync::{Arc, Mutex};

/// View cosines (closest round the horizon), azimuths from the sun (closest round
/// it, where the haze's glow peaks), distances.
pub(crate) const VIEWS: usize = 64;
pub(crate) const AZIMUTHS: usize = 32;
pub(crate) const DISTANCES: usize = 32;
/// Steps between two distances.
const SUBSTEPS: usize = 4;
/// The table reaches at least this far.
const MIN_REACH_KM: f32 = 50.0;

/// One frame's table: per view cosine, azimuth and distance, the light the air
/// scatters toward the camera up to there and the share of the light from there that
/// arrives. Both final (phase functions applied), before exposure.
pub(crate) struct Aerial {
    radius_km: f32,
    sun_cosine: f32,
    /// Lit evenly, by no real sun: the same all round.
    even: bool,
    horizon: f32,
    reach_km: f32,
    /// The top of the air it is of (`Tables::top`), which tells the worlds' apart.
    top: f32,
    cells: Vec<(Vec4, Vec4)>,
}

/// The last table made, kept while the camera's height and the sun stay about the
/// same (`SAME_HEIGHT_SHARE`, `SAME_SUN_COSINE`): it costs a few milliseconds.
static LAST: Mutex<Option<Arc<Aerial>>> = Mutex::new(None);
const SAME_HEIGHT_SHARE: f32 = 0.01;
const SAME_HEIGHT_KM: f32 = 0.01;
const SAME_SUN_COSINE: f32 = 2e-4;

impl Aerial {
    /// The table for a camera `radius_km` from the centre with the sun's cosine
    /// `sun_cosine` there: the last one when that is unchanged.
    pub(super) fn at(tables: &Tables, radius_km: f32, sun_cosine: f32, even: bool) -> Arc<Self> {
        let lock = || {
            LAST.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        let height = radius_km - GROUND_KM;
        let kept = lock()
            .as_ref()
            .filter(|table| {
                (table.radius_km - radius_km).abs()
                    < (height * SAME_HEIGHT_SHARE).max(SAME_HEIGHT_KM)
                    && (table.sun_cosine - sun_cosine).abs() < SAME_SUN_COSINE
                    && table.top == tables.top
                    && table.even == even
            })
            .map(Arc::clone);
        if let Some(table) = kept {
            return table;
        }
        // Made outside the lock: a thread holding it can pick up another row's work
        // while it waits on its own parallel work, which then waits on the lock it
        // holds (frames that never came, 2026-11-22).
        let table = Arc::new(Self::new(tables, radius_km, sun_cosine, even));
        *lock() = Some(Arc::clone(&table));
        table
    }

    fn new(tables: &Tables, radius_km: f32, sun_cosine: f32, even: bool) -> Self {
        let r = radius_km;
        let horizon = -(1.0 - (GROUND_KM / r).powi(2)).max(0.0).sqrt();
        let reach_km = ((r * r - GROUND_KM * GROUND_KM).max(0.0).sqrt()
            + tables.medium.beyond_horizon_km)
            .max(MIN_REACH_KM);
        let mut table = Self {
            radius_km,
            sun_cosine,
            even,
            horizon,
            reach_km,
            top: tables.top,
            cells: Vec::new(),
        };
        let medium = tables.medium;
        let rayleigh = Vec3::from(medium.air);
        let ozone = Vec3::from(medium.layer);
        let (haze_kept, haze_taken) = (Vec3::from(medium.haze), Vec3::from(medium.haze_extinction));
        let sun_across = (1.0 - sun_cosine * sun_cosine).max(0.0).sqrt();
        // Lit evenly every azimuth is the same: one is worked out and stands for all.
        let columns = if even { 1 } else { AZIMUTHS };
        let step_of =
            |slice: usize| (table.distance(slice) - table.distance(slice - 1)) / SUBSTEPS as f32;
        table.cells = (0..VIEWS)
            .into_par_iter()
            .flat_map_iter(|row| {
                let mu = table.view_cosine(row);
                // What the air is along the ray, whatever the sun's azimuth: worked out
                // once for all columns (it was most of the table's time).
                let mut steps = Vec::with_capacity((DISTANCES - 1) * SUBSTEPS);
                let mut shares = Vec::with_capacity(DISTANCES);
                let mut crossed = Vec3::ONE;
                shares.push(Vec4::ONE);
                for slice in 1..DISTANCES {
                    let (from, step) = (table.distance(slice - 1), step_of(slice));
                    for sub in 0..SUBSTEPS {
                        let d = from + (sub as f32 + 0.5) * step;
                        let (r_d, _, _) = along(r, mu, sun_cosine, 0.0, d, tables.top);
                        let (air, haze, ozone_density) = (medium.densities)(r_d - GROUND_KM);
                        let air_scattering = rayleigh * air;
                        let haze_scattering = haze_kept * haze;
                        let extinction = air_scattering + haze_taken * haze + ozone * ozone_density;
                        // The step's light integrated exactly over its extinction.
                        let through = (-extinction * step).exp();
                        let kept = (Vec3::ONE - through) / extinction.max(Vec3::splat(1e-9));
                        steps.push((d, r_d, air_scattering, haze_scattering, crossed, kept));
                        crossed *= through;
                    }
                    shares.push(Vec4::from((crossed, 1.0)));
                }
                let mut cells = Vec::with_capacity(columns * DISTANCES);
                for column in 0..columns {
                    let azimuth = if even { 0.0 } else { azimuth_of(column).cos() };
                    let nu =
                        mu * sun_cosine + (1.0 - mu * mu).max(0.0).sqrt() * sun_across * azimuth;
                    let (air_phase, haze_phase) = phases(nu);
                    let haze_phase = medium.dust.map_or(Vec3::splat(haze_phase), |dust| {
                        Vec3::from(dust.map(|lobes| lobes.at(nu)))
                    });
                    let mut light = Vec3::ZERO;
                    cells.push((Vec4::ZERO, Vec4::ONE));
                    for (slice, steps) in steps.chunks_exact(SUBSTEPS).enumerate() {
                        for &(d, r_d, air_scattering, haze_scattering, crossed, kept) in steps {
                            let mu_s_d = ((r * sun_cosine + d * nu) / r_d).clamp(-1.0, 1.0);
                            let sun = tables.to_sun(r_d, mu_s_d).truncate();
                            let multiple = tables.multiple(r_d, mu_s_d).truncate();
                            let source =
                                (air_scattering * air_phase + haze_scattering * haze_phase) * sun
                                    + (air_scattering + haze_scattering) * multiple;
                            light += crossed * source * kept * medium.light;
                        }
                        cells.push((Vec4::from((light, 0.0)), shares[slice + 1]));
                    }
                }
                std::iter::repeat_n(cells, AZIMUTHS / columns).flatten()
            })
            .collect();
        table
    }

    /// The view cosine of row `index`: rows crowd round the camera's horizon.
    fn view_cosine(&self, index: usize) -> f32 {
        let horizon = self.horizon.asin();
        let v = index as f32 / (VIEWS - 1) as f32 * 2.0 - 1.0;
        let side = if v < 0.0 {
            -std::f32::consts::FRAC_PI_2 - horizon
        } else {
            std::f32::consts::FRAC_PI_2 - horizon
        };
        (horizon + v * v * side.abs() * v.signum()).sin()
    }
    /// The (fractional) row of view cosine `mu`.
    fn view_row(&self, mu: f32) -> f32 {
        let horizon = self.horizon.asin();
        let angle = mu.clamp(-1.0, 1.0).asin() - horizon;
        let side = if angle < 0.0 {
            std::f32::consts::FRAC_PI_2 + horizon
        } else {
            std::f32::consts::FRAC_PI_2 - horizon
        };
        let v = angle.signum() * (angle.abs() / side).sqrt();
        (v + 1.0) * 0.5 * (VIEWS - 1) as f32
    }
    /// How far slice `index` lies (km): slices crowd near the camera.
    fn distance(&self, index: usize) -> f32 {
        let share = index as f32 / (DISTANCES - 1) as f32;
        self.reach_km * share * share
    }

    /// The table for the GPU: its horizon's sine, reach, sun cosine and cells (light
    /// and the share crossed, by view row, azimuth column and distance slice).
    #[cfg(feature = "gpu")]
    pub(crate) fn parts(&self) -> (f32, f32, f32, &[(Vec4, Vec4)]) {
        (self.horizon, self.reach_km, self.sun_cosine, &self.cells)
    }
    /// The air's light and transmittance for a ray at view cosine `mu` and cosine `nu`
    /// to the sun, to `distance_km`.
    pub(super) fn sample(&self, mu: f32, nu: f32, distance_km: f32) -> (Vec4, Vec4) {
        let sun_across = (1.0 - self.sun_cosine * self.sun_cosine).max(0.0).sqrt();
        let across = (1.0 - mu * mu).max(0.0).sqrt() * sun_across;
        let azimuth = if across > 1e-6 {
            ((nu - mu * self.sun_cosine) / across).clamp(-1.0, 1.0)
        } else {
            1.0
        };
        let row = self.view_row(mu).clamp(0.0, (VIEWS - 1) as f32);
        let column = column_of(azimuth.acos());
        let slice = ((distance_km / self.reach_km).clamp(0.0, 1.0).sqrt() * (DISTANCES - 1) as f32)
            .clamp(0.0, (DISTANCES - 1) as f32);
        let corner = |at: f32, count: usize| {
            let low = (at.floor() as usize).min(count - 2);
            (low, at - low as f32)
        };
        let ((row, row_t), (column, column_t), (slice, slice_t)) = (
            corner(row, VIEWS),
            corner(column, AZIMUTHS),
            corner(slice, DISTANCES),
        );
        let mut light = Vec4::ZERO;
        let mut crossed = Vec4::ZERO;
        for (dr, wr) in [(0, 1.0 - row_t), (1, row_t)] {
            for (dc, wc) in [(0, 1.0 - column_t), (1, column_t)] {
                for (ds, ws) in [(0, 1.0 - slice_t), (1, slice_t)] {
                    let weight = wr * wc * ws;
                    let (cell_light, cell_crossed) =
                        self.cells[((row + dr) * AZIMUTHS + column + dc) * DISTANCES + slice + ds];
                    light += cell_light * weight;
                    crossed += cell_crossed * weight;
                }
            }
        }
        (light, crossed)
    }
}

/// The azimuth from the sun (radians) of column `index`: columns crowd round the sun.
fn azimuth_of(index: usize) -> f32 {
    let share = index as f32 / (AZIMUTHS - 1) as f32;
    std::f32::consts::PI * share * share
}

/// The (fractional) column of azimuth `angle` (radians from the sun).
fn column_of(angle: f32) -> f32 {
    ((angle / std::f32::consts::PI).clamp(0.0, 1.0).sqrt() * (AZIMUTHS - 1) as f32)
        .clamp(0.0, (AZIMUTHS - 1) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows crowd round the horizon and come back to the same view cosine.
    #[test]
    fn rows_round_trip_and_crowd_round_the_horizon() {
        let table = Aerial {
            radius_km: GROUND_KM + 2.0,
            sun_cosine: 0.1,
            even: false,
            horizon: -(1.0 - (GROUND_KM / (GROUND_KM + 2.0)).powi(2)).sqrt(),
            reach_km: 400.0,
            top: GROUND_KM + 100.0,
            cells: Vec::new(),
        };
        for row in 0..VIEWS {
            let mu = table.view_cosine(row);
            assert!((table.view_row(mu) - row as f32).abs() < 1e-2, "{row}");
        }
        let middle = table.view_cosine(VIEWS / 2);
        let next = table.view_cosine(VIEWS / 2 + 1);
        assert!((next - middle).abs() < 0.01);
    }
}
