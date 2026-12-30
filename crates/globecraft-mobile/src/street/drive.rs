//! Driving along by itself: from photo to photo along the street, or along the measured
//! line.
use super::{Seen, Street};
use crate::Globe;
use globecraft_data::runtime::ServiceRuntime;
use globecraft_data::settings::street_view::SPEEDS;
use globecraft_data::street_photos::Photo;
use globecraft_data::street_photos::drive::{Drive, LOOK_WITHIN_M, Onward, Route};
use globecraft_data::street_photos::near::{NearPick, Wish};
use std::sync::Arc;

/// So many photos that do not load end a drive.
const MOST_FAILED: u32 = 4;

pub(super) struct Driving {
    pub(super) drive: Drive,
    /// A photo is looked for farther along the line.
    seeking: Option<NearPick>,
    failed: u32,
    /// The photo its last step was reckoned from: one step for each.
    from: Option<Arc<str>>,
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

    pub(super) fn arrived(&mut self, photo: &Photo) {
        self.failed = 0;
        self.drive.arrived(photo);
    }

    /// A photo did not load; whether to go on without it.
    pub(super) fn missed(&mut self, photo: &Photo) -> bool {
        self.failed += 1;
        self.from = None;
        self.drive.arrived(photo);
        self.failed <= MOST_FAILED
    }
}

impl Street {
    /// To the next photo once the one shown was seen for `stay_s` seconds.
    pub(super) fn drive_on(&mut self, runtime: &ServiceRuntime, stay_s: f64) {
        if self.coming.is_some() || self.finding.is_some() {
            return;
        }
        // One that measures or compares is not driven away.
        if self.measuring.is_some() || self.compare.is_some() {
            return;
        }
        let (Some(driving), Some(shown)) = (&mut self.driving, &self.shown) else {
            return;
        };
        let photo = shown.photo();
        let next = &mut driving.drive;
        let onward = if let Some(seeking) = &driving.seeking {
            let Some(found) = seeking.take() else {
                return;
            };
            driving.seeking = None;
            match found.ok().flatten().filter(|found| found.id != photo.id) {
                Some(found) => return self.show(runtime, found),
                None => next.next(photo, &shown.near, &[]),
            }
        } else {
            let seen = shown.since.elapsed().as_secs_f64() >= stay_s;
            if !seen || driving.from.as_ref() == Some(&photo.id) {
                return;
            }
            driving.from = Some(photo.id.clone());
            let details = &shown.details;
            let same_drive: Vec<&Photo> = details.previous.iter().chain(&details.next).collect();
            next.next(photo, &shown.near, &same_drive)
        };
        match onward {
            Onward::Photo(way) => self.show(runtime, way.photo),
            Onward::Look(place) => {
                let wish = Wish {
                    filter: self.filter,
                    within_m: Some(LOOK_WITHIN_M),
                    ..Wish::stand(place)
                };
                driving.seeking = Some(NearPick::start(runtime, wish, || {}));
            }
            Onward::End => {
                self.driving = None;
                self.ended = true;
            }
        }
    }
}

impl Globe {
    /// Drives along from the photo shown, toward where `seen` looks, or stops.
    pub fn drive_street(&mut self, on: bool, seen: Seen) -> bool {
        let Some(street) = &mut self.street else {
            return false;
        };
        street.ended = false;
        street.driving = None;
        let Some(shown) = street.shown.as_ref().filter(|_| on) else {
            return false;
        };
        let photo = shown.photo();
        let yaw_deg = if photo.panorama { seen.yaw_deg } else { 0.0 };
        let toward = shown.facing().unwrap_or_default() + yaw_deg;
        let mut driving = Driving::new(Drive::on(toward.rem_euclid(360.0)));
        driving.arrived(photo);
        street.driving = Some(driving);
        true
    }

    /// Opens street view at the beginning of the measured line and drives along it.
    pub fn drive_line(&mut self) -> bool {
        let line = self.ruler.paths().find(|points| points.len() >= 2);
        let Some(route) = line.and_then(|points| Route::new(points.to_vec())) else {
            return false;
        };
        let ((lat, lon), _) = route.at(0.0);
        let opened = self.open_street(lat, lon, "");
        if let Some(street) = self.street.as_mut().filter(|_| opened) {
            street.route = Some(route);
        }
        opened
    }

    /// How fast a drive goes: 1 slow, 2 usual, 3 fast.
    pub fn street_speed(&mut self, speed: u8) {
        self.street_view.speed = speed.clamp(*SPEEDS.start(), *SPEEDS.end());
    }
}
