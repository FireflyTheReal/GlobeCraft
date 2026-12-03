//! Earth Yesterday's date in the ribbon (Map › Imagery), in place of Wayback's release
//! date while it shows: ◀ ▶ a day and a calendar of the days GIBS holds. Earth
//! Yesterday shows the day before the app's time, so both move the app's time
//! (`time.step`, `time.set`): the sun and every dated layer follow (Julien,
//! 2026-12-02: the Wayback calendar showed under Earth Yesterday and did nothing).
use crate::app::App;
use eframe::egui::{self, Ui};
use globecraft_core::time::{DAY_SECS, civil_from_days, days_from_civil};
use serde_json::json;

/// The first day of MODIS Terra's true colour on GIBS (2000-02-24), in days since 1970.
const FIRST_YESTERDAY_DAY: i64 = 11_011;
/// Hours one ◀ or ▶ moves the app's time.
const DAY_HOURS: f64 = 24.0;
const CALENDAR_MAX_HEIGHT_POINTS: f32 = 360.0;
const CALENDAR_DAY_WIDTH_POINTS: f32 = 26.0;
const DAYS_PER_WEEK: i64 = 7;
/// 1970-01-01 was a Thursday: its index from Monday.
const EPOCH_WEEKDAY_FROM_MONDAY: i64 = 3;

impl App {
    pub(super) fn yesterday_stepper(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        ui.add_space(14.0);
        ui.label(egui::RichText::new(lang.text("ribbon-imagery-date")).size(11.0));
        let scene = self.scene_unix();
        // The day shown (the day before the app's) and the newest GIBS holds.
        let shown = (scene / DAY_SECS).floor() as i64 - 1;
        let newest = (globecraft_core::math::now_unix() / DAY_SECS).floor() as i64 - 1;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(shown > FIRST_YESTERDAY_DAY, egui::Button::new("◀").small())
                .on_hover_text(lang.text("yesterday-older-tooltip"))
                .clicked()
            {
                self.run_reporting("time.step", json!({"hours": -DAY_HOURS}));
            }
            if let Some(day) = calendar(ui, shown, newest) {
                // The same time of day, a day after the one picked.
                let unix = (day + 1) as f64 * DAY_SECS + scene.rem_euclid(DAY_SECS);
                self.run_reporting(
                    "time.set",
                    json!({"time": globecraft_core::time::iso_utc(unix)}),
                );
            }
            if ui
                .add_enabled(shown < newest, egui::Button::new("▶").small())
                .on_hover_text(lang.text("yesterday-newer-tooltip"))
                .clicked()
            {
                self.run_reporting("time.step", json!({"hours": DAY_HOURS}));
            }
        });
    }
}

/// The date's drop-down: years (newest first), each a menu of its months, each a
/// month's days from Monday. Returns the day picked this frame (days since 1970).
fn calendar(ui: &mut Ui, shown: i64, newest: i64) -> Option<i64> {
    let (shown_year, shown_month, _) = civil_from_days(shown);
    let (first_year, _, _) = civil_from_days(FIRST_YESTERDAY_DAY);
    let (newest_year, _, _) = civil_from_days(newest);
    let mut picked = None;
    let date = globecraft_core::time::date_utc(shown as f64 * DAY_SECS);
    let button = egui::RichText::new(format!("{date} ⏷"))
        .monospace()
        .size(11.5);
    ui.push_id("ribbon_yesterday_date", |ui| {
        ui.menu_button(button, |ui| {
            egui::ScrollArea::vertical()
                .max_height(CALENDAR_MAX_HEIGHT_POINTS)
                .show(ui, |ui| {
                    for year in (first_year..=newest_year.max(first_year)).rev() {
                        let mut label = egui::RichText::new(year.to_string()).monospace();
                        if year == shown_year {
                            label = label.strong();
                        }
                        ui.menu_button(label, |ui| {
                            for month in 1..=12u32 {
                                let first = days_from_civil(year, i64::from(month), 1);
                                if first > newest
                                    || days_from_civil(year, i64::from(month) + 1, 1)
                                        <= FIRST_YESTERDAY_DAY
                                {
                                    continue;
                                }
                                let mut label =
                                    egui::RichText::new(format!("{year:04}-{month:02}"))
                                        .monospace();
                                if (year, month) == (shown_year, shown_month) {
                                    label = label.strong();
                                }
                                ui.menu_button(label, |ui| {
                                    if let Some(day) = month_grid(ui, year, month, shown, newest) {
                                        picked = Some(day);
                                        ui.close();
                                    }
                                });
                            }
                        });
                    }
                });
        });
    });
    picked
}

/// A month's days in weeks from Monday; days GIBS does not hold are greyed out.
fn month_grid(ui: &mut Ui, year: i64, month: u32, shown: i64, newest: i64) -> Option<i64> {
    let first = days_from_civil(year, i64::from(month), 1);
    let next = days_from_civil(year, i64::from(month) + 1, 1);
    let lead = (first + EPOCH_WEEKDAY_FROM_MONDAY).rem_euclid(DAYS_PER_WEEK);
    let mut picked = None;
    egui::Grid::new(("yesterday_month", year, month))
        .spacing([2.0, 2.0])
        .show(ui, |ui| {
            for _ in 0..lead {
                ui.label("");
            }
            for day in first..next {
                let held = (FIRST_YESTERDAY_DAY..=newest).contains(&day);
                let text = egui::RichText::new(format!("{:>2}", day - first + 1)).monospace();
                let button = egui::Button::selectable(day == shown, text)
                    .min_size(egui::vec2(CALENDAR_DAY_WIDTH_POINTS, 0.0));
                if ui.add_enabled(held, button).clicked() {
                    picked = Some(day);
                }
                if (day + EPOCH_WEEKDAY_FROM_MONDAY + 1).rem_euclid(DAYS_PER_WEEK) == 0 {
                    ui.end_row();
                }
            }
        });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_day_and_the_weekdays_are_right() {
        assert_eq!(days_from_civil(2000, 2, 24), FIRST_YESTERDAY_DAY);
        // 2 Dec 2026 is a Wednesday: two days after Monday.
        let day = days_from_civil(2026, 12, 2);
        assert_eq!(
            (day + EPOCH_WEEKDAY_FROM_MONDAY).rem_euclid(DAYS_PER_WEEK),
            2
        );
        // December's days from 2026-12-01 (Tuesday).
        assert_eq!(days_from_civil(2026, 13, 1), days_from_civil(2027, 1, 1));
    }
}
