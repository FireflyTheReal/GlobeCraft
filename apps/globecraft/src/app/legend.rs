//! The legend: what the colours and symbols on the globe mean. It opens by itself when
//! something coded appears (aircraft, ships, satellites, a selected flight, rain
//! radar, aurora, places of interest), closes by itself when the last of them goes or
//! with its ✕, and `ui.legend` (View tab, Command Search) brings it back.
//! Each key takes its colours from the code that draws them, so the two never differ.
use super::App;
use super::live_layers::{PoiGroup, aurora_colour, class_symbol, satellite_symbol, vessel_symbol};
use super::webcams::WebcamKind;
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, Vec2};
use globecraft_core::units::DistanceUnits;
use globecraft_core::{commands::LegendCommand, layers::MapLayer};
use globecraft_data::settings::workspace::PaneTab;
use globecraft_data::vessels::class::VesselClass;
use globecraft_data::{
    aircraft::AircraftClass, live_maps::RADAR_BANDS, satellites::SatelliteGroup,
};
use serde_json::{Value, json};

const RAMP_SIZE_POINTS: Vec2 = Vec2::new(220.0, 12.0);
const RAMP_STEPS: usize = 64;
const TICK_HEIGHT_POINTS: f32 = 14.0;
const TICK_FONT_POINTS: f32 = 11.0;
const SWATCH_POINTS: f32 = 12.0;
/// The aircraft and satellite symbols are drawn in a square this large.
const SYMBOL_POINTS: f32 = 22.0;
const SATELLITE_SYMBOL_POINTS: f32 = 5.0;
/// A webcam marker's radius in the legend.
const WEBCAM_SYMBOL_POINTS: f32 = 5.0;
/// The track's colours span the ground to this height.
const TRACK_TOP_FEET: f64 = 40_000.0;
/// The aurora glow starts at this chance (%) and is full at the second.
const AURORA_CHANCE_SPAN: (f32, f32) = (4.0, 60.0);
/// The Point clouds layer's classes, as `LIDAR_LEGEND_CLASSES` lists them.
const POINT_CLASS_KEYS: [&str; 9] = [
    "legend-points-ground",
    "legend-points-low-vegetation",
    "legend-points-medium-vegetation",
    "legend-points-high-vegetation",
    "legend-points-buildings",
    "legend-points-water",
    "legend-points-bridges",
    "legend-points-structures",
    "legend-points-other",
];
/// The storms' categories, weakest first, and a wind in each (km/h) for its colour.
const CYCLONE_CATEGORIES: [(&str, f64); 7] = [
    ("legend-cyclone-depression", 40.0),
    ("legend-cyclone-storm", 90.0),
    ("legend-cyclone-category-1", 130.0),
    ("legend-cyclone-category-2", 165.0),
    ("legend-cyclone-category-3", 190.0),
    ("legend-cyclone-category-4", 230.0),
    ("legend-cyclone-category-5", 270.0),
];
/// The EPA's PM2.5 categories, cleanest first (`air_quality::PM25_BANDS`).
const PM25_KEYS: [&str; 6] = [
    "legend-pm25-good",
    "legend-pm25-moderate",
    "legend-pm25-sensitive",
    "legend-pm25-unhealthy",
    "legend-pm25-very-unhealthy",
    "legend-pm25-hazardous",
];
/// A line's sample in the legend (points).
const LINE_SAMPLE_POINTS: f32 = 22.0;

/// A colour key the legend can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LegendKind {
    Aircraft,
    Vessels,
    Satellites,
    FlightAltitude,
    ShipSpeed,
    Radar,
    Aurora,
    Wind,
    Temperature,
    Pressure,
    Precipitation,
    PlacesOfInterest,
    Webcams,
    LidarView,
    PointClouds,
    Earthquakes,
    Lightning,
    Cyclones,
    AirQuality,
    /// The legend images of the map layers shown (WMS, GIBS).
    MapLayers,
}

/// Which keys were on the globe last frame (a key that was not opens the legend's pane).
#[derive(Default)]
pub(super) struct Legend {
    seen: Vec<LegendKind>,
}

/// The radar bands' names, lowest first.
const RADAR_BAND_KEYS: [&str; 5] = [
    "legend-radar-light",
    "legend-radar-moderate",
    "legend-radar-heavy",
    "legend-radar-very-heavy",
    "legend-radar-extreme",
];

/// A colour bar from `colour(0.0)` to `colour(1.0)`, with labels under it.
/// The altitude ramp's marks: every 10,000 ft, or every 3 km in metric units (the
/// ramp itself runs to `TRACK_TOP_FEET`).
fn altitude_ticks(units: DistanceUnits) -> [(f32, &'static str); 5] {
    match units {
        DistanceUnits::Imperial => [
            (0.0, "0"),
            (0.25, "10k"),
            (0.5, "20k"),
            (0.75, "30k"),
            (1.0, "40k ft"),
        ],
        DistanceUnits::Metric => {
            const FEET_PER_KM: f64 = 3_280.84;
            let at = |km: f64| (km * FEET_PER_KM / TRACK_TOP_FEET) as f32;
            [
                (0.0, "0"),
                (at(3.0), "3"),
                (at(6.0), "6"),
                (at(9.0), "9"),
                (at(12.0), "12 km"),
            ]
        }
    }
}

/// The ship speed ramp's marks (it runs to `voyage::TOP_KNOTS`).
fn speed_ticks(units: DistanceUnits) -> [(f32, &'static str); 4] {
    let (speeds, knots) = match units {
        DistanceUnits::Metric => (
            [(0.0, "0"), (15.0, "15"), (30.0, "30"), (45.0, "45 km/h")],
            globecraft_core::units::KMH_PER_KNOT,
        ),
        DistanceUnits::Imperial => (
            [(0.0, "0"), (9.0, "9"), (18.0, "18"), (27.0, "27 mph")],
            globecraft_core::units::KMH_PER_KNOT / 1.609_344,
        ),
    };
    speeds.map(|(speed, text)| {
        let share = speed / knots / globecraft_data::vessels::voyage::TOP_KNOTS;
        (share as f32, text)
    })
}

fn ramp(ui: &mut egui::Ui, colour: impl Fn(f32) -> Color32, ticks: &[(f32, &str)]) {
    let (rect, _) = ui.allocate_exact_size(RAMP_SIZE_POINTS, Sense::hover());
    let painter = ui.painter_at(rect.expand(1.0));
    let mut mesh = egui::Mesh::default();
    let step = rect.width() / RAMP_STEPS as f32;
    for i in 0..RAMP_STEPS {
        let middle = (i as f32 + 0.5) / RAMP_STEPS as f32;
        let x = rect.left() + i as f32 * step;
        mesh.add_colored_rect(
            // Edge to edge: an overlap would show as stripes where the colour is see-through.
            Rect::from_min_max(
                egui::pos2(x, rect.top()),
                egui::pos2(x + step, rect.bottom()),
            ),
            colour(middle),
        );
    }
    painter.add(mesh);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Outside,
    );
    let (labels, _) = ui.allocate_exact_size(
        egui::vec2(RAMP_SIZE_POINTS.x, TICK_HEIGHT_POINTS),
        Sense::hover(),
    );
    let painter = ui.painter();
    for (index, (at, text)) in ticks.iter().enumerate() {
        let anchor = if index == 0 {
            Align2::LEFT_TOP
        } else if index + 1 == ticks.len() {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        painter.text(
            egui::pos2(labels.left() + at * labels.width(), labels.top()),
            anchor,
            *text,
            FontId::proportional(TICK_FONT_POINTS),
            ui.visuals().text_color(),
        );
    }
}

/// A symbol and what it stands for.
fn symbol(ui: &mut egui::Ui, shapes: impl FnOnce(egui::Pos2) -> Vec<egui::Shape>, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(SYMBOL_POINTS, SYMBOL_POINTS), Sense::hover());
        ui.painter().extend(shapes(rect.center()));
        ui.label(text);
    });
}

/// Items in two columns.
fn two_columns<T>(
    ui: &mut egui::Ui,
    id: &str,
    items: &[T],
    mut item: impl FnMut(&mut egui::Ui, &T),
) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([12.0, 2.0])
        .show(ui, |ui| {
            for (index, value) in items.iter().enumerate() {
                item(ui, value);
                if index % 2 == 1 {
                    ui.end_row();
                }
            }
        });
}

/// A line (solid or dashed) and what it stands for.
fn line_key(ui: &mut egui::Ui, colour: Color32, dashed: bool, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(LINE_SAMPLE_POINTS, SWATCH_POINTS),
            Sense::hover(),
        );
        let ends = [rect.left_center(), rect.right_center()];
        let stroke = Stroke::new(2.5, colour);
        if dashed {
            ui.painter()
                .extend(egui::Shape::dashed_line(&ends, stroke, 5.0, 3.0));
        } else {
            ui.painter().line_segment(ends, stroke);
        }
        ui.label(text);
    });
}

/// A coloured square and what it stands for.
fn swatch(ui: &mut egui::Ui, colour: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(SWATCH_POINTS, SWATCH_POINTS), Sense::hover());
        ui.painter().rect_filled(rect, 3.0, colour);
        ui.label(text);
    });
}

impl App {
    /// The map layers shown that have a legend image (`user_data::legend_url`).
    fn legend_layers(&self) -> impl Iterator<Item = &globecraft_data::user_data::UserLayer> {
        self.settings.user_layers.iter().filter(|layer| {
            layer.visible
                && matches!(&layer.source,
                    globecraft_data::user_data::UserSource::Tiles { template, .. }
                        if globecraft_data::user_data::legend_url(template).is_some())
        })
    }

    /// Whether the library's earthquakes (USGS) are shown.
    fn earthquakes_shown(&self) -> bool {
        self.settings.user_layers.iter().any(|layer| {
            layer.visible && layer.preset.as_deref() == Some(super::user_layers::EARTHQUAKES_PRESET)
        })
    }

    /// The LiDAR view's key: its heights' colours with the heights they stand for now
    /// (they follow the view), or its grey; its shading and the points.
    pub(super) fn lidar_legend(&self, ui: &mut egui::Ui) {
        let lang = self.lang;
        ui.strong(lang.text("legend-lidar-view"));
        let Some(span) = self.lidar_relief() else {
            return;
        };
        if span.grey {
            ui.label(lang.text("legend-lidar-relief"));
        } else {
            let units = self.distance_units();
            // The colours span heights in the globe's measure.
            let scale = self.world_scale();
            let height = |m: f32| units.altitude(f64::from(m) * scale / 1000.0);
            let middle = height((span.low_m + span.high_m) / 2.0);
            let (low, high) = (height(span.low_m), height(span.high_m));
            ramp(
                ui,
                |t| {
                    let [r, g, b] = globecraft_render::lidar_height_colour(t)
                        .map(|c| (c * 255.0).round() as u8);
                    Color32::from_rgb(r, g, b)
                },
                &[(0.0, &low), (0.5, &middle), (1.0, &high)],
            );
            ui.label(lang.text(if self.world().is_some() {
                "legend-lidar-height-world"
            } else {
                "legend-lidar-height"
            }));
        }
        ui.label(lang.text(if self.world().is_some() {
            "legend-lidar-shading-world"
        } else {
            "legend-lidar-shading"
        }));
    }

    /// The colour keys of what is on the globe now.
    pub(super) fn legend_kinds(&self) -> Vec<LegendKind> {
        let earth = self.earth_shown();
        if !earth {
            let lidar = self.active_lidar_view().map(|_| LegendKind::LidarView);
            return lidar.into_iter().collect();
        }
        [
            (LegendKind::Aircraft, self.layer(MapLayer::Flights)),
            (LegendKind::Vessels, self.layer(MapLayer::Vessels)),
            (LegendKind::Satellites, self.layer(MapLayer::Satellites)),
            (
                LegendKind::FlightAltitude,
                self.layer(MapLayer::Flights) && self.picked.flight.selected().is_some(),
            ),
            (
                LegendKind::ShipSpeed,
                self.layer(MapLayer::Vessels) && self.picked.vessel.selected().is_some(),
            ),
            (LegendKind::Radar, self.layer(MapLayer::Radar)),
            (LegendKind::Aurora, self.layer(MapLayer::Aurora)),
            (LegendKind::Wind, self.layer(MapLayer::Wind)),
            (LegendKind::Temperature, self.layer(MapLayer::Temperature)),
            (LegendKind::Pressure, self.layer(MapLayer::Pressure)),
            (
                LegendKind::Precipitation,
                self.layer(MapLayer::Precipitation),
            ),
            (
                LegendKind::PlacesOfInterest,
                self.layer(MapLayer::PointsOfInterest),
            ),
            (LegendKind::Webcams, self.layer(MapLayer::Webcams)),
            (LegendKind::LidarView, self.active_lidar_view().is_some()),
            (LegendKind::PointClouds, self.layer(MapLayer::PointClouds)),
            (LegendKind::Earthquakes, self.earthquakes_shown()),
            (LegendKind::Lightning, self.layer(MapLayer::Lightning)),
            (LegendKind::Cyclones, self.layer(MapLayer::Cyclones)),
            (LegendKind::AirQuality, self.layer(MapLayer::AirQuality)),
            (LegendKind::MapLayers, self.legend_layers().next().is_some()),
        ]
        .into_iter()
        .filter_map(|(kind, shown)| shown.then_some(kind))
        .collect()
    }

    pub(super) fn run_legend(&mut self, command: LegendCommand) -> Value {
        let LegendCommand::Show(p) = command;
        let on = p.toggled(self.legend_open());
        if on {
            self.settings.workspace.open_right(PaneTab::Legend);
        } else {
            self.settings.workspace.close_right(PaneTab::Legend);
        }
        json!({"visible": on})
    }

    pub(super) fn legend_open(&self) -> bool {
        self.settings.workspace.right_is_open(PaneTab::Legend)
    }

    /// Opens the legend's pane when a key appears on the globe (without taking the view
    /// from another pane), and closes it when the last key goes (user, 2026-11-18).
    /// Opened by hand with nothing on the globe, it stays.
    pub(super) fn legend_watch(&mut self) {
        let kinds = self.legend_kinds();
        if kinds
            .iter()
            .any(|kind| !self.panes.legend.seen.contains(kind))
        {
            self.settings.workspace.add_right(PaneTab::Legend);
        } else if kinds.is_empty() && !self.panes.legend.seen.is_empty() {
            self.settings.workspace.close_right(PaneTab::Legend);
        }
        self.panes.legend.seen = kinds;
    }

    /// The legend's pane: a key per layer on the globe that has one.
    pub(super) fn legend_pane(&mut self, ui: &mut egui::Ui) {
        if self.night.open {
            return self.sky_legend(ui);
        }
        if self.space.open {
            return self.space_legend(ui);
        }
        if self.world().is_some() {
            return self.world_legend(ui);
        }
        self.eclipse_legend(ui);
        let kinds = self.legend_kinds();
        let lang = self.lang;
        let units = self.distance_units();
        // Listed here only: a model coming into view does not open the pane.
        let models = if self.earth_shown() {
            self.models_in_view(lang)
        } else {
            Vec::new()
        };
        if kinds.is_empty() && models.is_empty() && self.sun.shown.is_none() {
            ui.label(lang.text("legend-empty"));
        }
        for (index, kind) in kinds.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            match kind {
                LegendKind::Aircraft => {
                    ui.strong(lang.text("legend-aircraft"));
                    two_columns(ui, "legend-aircraft", &AircraftClass::ALL, |ui, class| {
                        symbol(
                            ui,
                            |at| vec![class_symbol(*class, at, SYMBOL_POINTS)],
                            lang.text(class.label_key()),
                        );
                    });
                }
                LegendKind::Webcams => {
                    ui.strong(lang.text("legend-webcams"));
                    two_columns(ui, "legend-webcams", &WebcamKind::ALL, |ui, kind| {
                        symbol(
                            ui,
                            |at| super::webcams::legend_symbol(*kind, at, WEBCAM_SYMBOL_POINTS),
                            lang.text(kind.label_key()),
                        );
                    });
                    symbol(
                        ui,
                        super::webcams::legend_badge,
                        lang.text("legend-webcams-group"),
                    );
                }
                LegendKind::Vessels => {
                    ui.strong(lang.text("legend-vessels"));
                    two_columns(ui, "legend-vessels", &VesselClass::ALL, |ui, class| {
                        symbol(
                            ui,
                            |at| vec![vessel_symbol(*class, at, SYMBOL_POINTS)],
                            lang.text(class.label_key()),
                        );
                    });
                }
                LegendKind::Satellites => {
                    ui.strong(lang.text("legend-satellites"));
                    two_columns(
                        ui,
                        "legend-satellites",
                        &SatelliteGroup::ALL,
                        |ui, group| {
                            symbol(
                                ui,
                                |at| satellite_symbol(*group, at, SATELLITE_SYMBOL_POINTS, 1.0),
                                lang.text(group.label_key()),
                            );
                        },
                    );
                    let group = SatelliteGroup::ALL[0];
                    symbol(
                        ui,
                        |at| {
                            super::live_layers::lit_satellite_symbol(
                                group,
                                at,
                                SATELLITE_SYMBOL_POINTS,
                                1.0,
                                false,
                            )
                        },
                        lang.text("legend-satellite-shadow"),
                    );
                    symbol(
                        ui,
                        |at| {
                            vec![egui::Shape::circle_stroke(
                                at,
                                SYMBOL_POINTS * 0.4,
                                Stroke::new(1.5, super::live_layers::satellite_colour(group)),
                            )]
                        },
                        lang.text("legend-satellite-footprint"),
                    );
                }
                LegendKind::FlightAltitude => {
                    ui.strong(lang.text("legend-flight-altitude"));
                    ramp(
                        ui,
                        |t| {
                            super::selected_flight::altitude_color(Some(
                                f64::from(t) * TRACK_TOP_FEET,
                            ))
                        },
                        &altitude_ticks(units),
                    );
                    swatch(
                        ui,
                        super::selected_flight::altitude_color(None),
                        lang.text("legend-on-ground"),
                    );
                }
                LegendKind::ShipSpeed => {
                    ui.strong(lang.text("legend-ship-speed"));
                    ramp(
                        ui,
                        |t| {
                            let knots = f64::from(t) * globecraft_data::vessels::voyage::TOP_KNOTS;
                            super::selected_vessel::speed_color(Some(knots.max(1.0)))
                        },
                        &speed_ticks(units),
                    );
                    swatch(
                        ui,
                        super::selected_vessel::speed_color(None),
                        lang.text("legend-ship-still"),
                    );
                    ui.small(lang.text("legend-ship-dashes"));
                }
                LegendKind::Radar => {
                    ui.strong(lang.text("legend-radar"));
                    for (index, (lowest, [r, g, b])) in RADAR_BANDS.iter().enumerate() {
                        let range = match RADAR_BANDS.get(index + 1) {
                            Some((next, _)) => format!("{lowest:.0}–{next:.0} dBZ"),
                            None => format!("{lowest:.0}+ dBZ"),
                        };
                        let text = lang.format(
                            "legend-radar-band",
                            &[
                                ("name", lang.text(RADAR_BAND_KEYS[index]).into()),
                                ("range", range.into()),
                            ],
                        );
                        swatch(ui, Color32::from_rgb(*r, *g, *b), &text);
                    }
                }
                LegendKind::Aurora => {
                    ui.strong(lang.text("legend-aurora"));
                    let (low, high) = AURORA_CHANCE_SPAN;
                    ramp(
                        ui,
                        |t| aurora_colour((low + t * (high - low)).round() as u8),
                        &[(0.0, "4 %"), (0.5, "30 %"), (1.0, "60 %+")],
                    );
                }
                LegendKind::Wind => {
                    let height = self.settings.layers.wind_height;
                    ui.strong(lang.format(
                        "legend-wind",
                        &[("height", lang.text(super::wind::height_key(height)).into())],
                    ));
                    let marks = super::wind::legend_marks(height);
                    ramp(
                        ui,
                        super::wind::legend_colour,
                        &marks.each_ref().map(|(at, mark)| (*at, mark.as_str())),
                    );
                }
                LegendKind::Temperature => {
                    ui.strong(lang.text("legend-temperature"));
                    ramp(
                        ui,
                        super::surface_weather::legend_colour,
                        &[(0.0, "−40"), (0.5, "0"), (0.75, "20"), (1.0, "40 °C")],
                    );
                }
                LegendKind::Pressure => {
                    ui.strong(lang.text("legend-pressure"));
                    ramp(
                        ui,
                        super::surface_weather::pressure_legend_colour,
                        &[(0.0, "960"), (0.59, "1013"), (1.0, "1050 hPa")],
                    );
                }
                LegendKind::Precipitation => {
                    ui.strong(lang.text("legend-precipitation"));
                    ramp(
                        ui,
                        super::surface_weather::precipitation_legend_colour,
                        &[(0.0, "0.2"), (0.42, "2"), (0.71, "10"), (1.0, "50 mm/h")],
                    );
                }
                LegendKind::PlacesOfInterest => {
                    ui.strong(lang.text("legend-poi"));
                    two_columns(ui, "legend-poi-groups", &PoiGroup::ALL, |ui, group| {
                        swatch(ui, group.color(), lang.text(group.label_key()));
                    });
                }
                LegendKind::LidarView => self.lidar_legend(ui),
                LegendKind::PointClouds => {
                    ui.strong(lang.text("legend-points"));
                    let classes: Vec<(u8, &str)> =
                        globecraft_render::live_layers::LIDAR_LEGEND_CLASSES
                            .into_iter()
                            .zip(POINT_CLASS_KEYS)
                            .collect();
                    two_columns(ui, "legend-points", &classes, |ui, (class, key)| {
                        let [r, g, b] = globecraft_render::live_layers::lidar_class_colour(*class);
                        swatch(ui, Color32::from_rgb(r, g, b), lang.text(key));
                    });
                    ui.label(lang.text("legend-points-height"));
                    swatch(
                        ui,
                        Color32::from_rgb(120, 230, 255),
                        lang.text("legend-points-coverage"),
                    );
                }
                LegendKind::Earthquakes => {
                    use super::user_layers::{DEPTH_BANDS_KM, depth_colour};
                    ui.strong(lang.text("legend-earthquakes"));
                    let mut low = 0.0;
                    for band in 0..=DEPTH_BANDS_KM.len() {
                        let range = match DEPTH_BANDS_KM.get(band) {
                            Some(high) => format!("{low:.0}–{high:.0} km"),
                            None => format!("{low:.0}+ km"),
                        };
                        swatch(ui, depth_colour(low + 1.0), &range);
                        low = DEPTH_BANDS_KM.get(band).copied().unwrap_or(low);
                    }
                    ui.label(lang.text("legend-earthquakes-help"));
                }
                LegendKind::Lightning => {
                    ui.strong(lang.text("legend-lightning"));
                    ramp(
                        ui,
                        super::lightning::colour,
                        &[(0.0, lang.text("legend-lightning-new")), (1.0, "5 min")],
                    );
                    ui.label(lang.text("legend-lightning-help"));
                }
                LegendKind::Cyclones => {
                    ui.strong(lang.text("legend-cyclones"));
                    two_columns(
                        ui,
                        "legend-cyclones",
                        &CYCLONE_CATEGORIES,
                        |ui, (key, wind_kmh)| {
                            swatch(
                                ui,
                                super::cyclones::category_colour(*wind_kmh),
                                lang.text(key),
                            );
                        },
                    );
                    let track = super::cyclones::category_colour(CYCLONE_CATEGORIES[3].1);
                    line_key(ui, track, false, lang.text("legend-cyclone-observed"));
                    line_key(ui, track, true, lang.text("legend-cyclone-forecast"));
                    line_key(
                        ui,
                        super::cyclones::CONE_COLOUR,
                        true,
                        lang.text("legend-cyclone-cone"),
                    );
                    for (knots, colour) in super::cyclones::RADII_COLOURS {
                        let text = lang.format(
                            "legend-cyclone-winds",
                            &[("knots", knots.to_string().into())],
                        );
                        line_key(ui, colour, false, &text);
                    }
                }
                LegendKind::MapLayers => {
                    let layers: Vec<_> = self.legend_layers().cloned().collect();
                    for (index, layer) in layers.iter().enumerate() {
                        if index > 0 {
                            ui.add_space(6.0);
                        }
                        ui.strong(&layer.name);
                        use super::user_layers::LegendImage;
                        match self.user_layers.legends.get(ui.ctx(), &self.runtime, layer) {
                            Some(LegendImage::Ready(texture)) => {
                                let size = texture.size_vec2();
                                let fit = ((ui.available_width() - 4.0).max(1.0) / size.x).min(1.0);
                                super::user_layers::legend_picture(ui, &texture, size * fit);
                            }
                            Some(LegendImage::Entries(entries)) => {
                                super::user_layers::legend_entries(ui, &entries);
                            }
                            Some(LegendImage::Failed) => {
                                ui.label(lang.text("legend-map-layer-failed"));
                            }
                            Some(LegendImage::Loading) | None => {
                                ui.label(lang.text("legend-map-layer-loading"));
                            }
                        }
                    }
                }
                LegendKind::AirQuality => {
                    ui.strong(lang.text("legend-air-quality"));
                    let mut low = 0.0;
                    for ((upper, colour), key) in
                        super::air_quality::PM25_BANDS.iter().zip(PM25_KEYS)
                    {
                        let range = if upper.is_finite() {
                            format!("{low:.1}–{upper:.1}")
                        } else {
                            format!("{low:.1}+")
                        };
                        let text = lang.format(
                            "legend-pm25-band",
                            &[("name", lang.text(key).into()), ("range", range.into())],
                        );
                        swatch(ui, *colour, &text);
                        low = *upper;
                    }
                }
            }
        }
        if !models.is_empty() {
            if !kinds.is_empty() {
                ui.separator();
            }
            ui.strong(lang.text("legend-models"));
            for name in models {
                ui.label(name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_radar_band_has_a_name() {
        assert_eq!(RADAR_BANDS.len(), RADAR_BAND_KEYS.len());
        assert!(RADAR_BANDS.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }
}
