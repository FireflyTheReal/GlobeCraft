//! The ship picked on the globe (F1), shown as a picked plane is: its voyage since it
//! left port (coloured by speed), the way by sea still ahead of it and over stretches
//! nobody heard it on, both ports, the ship itself in amber above the others, which are
//! dimmed, and a tab with its route and what it is. Its position comes every few seconds.
use super::App;
use super::live_layers::{VesselClass, selected_ship};
use super::selected_flight::{details_heading, halo_text, screen_runs, track_color};
mod card;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use globecraft_core::{
    camera::Basis,
    commands::VesselCommand,
    layers::MapLayer,
    math::{great_circle, haversine_km, now_unix, v3_to_ll},
};
use globecraft_data::vessels::{
    Vessel,
    voyage::{SelectedShip, ShipSelection},
};
use serde_json::{Value, json};
use std::sync::Arc;

/// Clicks this close to a ship pick it.
const PICK_RADIUS_POINTS: f32 = 13.0;
/// The pointer this close to the selected ship shows its details.
const HOVER_RADIUS_POINTS: f32 = 14.0;
const TRACK_POINTS: f32 = 3.0;
const AHEAD_POINTS: f32 = 2.0;
/// The dark casing under the track and the way ahead, this much wider in all.
const CASING_POINTS: f32 = 2.5;
const CASING: Color32 = Color32::from_rgba_premultiplied(8, 12, 20, 210);
const AHEAD: Color32 = Color32::from_rgb(235, 235, 235);
/// The way over a stretch nobody heard the ship on.
const GAP: Color32 = Color32::from_rgb(170, 176, 186);
const DASH_POINTS: f32 = 8.0;
const DASH_GAP_POINTS: f32 = 6.0;
const PORT_POINTS: f32 = 5.0;
const PORT_FILL: Color32 = Color32::from_rgb(255, 205, 110);
const HALO: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 200);
const LABEL_POINTS: f32 = 12.0;
/// Long lines get a point every this many km, to lie on the globe.
const STEP_KM: f64 = 40.0;
/// The track's colours run to this speed, and step every this much.
pub(super) const TOP_KNOTS: f64 = 25.0;
const SPEED_BAND_KNOTS: f64 = 1.0;
/// Slower than this a ship lies still: grey.
const STILL_KNOTS: f64 = 0.5;
/// A report is sailed on along its course for at most this long.
const MAX_SAIL_ON_SECS: f64 = 30.0 * 60.0;
const KM_PER_NAUTICAL_MILE: f64 = 1.852;
/// The bow's direction is taken from a point this far ahead.
const BOW_KM: f64 = 2.0;

/// The ship that is selected, the others without it, and where they were drawn last (to
/// pick).
#[derive(Default)]
pub(super) struct VesselSelection {
    pub(super) voyage: ShipSelection,
    drawn: Vec<(Pos2, String)>,
    others: Option<Others>,
}

/// The ships' list without the selected one, which is drawn by itself.
struct Others {
    /// The list it was made from, kept (not its address) so a new list never matches.
    from: Arc<[Vessel]>,
    without: String,
    ships: Arc<[Vessel]>,
}

/// Where the selected ship is at the time shown.
struct ShipNow {
    at: (f64, f64),
    course: f64,
}

impl VesselSelection {
    pub(super) fn selected(&self) -> Option<&SelectedShip> {
        self.voyage.selected()
    }

    pub(super) fn clear(&mut self) {
        self.voyage.clear();
        self.others = None;
    }

    pub(super) fn set_drawn(&mut self, drawn: impl IntoIterator<Item = (Pos2, String)>) {
        self.drawn.clear();
        self.drawn.extend(drawn);
    }

    /// The ship drawn nearest `point`, within reach.
    pub(super) fn at(&self, point: Pos2, map_scale: f32) -> Option<&str> {
        let reach = (PICK_RADIUS_POINTS * map_scale).powi(2);
        self.drawn
            .iter()
            .map(|(at, mmsi)| ((point - *at).length_sq(), mmsi))
            .filter(|(distance, _)| *distance < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, mmsi)| mmsi.as_str())
    }

    /// Keeps the list without the selected ship up to date with `list`.
    fn part(&mut self, list: Option<Arc<[Vessel]>>) {
        let (Some(selected), Some(list)) = (self.voyage.selected(), list) else {
            self.others = None;
            return;
        };
        let current = self.others.as_ref().is_some_and(|others| {
            Arc::ptr_eq(&others.from, &list) && others.without == selected.mmsi
        });
        if !current {
            let others = list.iter().filter(|ship| ship.mmsi != selected.mmsi);
            self.others = Some(Others {
                ships: others.cloned().collect(),
                without: selected.mmsi.clone(),
                from: list,
            });
        }
    }
}

/// Where `ship` is at `unix`: its report sailed on along its course at its speed.
pub(super) fn sailed_on(ship: &Vessel, unix: f64) -> (f64, f64) {
    let age = (unix - ship.observed_unix).clamp(0.0, MAX_SAIL_ON_SECS);
    let km = ship.speed_knots.unwrap_or_default() * KM_PER_NAUTICAL_MILE * age / 3600.0;
    if km <= 0.0 {
        return (ship.lat, ship.lon);
    }
    globecraft_core::math::destination(ship.lat, ship.lon, ship.course, km)
}

/// The track's colour at a speed: orange when slow through green and blue to violet at
/// `TOP_KNOTS`, grey lying still or unknown.
pub(super) fn speed_color(knots: Option<f64>) -> Color32 {
    track_color(
        knots
            .filter(|knots| *knots >= STILL_KNOTS)
            .map(|knots| knots / TOP_KNOTS),
    )
}

/// `line` with points between its own, so that long pieces follow the globe.
fn along_globe(line: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = line.first().copied().into_iter().collect();
    for pair in line.windows(2) {
        let steps = (haversine_km(pair[0], pair[1]) / STEP_KM).ceil() as usize;
        if steps > 1 {
            let between = great_circle(pair[0], pair[1], steps);
            points.extend(between.into_iter().skip(1).take(steps - 1).map(v3_to_ll));
        }
        points.push(pair[1]);
    }
    points
}

fn dashed(
    shapes: &mut Vec<Shape>,
    (basis, rect): (&Basis, Rect),
    line: &[(f64, f64)],
    colour: Color32,
    scale: f32,
) {
    let stroke = Stroke::new(AHEAD_POINTS * scale, colour);
    let casing = Stroke::new((AHEAD_POINTS + CASING_POINTS) * scale, CASING);
    let (dash, gap) = (DASH_POINTS * scale, DASH_GAP_POINTS * scale);
    for run in screen_runs(basis, rect, along_globe(line)) {
        shapes.extend(Shape::dashed_line(&run, casing, dash, gap));
        shapes.extend(Shape::dashed_line(&run, stroke, dash, gap));
    }
}

/// The voyage so far: a dark casing under lines coloured by speed, in pieces of one
/// colour whose corners stay round; nothing over the stretches nobody heard it on.
fn track_shapes(
    shapes: &mut Vec<Shape>,
    view: (&Basis, Rect),
    points: &[((f64, f64), Option<f64>, bool)],
    scale: f32,
) {
    let mut casing: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut coloured: Vec<(Color32, Vec<(f64, f64)>)> = Vec::new();
    for pair in points.windows(2) {
        let ((a, knots, _), (b, _, after_gap)) = (pair[0], pair[1]);
        if after_gap {
            casing.push(Vec::new());
            coloured.push((CASING, Vec::new()));
            continue;
        }
        match casing.last_mut() {
            Some(run) if run.last() == Some(&a) => run.push(b),
            _ => casing.push(vec![a, b]),
        }
        let band = knots.map(|knots| (knots / SPEED_BAND_KNOTS).round() * SPEED_BAND_KNOTS);
        let colour = speed_color(band);
        match coloured.last_mut() {
            Some((last, run)) if *last == colour && run.last() == Some(&a) => run.push(b),
            _ => coloured.push((colour, vec![a, b])),
        }
    }
    let mut draw = |line: &[(f64, f64)], stroke: Stroke| {
        for run in screen_runs(view.0, view.1, along_globe(line)) {
            shapes.push(Shape::line(run, stroke));
        }
    };
    for line in &casing {
        draw(
            line,
            Stroke::new((TRACK_POINTS + CASING_POINTS) * scale, CASING),
        );
    }
    for (colour, line) in &coloured {
        draw(line, Stroke::new(TRACK_POINTS * scale, *colour));
    }
}

impl App {
    pub(super) fn run_vessel(&mut self, command: VesselCommand) -> Result<Value, String> {
        match command {
            VesselCommand::Select(p) => {
                let mmsi = p.mmsi.0;
                let ships = self.live.vessels.snapshot();
                let listed = ships.iter().find(|ship| ship.mmsi == mmsi).cloned();
                let written = mmsi.len() == 9 && mmsi.bytes().all(|b| b.is_ascii_digit());
                if listed.is_none() && !written {
                    return Err("mmsi: the ship's MMSI, 9 digits".into());
                }
                if !self.layer(MapLayer::Vessels) {
                    self.settings.set_layer_visible(MapLayer::Vessels, true);
                }
                self.close_other_cards(super::here::Card::Ship);
                let name = listed.as_ref().map(|ship| ship.name.clone());
                self.picked.vessel.clear();
                self.picked.vessel.voyage.select(&mmsi, listed);
                Ok(json!({"mmsi": mmsi, "name": name}))
            }
            VesselCommand::Clear => {
                self.picked.vessel.clear();
                Ok(json!({"cleared": true}))
            }
        }
    }

    /// Downloads for the selected ship; none while ships are off.
    pub(super) fn update_selected_vessel(&mut self, ctx: &egui::Context, earth: bool) {
        if !(earth && self.layer(MapLayer::Vessels)) {
            if self.picked.vessel.selected().is_some() {
                self.picked.vessel.clear();
            }
            return;
        }
        let Some(mmsi) = self.picked.vessel.selected().map(|ship| ship.mmsi.clone()) else {
            return;
        };
        let wake = ctx.clone();
        let vessels = &self.live.vessels;
        let listed = vessels.snapshot().iter().find(|ship| ship.mmsi == mmsi);
        let selection = &mut self.picked.vessel;
        selection
            .voyage
            .update(&self.runtime, listed, !vessels.own_feed(), move || {
                wake.request_repaint();
            });
        selection.part(vessels.shared_snapshot());
    }

    /// The ships to draw as the others are: without the selected one.
    pub(super) fn other_vessels(&self) -> Option<Arc<[Vessel]>> {
        match &self.picked.vessel.others {
            Some(others) => Some(others.ships.clone()),
            None => self.live.vessels.shared_snapshot(),
        }
    }

    /// The selected ship's place at the time shown: now, or then while its track has it.
    fn selected_vessel_now(&self) -> Option<ShipNow> {
        let selected = self.picked.vessel.selected()?;
        if self.away_from_now() {
            let (lat, lon, course, _) = selected.at(self.scene_unix())?;
            return Some(ShipNow {
                at: (lat, lon),
                course,
            });
        }
        let ship = selected.ship.as_ref()?;
        Some(ShipNow {
            at: sailed_on(ship, now_unix()),
            course: ship.course,
        })
    }

    /// Where a followed ship is, its course, and when that was reported.
    pub(super) fn followed_vessel(&self) -> Option<((f64, f64), f64, f64)> {
        let now = self.selected_vessel_now()?;
        let ship = self.picked.vessel.selected()?.ship.as_ref()?;
        Some((now.at, now.course, ship.observed_unix))
    }

    /// The selected ship's voyage, the way ahead, its ports and the ship itself, above
    /// the others.
    pub(super) fn paint_selected_vessel(
        &mut self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
    ) {
        let Some(selected) = self.picked.vessel.selected() else {
            return;
        };
        let scale = self.settings.map_scale;
        let now = self.selected_vessel_now();
        // At another time the ship is where it was then, and its track ends there.
        let replay = self.away_from_now().then(|| self.scene_unix());
        let shown = replay.map_or(selected.track.len(), |time| {
            selected.track.partition_point(|point| point.unix <= time)
        });
        let track = &selected.track[..shown];
        let mut points: Vec<_> = track
            .iter()
            .map(|point| ((point.lat, point.lon), point.speed_knots, point.after_gap))
            .collect();
        if let Some(now) = &now {
            // Then within a stretch nobody heard it on: only its dashes lead there.
            let unheard = selected.track.get(shown).is_some_and(|next| next.after_gap);
            points.push((now.at, None, unheard));
        }
        let mut shapes = Vec::new();
        let heard_after = track.iter().filter(|point| point.after_gap).count();
        for gap in selected.gaps.iter().take(heard_after) {
            dashed(&mut shapes, (basis, rect), gap, GAP, scale);
        }
        track_shapes(&mut shapes, (basis, rect), &points, scale);
        if let (Some(now), None) = (&now, replay) {
            let ahead = selected.ahead_from(now.at);
            dashed(&mut shapes, (basis, rect), &ahead, AHEAD, scale);
        }
        let here = selected.in_port.map(|(port, _)| port);
        let mut ports: Vec<_> = [selected.origin, selected.destination, here]
            .into_iter()
            .flatten()
            .collect();
        ports.dedup_by_key(|port| &port.code);
        for port in ports {
            let Some(at) = basis
                .project(basis.surface_position(port.lat, port.lon), rect)
                .filter(|at| rect.contains(*at))
            else {
                continue;
            };
            shapes.push(Shape::circle_filled(at, PORT_POINTS * scale, PORT_FILL));
            shapes.push(Shape::circle_stroke(
                at,
                PORT_POINTS * scale,
                Stroke::new(1.5 * scale, HALO),
            ));
            halo_text(
                &mut shapes,
                painter,
                at + Vec2::new(9.0 * scale, 0.0),
                port.name(self.lang),
                LABEL_POINTS * scale,
                PORT_FILL,
            );
        }
        // The ship itself, in amber, above its track.
        let project = |(lat, lon)| basis.project(basis.surface_position(lat, lon), rect);
        let centre = now.as_ref().and_then(|now| project(now.at));
        if let (Some(now), Some(centre)) = (&now, centre) {
            let (lat, lon) = now.at;
            let bow = globecraft_core::math::destination(lat, lon, now.course, BOW_KM);
            let bow = project(bow).map_or(Vec2::ZERO, |bow| bow - centre);
            let ship = selected.ship.as_ref();
            shapes.push(selected_ship(
                VesselClass::from_code(ship.and_then(|ship| ship.ship_type)),
                (centre, bow),
                ship.and_then(|ship| ship.length_m),
                scale,
            ));
        }
        painter.extend(shapes);
        if let Some(centre) = centre {
            let mmsi = selected.mmsi.clone();
            let near = painter.ctx().pointer_hover_pos().is_some_and(|pointer| {
                pointer.distance(centre) < HOVER_RADIUS_POINTS * scale && rect.contains(pointer)
            });
            if near && let Some(ship) = &selected.ship {
                let units = self.distance_units();
                let text = super::live_layers::vessel_tooltip(self.lang, ship, units);
                super::live_layers::hover_label(painter, rect, centre, &text, scale);
            }
            self.picked.vessel.drawn.push((centre, mmsi));
        }
    }

    /// The selected ship's details, in its tab of the side pane.
    pub(super) fn vessel_details(&mut self, ui: &mut egui::Ui) {
        let Some(selected) = self.picked.vessel.selected() else {
            return;
        };
        let lang = self.lang;
        let now = now_unix();
        let lines = card::lines(
            selected,
            selected.ship.as_ref().map(|ship| sailed_on(ship, now)),
            now,
            lang,
            self.distance_units(),
            self.picked.vessel.voyage.loading(),
        );
        details_heading(ui, &lines.title, Some(&lines.route));
        ui.horizontal(|ui| {
            super::ui::widgets::small(ui, self, "camera.follow", json!({}));
            super::ui::widgets::small_with(
                ui,
                self,
                "camera.follow",
                json!({"view": "cockpit"}),
                super::ui::widgets::Look {
                    label: Some(lang.text("follow-bridge")),
                    checked: Some(false),
                    ..super::ui::widgets::Look::default()
                },
            );
        });
        for line in &lines.details {
            ui.label(line);
        }
        ui.add_space(4.0);
        ui.small(lang.text("ship-card-source"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(mmsi: &str) -> Vessel {
        Vessel {
            mmsi: mmsi.into(),
            name: String::new(),
            lat: 0.0,
            lon: 0.0,
            course: 90.0,
            speed_knots: Some(10.0),
            ship_type: None,
            destination: None,
            eta: None,
            draught_m: None,
            length_m: None,
            beam_m: None,
            observed_unix: 0.0,
        }
    }

    #[test]
    fn a_report_is_sailed_on_along_its_course() {
        let ship = ship("1");
        // Half an hour at 10 knots: 9.26 km east.
        let (lat, lon) = sailed_on(&ship, 1800.0);
        assert!(lat.abs() < 1e-6);
        assert!(
            (lon * globecraft_core::KM_PER_DEGREE - 9.26).abs() < 0.05,
            "{lon}"
        );
        // At most half an hour on.
        assert_eq!(sailed_on(&ship, 86_400.0), (lat, lon));
    }

    #[test]
    fn the_selected_ship_is_drawn_once() {
        let mut selection = VesselSelection::default();
        let list: Arc<[Vessel]> = vec![ship("1"), ship("2")].into();
        selection.part(Some(list.clone()));
        assert!(selection.others.is_none(), "none selected, none left out");
        selection.voyage.select("2", Some(ship("2")));
        selection.part(Some(list.clone()));
        let others = selection.others.as_ref().unwrap().ships.clone();
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].mmsi, "1");
        selection.part(Some(list));
        let again = &selection.others.as_ref().unwrap().ships;
        assert!(Arc::ptr_eq(&others, again), "made once for a list");
    }

    #[test]
    fn a_long_line_follows_the_globe() {
        let line = along_globe(&[(50.0, -5.0), (40.0, -70.0)]);
        assert!(line.len() > 100);
        assert!(line.iter().any(|(lat, _)| *lat > 50.0), "a great circle");
        assert_eq!(
            (line[0], line[line.len() - 1]),
            ((50.0, -5.0), (40.0, -70.0))
        );
    }
}
