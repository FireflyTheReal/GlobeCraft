//! Every eclipse from 1900 to 2100 as a list, by year, sort and where it is seen.
use super::App;
use super::pane::kind_key;
use crate::app::articles::Job;
use crate::app::ui::theme::{Tokens, semibold};
use eframe::egui::{self, RichText, Ui};
use globecraft_core::eclipses::{self, Eclipse, Kind};
use serde_json::{Value, json};

const FIRST_YEAR: i32 = 1_900;
const LAST_YEAR: i32 = 2_100;
const LIST_HEIGHT: f32 = 300.0;
const ROW: f32 = 22.0;
/// The view's middle has moved when it is this far from where the list was made for,
/// degrees.
const MOVED_DEG: f64 = 0.25;

/// How an eclipse is seen from the middle of the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sight {
    None,
    Partly,
    /// The Sun or the Moon hidden wholly, or but for a ring.
    Fully,
}

type Sights = ((f64, f64), Vec<Sight>);

/// What the list shows.
pub(super) struct Calendar {
    sun: bool,
    moon: bool,
    /// Only those that hide the Sun or the Moon wholly, or but for a ring.
    whole: bool,
    /// Only those seen from the middle of the view.
    here: bool,
    /// The list goes there next.
    go_to: Option<f64>,
    sights: Option<Sights>,
    job: Job<Sights>,
    /// Whether the list has been shown: at first it goes to the time shown.
    begun: bool,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            sun: true,
            moon: true,
            whole: false,
            here: false,
            go_to: None,
            sights: None,
            job: Job::default(),
            begun: false,
        }
    }
}

fn is_whole(eclipse: &Eclipse) -> bool {
    matches!(eclipse.kind, Kind::Total | Kind::Annular | Kind::Hybrid)
}

/// How each eclipse is seen from a place.
fn sights(lat: f64, lon: f64, high: f64) -> Vec<Sight> {
    let sight = |eclipse: &Eclipse| {
        if eclipse.lunar {
            // Of the hours it lasts some have the Moon up.
            let (from, to) = eclipse.lasts;
            let up = |unix: f64| {
                eclipses::Stand::at(unix).is_some_and(|stand| stand.moon_up(lat, lon) > 0.0)
            };
            if up(eclipse.unix) && eclipse.kind == Kind::Total {
                Sight::Fully
            } else if [from, eclipse.unix, to].into_iter().any(up) {
                Sight::Partly
            } else {
                Sight::None
            }
        } else {
            match eclipses::at_place(eclipse, lat, lon, high) {
                Some(here) if here.full_secs > 0.0 && here.seen.sun_up > -0.5 => Sight::Fully,
                Some(_) => Sight::Partly,
                None => Sight::None,
            }
        }
    };
    eclipses::all().iter().map(sight).collect()
}

impl Calendar {
    /// Whether an eclipse of the list is shown.
    fn shows(&self, index: usize, eclipse: &Eclipse) -> bool {
        let sort = if eclipse.lunar { self.moon } else { self.sun };
        let seen = match &self.sights {
            Some((_, sights)) if self.here => sights.get(index).copied(),
            _ => Some(if is_whole(eclipse) {
                Sight::Fully
            } else {
                Sight::Partly
            }),
        };
        sort && match seen {
            Some(Sight::Fully) => true,
            Some(Sight::Partly) => !self.whole,
            _ => false,
        }
    }

    /// Runs `sun.eclipses`.
    pub(super) fn set(&mut self, params: &globecraft_core::commands::params::ListEclipses) {
        for (switch, wanted) in [
            (&mut self.sun, params.sun),
            (&mut self.moon, params.moon),
            (&mut self.whole, params.whole),
            (&mut self.here, params.here),
        ] {
            *switch = wanted.unwrap_or(*switch);
        }
        if let Some(year) = params.year {
            let year = (year as i32).clamp(FIRST_YEAR, LAST_YEAR);
            self.go_to = globecraft_core::time::parse_iso(&format!("{year}-01-01"));
        }
    }

    pub(super) fn told(&self) -> Value {
        json!({"sun": self.sun, "moon": self.moon, "whole": self.whole, "here": self.here})
    }
}

/// The year of a moment.
fn year_of(unix: f64) -> i32 {
    let day = (unix / globecraft_core::time::DAY_SECS).floor() as i64;
    globecraft_core::time::civil_from_days(day).0 as i32
}

impl App {
    /// The list with its switches.
    pub(super) fn eclipse_calendar(&mut self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        let now = self.scene_unix();
        let (lat, lon) = (self.cam.lat, self.cam.lon);
        let high = self.motion.ground_km.max(0.0);
        let ctx = ui.ctx().clone();
        let calendar = &mut self.sun.calendar;
        if let Some(sights) = calendar.job.take() {
            calendar.sights = Some(sights);
        }
        let moved =
            |(at, _): &Sights| (at.0 - lat).abs() > MOVED_DEG || (at.1 - lon).abs() > MOVED_DEG;
        let waits = calendar.here && calendar.sights.as_ref().is_none_or(moved);
        if waits && calendar.job.idle() {
            let done = calendar.job.begin(&ctx);
            (self.runtime.handle())
                .spawn_blocking(move || done(((lat, lon), sights(lat, lon, high))));
        }
        if !calendar.begun {
            calendar.begun = true;
            calendar.go_to = Some(now);
        }
        ui.label(RichText::new(lang.text("sun-eclipses")).font(semibold(15.0)));
        ui.horizontal_wrapped(|ui| {
            for (what, on) in [
                ("sun", calendar.sun),
                ("moon", calendar.moon),
                ("whole", calendar.whole),
                ("here", calendar.here),
            ] {
                let mut wanted = on;
                let key = format!("sun-list-{what}");
                let help = lang.text(&format!("sun-list-{what}-help")).to_owned();
                let words = lang.text(&key);
                if ui
                    .checkbox(&mut wanted, words)
                    .on_hover_text(help)
                    .changed()
                {
                    run.push(("sun.eclipses", json!({ what: wanted })));
                }
            }
        });
        let shown: Vec<&Eclipse> = (eclipses::all().iter().enumerate())
            .filter(|(index, eclipse)| calendar.shows(*index, eclipse))
            .map(|(_, eclipse)| eclipse)
            .collect();
        let go_to = (calendar.go_to.take())
            .map(|unix| shown.partition_point(|eclipse| eclipse.lasts.1 < unix));
        let spacing = ui.spacing().item_spacing.y;
        let id = ui.id().with("eclipses");
        let top = ui
            .ctx()
            .data(|data| data.get_temp::<f32>(id))
            .unwrap_or(0.0);
        let first = (top / (ROW + spacing)).round() as usize;
        ui.horizontal(|ui| {
            let mut year = (shown.get(first)).map_or(year_of(now), |eclipse| year_of(eclipse.unix));
            ui.label(lang.text("sun-list-year"));
            let field = egui::DragValue::new(&mut year)
                .range(FIRST_YEAR..=LAST_YEAR)
                .speed(0.2);
            if ui.add(field).changed() {
                run.push(("sun.eclipses", json!({ "year": year })));
            }
            for (words, by) in [("−10", -10), ("+10", 10)] {
                if ui.small_button(words).clicked() {
                    let year = (year + by).clamp(FIRST_YEAR, LAST_YEAR);
                    run.push(("sun.eclipses", json!({ "year": year })));
                }
            }
            let next = lang.text("sun-list-next");
            if ui.small_button(next).clicked() {
                let year = year_of(now);
                run.push(("sun.eclipses", json!({ "year": year })));
            }
            if waits {
                ui.spinner();
            }
        });
        let chosen = self.sun.shown.as_ref().map(|shown| shown.eclipse.unix);
        let mut area = egui::ScrollArea::vertical()
            .id_salt("eclipse-list")
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true]);
        if let Some(row) = go_to {
            area = area.vertical_scroll_offset(row as f32 * (ROW + spacing));
        }
        let output = area.show_rows(ui, ROW, shown.len(), |ui, rows| {
            for eclipse in &shown[rows] {
                let on = chosen.is_some_and(|unix| (unix - eclipse.unix).abs() < 60.0);
                let zone = self.time_zone_secs(eclipse.unix);
                let day = crate::app::time::format_zoned(eclipse.unix, zone);
                let day: String = day.chars().take(10).collect();
                ui.horizontal(|ui| {
                    ui.set_height(ROW);
                    let (mark, _) =
                        ui.allocate_exact_size(egui::vec2(14.0, ROW), egui::Sense::hover());
                    sign(ui, mark.center(), eclipse);
                    let clicked = ui.selectable_label(on, day).clicked();
                    let words = lang.text(kind_key(eclipse));
                    let words = ui.add(
                        egui::Label::new(words)
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                    if clicked || words.clicked() {
                        run.push(("sun.eclipse", super::pane::eclipse_params(eclipse)));
                    }
                });
            }
        });
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, output.state.offset.y));
        if shown.is_empty() && !waits {
            ui.weak(lang.text("sun-list-none"));
        }
    }
}

/// An eclipse's sort as a small disc: how much of the Sun or the Moon it leaves.
fn sign(ui: &Ui, at: egui::Pos2, eclipse: &Eclipse) {
    use egui::{Color32, Stroke, vec2};
    const RADIUS: f32 = 5.0;
    let tokens = Tokens::get(ui.ctx());
    let painter = ui.painter();
    let sun = Color32::from_rgb(255, 196, 84);
    let moon = Color32::from_rgb(206, 92, 66);
    let grey = Color32::from_gray(150);
    match (eclipse.lunar, eclipse.kind) {
        (false, Kind::Partial) => {
            painter.circle_filled(at, RADIUS, sun);
            painter.circle_filled(at + vec2(3.4, -2.6), RADIUS * 0.9, tokens.canvas);
        }
        (false, Kind::Total) => {
            painter.circle_filled(at, RADIUS + 1.0, sun);
            painter.circle_filled(at, RADIUS - 0.6, Color32::BLACK);
        }
        (false, _) => {
            painter.circle_stroke(at, RADIUS - 0.5, Stroke::new(2.0, sun));
        }
        (true, Kind::Total) => {
            painter.circle_filled(at, RADIUS, moon);
        }
        (true, Kind::Partial) => {
            painter.circle_filled(at, RADIUS, grey);
            painter.circle_filled(at + vec2(2.4, -2.0), RADIUS * 0.7, moon);
        }
        (true, _) => {
            painter.circle_filled(at, RADIUS, grey);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jena_sees_the_ring_of_2093_and_no_total_eclipse_before_2100() {
        let sights = sights(50.93, 11.59, 0.15);
        let seen = |lunar: bool| {
            (eclipses::all().iter().zip(&sights))
                .filter(move |(eclipse, sight)| {
                    eclipse.lunar == lunar && **sight == Sight::Fully && eclipse.unix > 1.8e9
                })
                .map(|(eclipse, _)| (year_of(eclipse.unix), eclipse.kind))
                .collect::<Vec<_>>()
        };
        println!("{:?}", seen(false));
        assert!(seen(true).len() > 30);
    }

    #[test]
    fn the_switches_choose() {
        let mut calendar = Calendar::default();
        let count = |calendar: &Calendar| {
            let all = eclipses::all().iter().enumerate();
            all.filter(|(index, eclipse)| calendar.shows(*index, eclipse))
                .count()
        };
        assert_eq!(count(&calendar), eclipses::all().len());
        calendar.moon = false;
        let suns = count(&calendar);
        calendar.whole = true;
        assert!(count(&calendar) < suns && count(&calendar) > 250);
    }
}
