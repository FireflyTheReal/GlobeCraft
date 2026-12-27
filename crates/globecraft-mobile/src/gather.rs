//! Gathers the scene (`scene`): everything over the globe, as the app has it now, handed
//! to the render worker. And the satellite picked on the globe, with its orbit.
use crate::flights::{AirPath, At};
use crate::layers::Extras;
use crate::scene::{self, Named, Picked, Scene};
use crate::{Globe, Shown};
use globecraft_core::body::Body;
use globecraft_core::math::wrap_lon;
use globecraft_core::placemark::Placemark;
use globecraft_render::aircraft::reckoned;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

/// Moving frames share a scene this long: only what is near enough to draw changes.
const GATHER_EVERY: Duration = Duration::from_millis(250);
/// Points of one revolution of a satellite.
const ORBIT_SAMPLES: usize = 240;
const ORBIT_POINTS: f32 = 2.0;
/// An orbit is worked out again when the time shown moved this far, seconds.
const ORBIT_KEEPS_SECS: f64 = 5.0;
/// The Earth's turn against the stars, degrees a second.
const EARTH_TURN_DEG_PER_SEC: f64 = 360.0 / 86_164.090_5;

/// The satellite picked: its catalogue number, and its orbit at a time.
#[derive(Default)]
pub(crate) struct PickedSatellite {
    norad: Option<String>,
    orbit: Option<(f64, Vec<AirPath>)>,
}

impl PickedSatellite {
    pub(crate) fn pick(&mut self, norad: &str) {
        *self = Self {
            norad: (!norad.is_empty()).then(|| norad.to_owned()),
            orbit: None,
        };
    }

    /// One revolution round the time `unix`, as it lies in space then (each point turned
    /// back east with the Earth): the half flown, and the half to come dashed.
    fn orbit(&mut self, extras: &Extras, unix: f64) -> Vec<AirPath> {
        let Some(sat) = self
            .norad
            .as_deref()
            .and_then(|norad| extras.satellite(norad))
        else {
            return Vec::new();
        };
        if let Some((at, orbit)) = &self.orbit
            && (at - unix).abs() < ORBIT_KEEPS_SECS
        {
            return orbit.clone();
        }
        let points = sat.orbit_path(unix, ORBIT_SAMPLES);
        let line = |points: &mut dyn Iterator<Item = &(f64, _)>, dashed| AirPath {
            points: points
                .map(
                    |(at, is): &(f64, globecraft_data::satellites::SatellitePosition)| {
                        let turned = EARTH_TURN_DEG_PER_SEC * (at - unix);
                        (is.lat, wrap_lon(is.lon + turned), is.altitude_km)
                    },
                )
                .collect(),
            colour: globecraft_render::symbols::satellite_rgb(sat.group),
            width: ORBIT_POINTS,
            dashed,
        };
        let now = points.partition_point(|(at, _)| *at <= unix);
        let orbit = vec![
            line(&mut points[..now].iter(), false),
            line(&mut points[now.saturating_sub(1)..].iter(), true),
        ];
        self.orbit = Some((unix, orbit.clone()));
        orbit
    }
}

impl Globe {
    /// Picks the satellite with this catalogue number (its orbit shows), or none.
    pub fn select_satellite(&mut self, norad: &str) {
        self.picked_satellite.pick(norad);
    }

    /// The picked aircraft where it is at the time shown.
    pub(crate) fn picked_plane(&self) -> Option<Picked<globecraft_data::aircraft::AircraftClass>> {
        let flight = self.picked_flight.selected()?;
        let position = flight.position.as_ref();
        let at = self.picked_then().or_else(|| {
            let list = self.planes.aircraft();
            let plane = list
                .iter()
                .find(|plane| *plane.hex == *flight.hex)
                .or(position)?;
            let is = reckoned(Default::default(), plane, Self::now_unix());
            Some(At {
                lat: is.lat,
                lon: is.lon,
                height_km: plane.altitude_feet.unwrap_or(0.0).max(0.0) * scene::KM_PER_FOOT,
                heading_deg: is.heading_deg,
            })
        })?;
        Some(Picked {
            id: flight.hex.clone(),
            name: flight.callsign.clone(),
            at,
            class: position.map(|plane| plane.class).unwrap_or_default(),
            length_m: None,
        })
    }

    /// Gathers the scene anew, for the frames to come.
    pub(crate) fn gather(&mut self) -> Arc<Scene> {
        let scene = Arc::new(match self.seen_world() {
            Some(world) => Scene {
                view: Some(self.rect()),
                scale: self.scale,
                lang: Some(self.lang),
                relief: self.layers.relief.then_some(self.exaggeration),
                world: Some(world),
                paths: self.own_paths(),
                pin: self.pin,
                places: self.placed(),
                ruler: self.ruler.points().copied().collect(),
                profile_mark: self.profile_mark,
                ..Scene::default()
            },
            None => self.scene_on_earth(),
        });
        *self.scene.lock().unwrap_or_else(PoisonError::into_inner) = scene.clone();
        self.gathered = Some(Instant::now());
        scene
    }

    /// The places of files and of one's own on the world shown.
    fn placed(&self) -> Vec<Named> {
        let world = self.world_shown();
        let on_it = |places: &[(Body, Placemark)], mine: bool| {
            let there = places
                .iter()
                .enumerate()
                .filter(|(_, (on, _))| *on == world);
            let named = there.map(|(index, (_, place))| Named {
                name: place.name.clone(),
                about: place.desc.clone(),
                lat: place.lat,
                lon: place.lon,
                mine: mine.then_some(index),
            });
            named.collect::<Vec<_>>()
        };
        let mut places = on_it(&self.places, false);
        places.extend(on_it(&self.my_places, true));
        places
    }

    fn scene_on_earth(&mut self) -> Scene {
        let (unix, now) = (self.scene_unix(), Self::now_unix());
        let picked_plane = self.picked_plane();
        let mut air = self.flight_paths(picked_plane.as_ref().map(|plane| &plane.at));
        air.extend(self.picked_satellite.orbit(&self.extras, unix));
        Scene {
            view: Some(self.rect()),
            scale: self.scale,
            lang: Some(self.lang),
            offset_secs: unix - now,
            relief: self.layers.relief.then_some(self.exaggeration),
            flat: self.flat,
            marks: self.marks(),
            paths: self.paths(),
            air,
            zones: self.extras.zone_lines(),
            planes: self
                .layers
                .aircraft
                .then(|| self.planes.drawn(self.cam.lat, self.cam.lon)),
            picked_plane,
            ships: self.extras.drawn_ships(&self.cam),
            picked_ship: self.extras.picked_ship(unix, now),
            satellites: self.extras.drawn_satellites(unix),
            picked_satellite: self.picked_satellite.norad.clone(),
            station: self.station.shown(),
            me: self.location,
            pin: self.pin,
            places: self.placed(),
            ruler: self.ruler.points().copied().collect(),
            profile_mark: self.profile_mark,
            world: None,
        }
    }

    /// Whether the scene is too old for the next frame.
    pub(crate) fn scene_is_old(&self) -> bool {
        self.gathered
            .is_none_or(|gathered| gathered.elapsed() > GATHER_EVERY)
    }

    /// Draws the scene as it is now over the frame shown: something changed, or moved on
    /// by itself, and the globe under it did not.
    pub fn refresh(&mut self) {
        if self.in_space() {
            return self.draw_space();
        }
        let scene = self.gather();
        if let Some(Shown { basis, alt_km, .. }) = &self.shown {
            let geometry = self.geometry.as_deref();
            self.drawn = scene::draw(&scene, basis, *alt_km, &self.cache, geometry);
        }
    }

    /// The triangles over the frame shown.
    pub fn mesh(&self) -> &crate::mesh::Mesh {
        &self.drawn.mesh
    }

    /// The names over the frame shown, the most important first, for the host to write:
    /// `{"taken":[[x0,y0,x1,y1]],"names":[{"x","y","k","t","r"?}]}` in points. `k`: 0
    /// country, 1 state, 2 town (with its dot), 3 beside a symbol (`r` from its middle),
    /// 4 the same for what is picked, 5 centred, 6 a town held in view away from its place,
    /// 7 on another world's ground (`s` how much larger, 0 to 1; `i` slanted; `p` picked).
    pub fn names_json(&self) -> String {
        use crate::scene::Hand;
        let craft = |name: &scene::Name| {
            if let Hand::There {
                plain,
                larger,
                picked,
            } = name.hand
            {
                return serde_json::json!({
                    "x": name.x, "y": name.y, "k": 7, "t": name.text,
                    "s": larger, "i": plain, "p": picked,
                });
            }
            let (kind, reach) = match name.hand {
                Hand::Beside(reach) => (3, reach),
                Hand::Picked(reach) => (4, reach),
                Hand::Centred | Hand::There { .. } => (5, 0.0),
            };
            serde_json::json!({
                "x": name.x, "y": name.y, "k": kind, "t": name.text, "r": reach,
            })
        };
        let picked = |name: &&scene::Name| {
            matches!(
                name.hand,
                Hand::Picked(_) | Hand::There { picked: true, .. }
            )
        };
        let names = &self.drawn.names;
        let list: Vec<serde_json::Value> = names
            .iter()
            .filter(picked)
            .chain(names.iter().filter(|name| !picked(name)))
            .map(craft)
            .chain(self.overlay_frame.labels.iter().map(|label| {
                serde_json::json!({
                    "x": label.x, "y": label.y, "k": label.kind, "t": label.text,
                })
            }))
            .collect();
        let taken: Vec<[f32; 4]> = self
            .drawn
            .taken
            .iter()
            .map(|b| [b.min.x, b.min.y, b.max.x, b.max.y])
            .collect();
        serde_json::json!({ "taken": taken, "names": list }).to_string()
    }
}
