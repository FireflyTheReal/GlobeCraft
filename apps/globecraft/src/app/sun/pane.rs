//! The Sun's tab of the side pane: its picture, what it does, the storms to come and the
//! eclipses; and an eclipse's part of the legend.
use super::shadow::{FULL, MOON_UP, RING};
use super::{App, Shown};
use crate::app::night::{decimal, whole};
use crate::app::ui::icons;
use crate::app::ui::theme::{Tokens, semibold};
use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use globecraft_core::eclipses::{self, Eclipse, Here, Kind};
use globecraft_core::layers::MapLayer;
use globecraft_data::solar::{Light, Storm, Weather, aurora_reaches};
use serde_json::{Value, json};

/// Kp from which the aurora leaves the far north, and the strongest there is.
const STORM_KP: f64 = 5.0;
const MOST_KP: f64 = 9.0;
const BARS_HEIGHT: f32 = 54.0;
const THREE_HOURS: f64 = 3.0 * 3_600.0;
/// How far back and ahead the bars go.
const BARS_FROM: f64 = 24.0 * 3_600.0;
/// An eclipse is played at this rate, hours a second.
const PLAY_HOURS: f64 = 0.2;

/// Green in quiet times, over yellow to red in the strongest storms (NOAA's scale).
fn storm_colour(kp: f64) -> Color32 {
    match kp {
        ..4.0 => Color32::from_rgb(110, 190, 120),
        ..5.0 => Color32::from_rgb(226, 206, 92),
        ..7.0 => Color32::from_rgb(240, 158, 66),
        _ => Color32::from_rgb(226, 84, 70),
    }
}

/// The key of an eclipse's sort: "Total eclipse of the Sun".
fn kind_key(eclipse: &Eclipse) -> &'static str {
    match (eclipse.lunar, eclipse.kind) {
        (true, Kind::Total) => "sun-moon-total",
        (true, Kind::Penumbral) => "sun-moon-penumbral",
        (true, _) => "sun-moon-partial",
        (false, Kind::Total) => "sun-total",
        (false, Kind::Annular) => "sun-annular",
        (false, Kind::Hybrid) => "sun-hybrid",
        (false, _) => "sun-partial",
    }
}

impl App {
    fn clock(&self, unix: f64) -> String {
        let zoned = crate::app::time::format_zoned(unix, self.time_zone_secs(unix));
        zoned.chars().skip(11).take(5).collect()
    }

    fn date_and_clock(&self, unix: f64) -> String {
        crate::app::time::format_zoned(unix, self.time_zone_secs(unix))
    }

    pub(in crate::app) fn sun_pane(&mut self, ui: &mut Ui) {
        let mut run: Vec<(&'static str, Value)> = Vec::new();
        if self.sun.shown.is_some() {
            self.eclipse_card(ui, &mut run);
            ui.separator();
        }
        self.sun_picture(ui, &mut run);
        ui.separator();
        self.sun_weather(ui, &mut run);
        ui.separator();
        self.eclipse_list(ui, &mut run);
        for (id, params) in run {
            self.run_reporting(id, params);
        }
    }

    fn sun_picture(&self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        ui.label(RichText::new(lang.text("sun-now")).font(semibold(15.0)));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for light in Light::ALL {
                let key = format!("sun-light-{}", light.code().replace('_', "-"));
                let words = lang.text(&key);
                let chosen = self.sun.light == light;
                if ui.selectable_label(chosen, words).clicked() && !chosen {
                    run.push(("sun.picture", json!({"light": light.code()})));
                }
            }
        });
        let side = ui.available_width().min(420.0);
        let (place, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
        ui.painter().rect_filled(place, 8.0, Color32::BLACK);
        match &self.sun.picture {
            Some((light, _, texture)) => {
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let tint = if *light == self.sun.light {
                    Color32::WHITE
                } else {
                    // The one before, until the new one is here.
                    Color32::from_gray(90)
                };
                ui.painter().image(texture.id(), place, whole, tint);
            }
            None if self.sun.failed.is_some() => {
                let font = egui::FontId::proportional(13.0);
                let words = lang.text("space-not-loaded");
                let middle = egui::Align2::CENTER_CENTER;
                (ui.painter()).text(place.center(), middle, words, font, Color32::GRAY);
            }
            None => {
                let spinner = Rect::from_center_size(place.center(), vec2(24.0, 24.0));
                ui.put(spinner, egui::Spinner::new());
            }
        }
        let about = format!("sun-about-{}", self.sun.light.code().replace('_', "-"));
        ui.label(lang.text(&about));
        ui.hyperlink_to(
            RichText::new("NASA/SDO, AIA, HMI").small(),
            "https://sdo.gsfc.nasa.gov/data/",
        );
    }

    fn sun_weather(&self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        let Some((_, weather)) = &self.sun.weather else {
            if self.sun.failed.is_some() {
                ui.weak(lang.text("space-not-loaded"));
            } else {
                ui.spinner();
            }
            return;
        };
        let groups = weather
            .regions
            .iter()
            .filter(|region| region.spots > 0)
            .count();
        let args = [
            ("number", weather.sunspot_number().to_string().into()),
            ("groups", groups.to_string().into()),
        ];
        ui.label(lang.format("sun-spots", &args))
            .on_hover_text(lang.text("sun-spots-help"));
        if let Some((class, when)) = &weather.flare {
            let args = [
                ("class", class.as_str().into()),
                ("time", self.date_and_clock(*when).into()),
            ];
            ui.label(lang.format("sun-flare", &args))
                .on_hover_text(lang.text("sun-flare-help"));
        }
        if let Some(chance) = weather
            .regions
            .iter()
            .map(|region| region.strong_flare)
            .max()
        {
            let args = [("percent", chance.to_string().into())];
            ui.label(lang.format("sun-flare-chance", &args));
        }
        ui.add_space(8.0);
        ui.label(RichText::new(lang.text("sun-storms")).font(semibold(13.0)))
            .on_hover_text(lang.text("sun-storms-help"));
        let now = globecraft_core::math::now_unix();
        self.storm_bars(ui, weather, now);
        if let Some(kp) = weather.kp_at(now) {
            let args = [
                ("kp", decimal(kp, 1, lang).into()),
                ("latitude", whole(aurora_reaches(kp).round(), lang).into()),
            ];
            ui.label(lang.format("sun-kp-now", &args));
        }
        if let Some(Storm { unix, kp, .. }) = weather.strongest_after(now) {
            let args = [
                ("kp", decimal(kp, 1, lang).into()),
                ("time", self.date_and_clock(unix).into()),
                ("latitude", whole(aurora_reaches(kp).round(), lang).into()),
            ];
            ui.label(lang.format("sun-kp-ahead", &args));
        }
        let mut aurora = self.layer(MapLayer::Aurora);
        let words = lang.text("sun-aurora-layer");
        if ui.checkbox(&mut aurora, words).changed() {
            if self.world().is_some() {
                run.push(("world.body", json!({"body": "earth"})));
            }
            run.push(("layer.show", json!({"layer": "aurora", "visible": aurora})));
        }
        ui.hyperlink_to(
            RichText::new("NOAA SWPC").small(),
            "https://www.swpc.noaa.gov/",
        );
    }

    /// Kp from yesterday to the end of the forecast, a bar for every three hours.
    fn storm_bars(&self, ui: &mut Ui, weather: &Weather, now: f64) {
        let storms: Vec<Storm> = (weather.storms.iter().copied())
            .filter(|storm| storm.unix > now - BARS_FROM)
            .collect();
        if storms.is_empty() {
            return;
        }
        let tokens = Tokens::get(ui.ctx());
        let size = vec2(ui.available_width().min(420.0), BARS_HEIGHT);
        let (place, response) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(place);
        let width = place.width() / storms.len() as f32;
        let height = |kp: f64| (kp / MOST_KP) as f32 * place.height();
        // From here on a storm is one.
        let line = place.bottom() - height(STORM_KP);
        let dashes = egui::Shape::dashed_line(
            &[pos2(place.left(), line), pos2(place.right(), line)],
            Stroke::new(1.0, tokens.text_dim.gamma_multiply(0.6)),
            4.0,
            4.0,
        );
        painter.extend(dashes);
        for (index, storm) in storms.iter().enumerate() {
            let left = place.left() + index as f32 * width;
            let bar = Rect::from_min_max(
                pos2(left + 1.0, place.bottom() - height(storm.kp).max(2.0)),
                pos2(left + width - 1.0, place.bottom()),
            );
            let is_now = (storm.unix..storm.unix + THREE_HOURS).contains(&now);
            let colour = storm_colour(storm.kp);
            let colour = if storm.measured || is_now {
                colour
            } else {
                colour.gamma_multiply(0.6)
            };
            painter.rect_filled(bar, CornerRadius::same(1), colour);
            if is_now {
                let above = pos2(bar.center().x, bar.top() - 5.0);
                painter.circle_filled(above, 2.4, tokens.text);
            }
        }
        if let Some(at) = response.hover_pos() {
            let index = ((at.x - place.left()) / width) as usize;
            if let Some(storm) = storms.get(index) {
                let time = self.date_and_clock(storm.unix);
                let words = format!("{time}: Kp {}", decimal(storm.kp, 1, self.lang));
                response.on_hover_text(words);
            }
        }
    }

    fn eclipse_list(&self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        ui.label(RichText::new(lang.text("sun-eclipses")).font(semibold(15.0)));
        let Some((_, list)) = &self.sun.eclipses else {
            ui.spinner();
            return;
        };
        for eclipse in list {
            let chosen = (self.sun.shown.as_ref())
                .is_some_and(|shown| (shown.eclipse.unix - eclipse.unix).abs() < 60.0);
            let day: String = self.date_and_clock(eclipse.unix).chars().take(10).collect();
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(chosen, day).clicked() {
                    run.push(("sun.eclipse", eclipse_params(eclipse)));
                }
                ui.label(lang.text(kind_key(eclipse)));
            });
        }
    }

    /// The eclipse on the globe: where, when, and how it goes in the middle of the view.
    fn eclipse_card(&self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        let Some(Shown { eclipse, .. }) = &self.sun.shown else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(lang.text(kind_key(eclipse))).font(semibold(17.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::icon_button(ui, "close", lang.text("sun-clear")).clicked() {
                    run.push(("sun.eclipse", json!({})));
                    run.push(("time.set", json!({"time": "now"})));
                }
            });
        });
        let args = [("time", self.date_and_clock(eclipse.unix).into())];
        ui.label(lang.format("sun-greatest", &args));
        let args = [
            ("from", self.clock(eclipse.lasts.0).into()),
            ("to", self.clock(eclipse.lasts.1).into()),
        ];
        ui.label(lang.format("sun-lasts", &args));
        if eclipse.lunar {
            let percent = whole((eclipse.magnitude.min(1.0) * 100.0).round(), lang);
            let key = if eclipse.kind == Kind::Penumbral {
                "sun-moon-in-half-shadow"
            } else {
                "sun-moon-in-shadow"
            };
            ui.label(lang.format(key, &[("percent", percent.into())]));
            ui.label(lang.text("sun-moon-seen"));
            ui.add_space(4.0);
            ui.label(RichText::new(lang.text("sun-here")).font(semibold(13.0)))
                .on_hover_text(lang.text("sun-here-help"));
            let up = eclipses::Stand::at(eclipse.unix)
                .map_or(0.0, |stand| stand.moon_up(self.cam.lat, self.cam.lon));
            if up > 0.0 {
                let args = [("degrees", whole(up.round(), lang).into())];
                ui.label(lang.format("sun-moon-height-here", &args));
            } else {
                ui.label(lang.text("sun-moon-below-here"));
            }
        } else {
            ui.add_space(4.0);
            ui.label(RichText::new(lang.text("sun-here")).font(semibold(13.0)))
                .on_hover_text(lang.text("sun-here-help"));
            match eclipses::at_place(eclipse, self.cam.lat, self.cam.lon) {
                Some(here) => self.eclipse_here(ui, eclipse, &here),
                None => {
                    ui.label(lang.text("sun-not-here"));
                }
            }
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let playing = self.time.speed() != 0.0;
            let (icon, key) = if playing {
                ("pause", "cmd-time-pause")
            } else {
                ("run", "sun-play")
            };
            if icons::button(ui, icon, lang.text(key)).clicked() {
                if playing {
                    run.push(("time.pause", json!({})));
                } else {
                    // Once over, from its beginning again.
                    let unix = self.scene_unix();
                    if !(eclipse.lasts.0..eclipse.lasts.1 - 60.0).contains(&unix)
                        || (unix - eclipse.unix).abs() < 1.0
                    {
                        run.push(("time.set", json!({"time": eclipse.lasts.0})));
                    }
                    run.push(("time.play", json!({"hours_per_second": PLAY_HOURS})));
                }
            }
            if icons::button(ui, "history", lang.text("sun-to-greatest")).clicked() {
                run.push(("time.pause", json!({})));
                run.push(("time.set", json!({"time": eclipse.unix})));
            }
        });
    }

    fn eclipse_here(&self, ui: &mut Ui, eclipse: &Eclipse, here: &Here) {
        let lang = self.lang;
        let percent = whole((here.seen.hidden * 100.0).round(), lang);
        let args = [
            ("percent", percent.into()),
            ("time", self.clock(here.greatest).into()),
        ];
        ui.label(lang.format("sun-hidden-here", &args));
        if here.full_secs >= 1.0 {
            let secs = here.full_secs.round() as u64;
            let long = format!("{}:{:02}", secs / 60, secs % 60);
            let key = if eclipse.kind == Kind::Annular || here.seen.annular {
                "sun-ring-here"
            } else {
                "sun-total-here"
            };
            ui.label(lang.format(key, &[("time", long.into())]));
        }
        let args = [
            ("from", self.clock(here.begins).into()),
            ("to", self.clock(here.ends).into()),
        ];
        ui.label(lang.format("sun-from-to-here", &args));
        let up = here.seen.sun_up;
        if up < 0.0 {
            ui.label(lang.text("sun-below-here"));
        } else {
            let args = [("degrees", whole(up.round(), lang).into())];
            ui.label(lang.format("sun-height-here", &args));
        }
    }

    /// The signs of an eclipse on the globe, in the legend.
    pub(in crate::app) fn eclipse_legend(&self, ui: &mut Ui) {
        const SYMBOL: f32 = 22.0;
        let Some(shown) = &self.sun.shown else {
            return;
        };
        let lang = self.lang;
        let ring = shown.eclipse.kind == Kind::Annular;
        let signs: Vec<(Color32, bool, &str)> = if shown.eclipse.lunar {
            vec![(MOON_UP, false, "sun-legend-moon-up")]
        } else if shown.eclipse.kind == Kind::Partial {
            vec![(Color32::from_black_alpha(150), true, "sun-legend-shade")]
        } else {
            vec![
                if ring {
                    (RING, false, "sun-legend-ring")
                } else {
                    (FULL, false, "sun-legend-path")
                },
                (Color32::WHITE, false, "sun-legend-shadow"),
                (Color32::from_black_alpha(150), true, "sun-legend-shade"),
            ]
        };
        ui.strong(lang.text(kind_key(&shown.eclipse)));
        for (colour, filled, key) in signs {
            ui.horizontal(|ui| {
                let (place, _) = ui.allocate_exact_size(vec2(SYMBOL, SYMBOL), Sense::hover());
                let ground = Color32::from_rgb(70, 98, 74);
                ui.painter().rect_filled(place, 4.0, ground);
                if filled {
                    ui.painter().rect_filled(place.shrink(3.0), 3.0, colour);
                } else {
                    let line = [place.left_center(), place.right_center()];
                    ui.painter().line_segment(line, Stroke::new(2.2, colour));
                }
                ui.add(egui::Label::new(lang.text(key)).wrap());
            });
        }
        ui.separator();
    }
}

/// The command's words for an eclipse of the list.
fn eclipse_params(eclipse: &Eclipse) -> Value {
    let day = globecraft_core::time::format_utc(eclipse.unix);
    let day: String = day.chars().take(10).collect();
    json!({"date": day, "of": if eclipse.lunar { "moon" } else { "sun" }})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_eclipse_of_the_list_is_found_again_by_its_words() {
        for eclipse in eclipses::next(1_798_243_200.0, 4) {
            let params = eclipse_params(&eclipse);
            let day = globecraft_core::time::parse_iso(params["date"].as_str().unwrap()).unwrap();
            let again = eclipses::next(day - globecraft_core::time::DAY_SECS, 4);
            let same = again.iter().find(|one| one.lunar == eclipse.lunar).unwrap();
            assert!((same.unix - eclipse.unix).abs() < 5.0);
        }
    }

    #[test]
    fn storms_have_noaas_colours() {
        assert_eq!(storm_colour(2.0), storm_colour(3.9));
        assert_ne!(storm_colour(4.0), storm_colour(5.0));
        assert_ne!(storm_colour(6.0), storm_colour(8.0));
    }
}
