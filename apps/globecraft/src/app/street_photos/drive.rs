//! Driving along by itself (`photo.drive`): the large view goes from photo to photo,
//! along the street or along the ruler's line, and turns as the way does.
use super::StreetPhotoState;
use crate::app::App;
use eframe::egui;
use globecraft_core::commands::params::DrivePhotos;
use globecraft_data::settings::street_view::SPEEDS;
use globecraft_data::street_photos::Photo;
use globecraft_data::street_photos::drive::{Drive, LOOK_WITHIN_M, Onward, Route};
use globecraft_data::street_photos::near::{NearPick, Wish, bearing};
use serde_json::{Value, json};

/// The view turns along with the way by this share of what is left each second, and this
/// much at least (degrees a second).
const TURN_SHARE: f64 = 2.2;
const TURN_LEAST_DEG: f64 = 12.0;
/// So many photos that do not load end a drive.
const MOST_FAILED: u32 = 4;

/// A drive in the large view.
pub(super) struct Driving {
    drive: Drive,
    /// A photo is looked for farther along the line.
    seeking: Option<NearPick>,
    failed: u32,
    /// The photo its last step was reckoned from: one step for each.
    from: Option<std::sync::Arc<str>>,
}

impl Driving {
    pub(super) fn new(drive: Drive) -> Self {
        Self {
            drive,
            seeking: None,
            failed: 0,
            from: None,
        }
    }

    /// The photo gone to shows now.
    pub(super) fn arrived(&mut self, photo: &Photo) {
        self.failed = 0;
        self.drive.arrived(photo);
    }

    /// It did not load; whether to go on without it.
    pub(super) fn missed(&mut self, photo: &Photo) -> bool {
        self.failed += 1;
        self.from = None;
        self.drive.arrived(photo);
        self.failed <= MOST_FAILED
    }

    /// How much of its line is gone (0 to 1), when it has one.
    pub(super) fn gone(&self) -> Option<f64> {
        self.drive.gone()
    }
}

impl StreetPhotoState {
    /// Whether the large view drives along.
    pub(super) fn driving(&self) -> bool {
        (self.selected.as_ref()).is_some_and(|selected| selected.driving.is_some())
    }
}

impl App {
    /// `photo.drive`: starts or stops, and sets how fast.
    pub(super) fn drive_photos(&mut self, asked: &DrivePhotos) -> Result<Value, String> {
        if let Some(speed) = asked.speed {
            let speed = u8::try_from(speed)
                .ok()
                .filter(|speed| SPEEDS.contains(speed));
            self.settings.street_view.speed = speed.ok_or("speed: 1 slow, 2 usual, 3 fast")?;
        }
        let was = self.map_data.photos.driving();
        let line = asked.line == Some(true);
        let on = asked
            .on
            .unwrap_or(line || (asked.speed.is_none() && !was) || was && asked.speed.is_some());
        if on == was && !line {
            return Ok(json!({"on": on, "speed": self.settings.street_view.speed}));
        }
        if !on {
            if let Some(selected) = &mut self.map_data.photos.selected {
                selected.driving = None;
            }
            return Ok(json!({"on": false}));
        }
        let route = if line {
            let drawn = self.measure.paths.paths().find(|points| points.len() >= 2);
            let route = drawn.and_then(|points| Route::new(points.to_vec()));
            Some(route.ok_or_else(|| self.lang.text("photo-drive-no-line").to_owned())?)
        } else {
            None
        };
        let photos = &mut self.map_data.photos;
        let shown = (photos.selected.as_mut()).filter(|selected| selected.large && !line);
        match (shown, route) {
            (Some(selected), None) => {
                let toward = selected
                    .bearing_deg()
                    .or_else(|| selected.photo.heading_deg.map(f64::from));
                let mut driving = Driving::new(Drive::on(toward.unwrap_or_default()));
                driving.arrived(&selected.photo);
                selected.view.driven_deg = toward;
                selected.driving = Some(driving);
            }
            (_, Some(route)) => {
                // From the line's beginning, wherever one is.
                let (start, _) = route.at(0.0);
                self.photo_near(Wish {
                    filter: self.settings.street_view.filter,
                    ..Wish::stand(start)
                })?;
                let photos = &mut self.map_data.photos;
                match &mut photos.selected {
                    // One in memory shows at once.
                    Some(selected) if photos.landing.is_none() => {
                        selected.drive_along(route);
                    }
                    _ => photos.landing_drive = Some(route),
                }
            }
            (None, None) => return Err("no photo is shown large (photo.near)".into()),
        }
        Ok(json!({"on": true, "speed": self.settings.street_view.speed}))
    }

    /// Goes on with a drive: to the next photo once the one shown was seen long enough.
    pub(super) fn go_on_driving(&mut self, ctx: &egui::Context) {
        let stay = self.settings.street_view.stay_s();
        let filter = self.settings.street_view.filter;
        let now = ctx.input(|input| input.time);
        let Some(selected) = &self.map_data.photos.selected else {
            return;
        };
        let photo = selected.photo.clone();
        let near = self.photos_around(&photo);
        let runtime = &self.runtime;
        let Some(selected) = &mut self.map_data.photos.selected else {
            return;
        };
        let (Some(driving), Some(Ok(shown))) = (&mut selected.driving, &selected.shown) else {
            return;
        };
        if !selected.large {
            selected.driving = None;
            return;
        }
        ctx.request_repaint_after_secs(0.05);
        if selected.stepping {
            return;
        }
        // One that looks at something first, or measures, is not driven away.
        if selected.view.measuring.is_some() || selected.compare.is_some() {
            return;
        }
        let onward = if let Some(seeking) = &driving.seeking {
            match seeking.take() {
                None => return,
                Some(found) => {
                    driving.seeking = None;
                    let new = found.ok().flatten().filter(|found| found.id != photo.id);
                    match new {
                        Some(found) => Onward::Photo(globecraft_data::street_photos::walk::Way {
                            bearing_deg: bearing((photo.lat, photo.lon), (found.lat, found.lon)),
                            metres: 0.0,
                            photo: found,
                        }),
                        None => driving.drive.next(&photo, &near, &[]),
                    }
                }
            }
        } else {
            let seen = shown.since.is_some_and(|since| now - since >= stay);
            if !seen || driving.from.as_ref() == Some(&photo.id) {
                return;
            }
            driving.from = Some(photo.id.clone());
            let same_drive: Vec<&Photo> = shown.previous.iter().chain(&shown.next).collect();
            driving.drive.next(&photo, &near, &same_drive)
        };
        match onward {
            Onward::Photo(way) => {
                let before = selected.view.driven_deg;
                let toward = driving.drive.bearing_deg;
                if let Some(before) = before {
                    let turn = (toward - before + 180.0).rem_euclid(360.0) - 180.0;
                    selected.view.turning_deg += turn;
                }
                selected.view.driven_deg = Some(toward);
                if let Err(error) = self.go_to_photo(Some(way.photo)) {
                    self.end_drive(error);
                }
            }
            Onward::Look(place) => {
                let wish = Wish {
                    filter,
                    within_m: Some(LOOK_WITHIN_M),
                    ..Wish::stand(place)
                };
                let ctx = ctx.clone();
                driving.seeking = Some(NearPick::start(runtime, wish, move || {
                    ctx.request_repaint();
                }));
            }
            Onward::End => self.end_drive(self.lang.text("photo-drive-end").to_owned()),
        }
    }

    /// Ends a drive, and says why.
    pub(super) fn end_drive(&mut self, why: String) {
        if let Some(selected) = &mut self.map_data.photos.selected
            && selected.driving.take().is_some()
        {
            selected.view.driven_deg = None;
            self.status = why;
        }
    }
}

impl super::SelectedPhoto {
    /// Begins a drive along `route` at the photo that opens, looking the way it leads.
    pub(super) fn drive_along(&mut self, route: Route) {
        let drive = Drive::along(route, Some(&self.photo));
        self.aim = Some(super::Aim {
            bearing_deg: Some(drive.bearing_deg),
            ..super::Aim::default()
        });
        self.view.driven_deg = Some(drive.bearing_deg);
        self.driving = Some(Driving::new(drive));
    }
}

impl super::large::View {
    /// Turns a little farther along with the way, `dt` seconds after the last time.
    pub(super) fn turn_along(&mut self, dt: f64) {
        if self.turning_deg == 0.0 {
            return;
        }
        let most = (self.turning_deg.abs() * TURN_SHARE).max(TURN_LEAST_DEG) * dt.min(0.1);
        let turn = self.turning_deg.clamp(-most, most);
        self.look.yaw_deg = (self.look.yaw_deg + turn).rem_euclid(360.0);
        self.turning_deg -= turn;
        if self.turning_deg.abs() < 0.05 {
            self.turning_deg = 0.0;
        }
    }
}
