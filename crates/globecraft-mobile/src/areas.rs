//! Areas kept for use without a network: the desktop's offline regions (imagery,
//! terrain, the map with its names and roads, 3D buildings and trees), chosen by a frame
//! on the screen. They stay until the user removes them.
use crate::Globe;
use emath::Rect;
use globecraft_core::body::Body;
use globecraft_data::tiles::packs::{PackInfo, PackState, RADIUS_KM, Region, packs, plan};

const KM_PER_DEGREE: f64 = globecraft_core::METERS_PER_DEGREE / 1_000.0;
const BYTES_PER_MB: f64 = 1e6;

/// The square or box round `points` (latitude, longitude), with buildings or without;
/// None without points or wider than an area may be.
fn region_round(points: &[(f64, f64)], buildings: bool, world: Body) -> Option<Region> {
    let &(_, first) = points.first()?;
    // Longitudes from the first point on, so a box over the date line stays one.
    let from_first = |lon: f64| globecraft_core::math::wrap_lon(lon - first);
    let span = |values: &mut dyn Iterator<Item = f64>| {
        values.fold((f64::MAX, f64::MIN), |(low, high), value| {
            (low.min(value), high.max(value))
        })
    };
    let (south, north) = span(&mut points.iter().map(|point| point.0));
    let (west, east) = span(&mut points.iter().map(|point| from_first(point.1)));
    let lat = 0.5 * (south + north);
    let degree_km = KM_PER_DEGREE * world.scale();
    let up = 0.5 * (north - south) * degree_km;
    let across = 0.5 * (east - west) * degree_km * lat.to_radians().cos();
    let (least, most) = (*RADIUS_KM.start(), *RADIUS_KM.end());
    (up <= most && across <= most).then(|| Region {
        lat,
        lon: globecraft_core::math::wrap_lon(first + 0.5 * (west + east)),
        radius_km: up.max(least),
        across_km: Some(across.max(least)),
        buildings: buildings && world == Body::Earth,
        world,
        // The national models take up to 2 GB: too much for a phone.
        models: false,
    })
}

fn percent(pack: &PackInfo) -> usize {
    100 * pack.done / pack.tiles.max(1)
}

impl Globe {
    /// The area that `part` of the frame shown covers (points; all of it when none).
    fn area_shown(&self, part: Option<Rect>, buildings: bool) -> Option<Region> {
        if self.shape().is_some() || self.in_space() {
            return None;
        }
        let shown = self.shown.as_ref()?;
        let rect = part.map_or(shown.rect, |part| part.intersect(shown.rect));
        let placer = self.placer()?;
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.left_bottom(),
            rect.right_bottom(),
            rect.center(),
        ];
        let points: Vec<_> = corners.iter().filter_map(|&at| placer.pick(at)).collect();
        region_round(&points, buildings, self.world_shown())
    }

    /// What saving `part` of the frame would take: `{"mb","buildings"}`: about how
    /// many megabytes, and whether 3D buildings can come along (a wide area goes
    /// without). None where no ground shows.
    pub fn area_plan(&self, part: Option<Rect>, buildings: bool) -> Option<serde_json::Value> {
        let region = self.area_shown(part, buildings)?;
        let with = Region {
            buildings: region.world == Body::Earth,
            ..region
        };
        let planned = plan(&region);
        Some(serde_json::json!({
            "mb": (planned.estimated_bytes() as f64 / BYTES_PER_MB).ceil(),
            "buildings": plan(&with).has_buildings(),
        }))
    }

    /// Keeps `part` of the frame as `name` and starts its download, or has it wait for an
    /// unmetered network; its number, or None if it cannot be kept.
    pub fn save_area(&mut self, part: Option<Rect>, buildings: bool, name: &str) -> Option<u64> {
        let region = self.area_shown(part, buildings)?;
        let id = match packs().save(&self.runtime, name, region, || {}) {
            Ok(id) => id,
            Err(error) => {
                globecraft_data::log_line!("Mobile: the area could not be kept: {error}");
                return None;
            }
        };
        if self.metered {
            let _ = packs().stop(id);
            self.areas_waiting.insert(id);
        }
        // Shown as it is kept: the open imagery, not the basemap chosen before.
        if region.world == Body::Earth {
            self.set_basemap(globecraft_data::tiles::Provider::Sentinel2.code());
        }
        Some(id)
    }

    /// Stops the downloads while the network is metered, and goes on after.
    pub(crate) fn tend_areas(&mut self) {
        if self.metered {
            for pack in packs().list() {
                if pack.state == PackState::Downloading && self.areas_waiting.insert(pack.id) {
                    let _ = packs().stop(pack.id);
                }
            }
        } else if !self.areas_waiting.is_empty() {
            let list = packs().list();
            let runtime = &self.runtime;
            self.areas_waiting.retain(|id| {
                match list
                    .iter()
                    .find(|pack| pack.id == *id)
                    .map(|pack| pack.state)
                {
                    // Not quite stopped yet: at the next look.
                    Some(PackState::Downloading) => true,
                    Some(PackState::Incomplete) => {
                        let _ = packs().resume(runtime, *id, || {});
                        false
                    }
                    Some(PackState::Complete) | None => false,
                }
            });
        }
    }

    /// `{"id","done","total","metered"}` of the area being saved or waiting to be, else
    /// None.
    pub fn download_status(&self) -> Option<String> {
        let list = packs().list();
        let pack = list.iter().find(|pack| {
            pack.state == PackState::Downloading || self.areas_waiting.contains(&pack.id)
        })?;
        Some(
            serde_json::json!({
                "id": pack.id, "done": pack.done, "total": pack.tiles, "metered": self.metered,
            })
            .to_string(),
        )
    }

    /// The areas kept: `[{"id","name","lat","lon","km","mb","percent","state"}]`, `state`
    /// one of `saved`, `saving`, `waiting` and `stopped`.
    pub fn areas_json(&self) -> String {
        let list: Vec<_> = packs()
            .list()
            .iter()
            .map(|pack| {
                let state = match pack.state {
                    _ if self.areas_waiting.contains(&pack.id) => "waiting",
                    PackState::Downloading => "saving",
                    PackState::Complete => "saved",
                    PackState::Incomplete => "stopped",
                };
                serde_json::json!({
                    "id": pack.id, "name": pack.name, "lat": pack.region.lat,
                    "world": pack.region.world.code(),
                    "lon": pack.region.lon, "km": 2.0 * pack.region.radius_km,
                    "mb": (pack.bytes as f64 / BYTES_PER_MB).round(),
                    "percent": percent(pack), "state": state,
                })
            })
            .collect();
        serde_json::Value::Array(list).to_string()
    }

    /// Stops (`stop`), goes on with (`resume`) or deletes (`remove`) a kept area.
    pub fn change_area(&mut self, id: u64, what: &str) -> bool {
        self.areas_waiting.remove(&id);
        let done = match what {
            "stop" => packs().stop(id),
            "resume" if self.metered => {
                self.areas_waiting.insert(id);
                Ok(())
            }
            "resume" => packs().resume(&self.runtime, id, || {}),
            "remove" => packs().remove(id),
            _ => return false,
        };
        done.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_becomes_a_box_round_its_middle() {
        let munich = [(48.3, 11.4), (48.3, 11.8), (48.0, 11.4), (48.0, 11.8)];
        let region = region_round(&munich, true, Body::Earth).unwrap();
        assert!((region.lat - 48.15).abs() < 1e-9 && (region.lon - 11.6).abs() < 1e-9);
        assert!((region.radius_km - 16.7).abs() < 0.1, "{region:?}");
        assert!((region.across_km.unwrap() - 14.8).abs() < 0.1, "{region:?}");
        let [west, south, east, north] = region.place();
        assert!((west - 11.4).abs() < 0.001 && (east - 11.8).abs() < 0.001);
        assert!((south - 48.0).abs() < 0.001 && (north - 48.3).abs() < 0.001);
        assert!(plan(&region).has_buildings());
        // The same box on Mars is about half as wide, and has no houses.
        let there = region_round(&munich, true, Body::Mars).unwrap();
        let smaller = there.radius_km / region.radius_km;
        assert!((smaller - Body::Mars.scale()).abs() < 1e-6 && !there.buildings);
    }

    #[test]
    fn an_area_over_the_date_line_stays_small_and_a_continent_is_refused() {
        let fiji = [(-16.0, 177.0), (-18.5, -179.0)];
        let region = region_round(&fiji, false, Body::Earth).unwrap();
        assert!((region.lon - 179.0).abs() < 1e-9, "{region:?}");
        assert!(region.across_km.unwrap() < 250.0);
        assert!(region_round(&[(-40.0, -80.0), (60.0, 80.0)], false, Body::Earth).is_none());
        assert!(region_round(&[], false, Body::Earth).is_none());
    }
}
