//! Tours (E2): views to glide between, with pauses, and the app's time riding along.
//! Recorded from the user's own moves, kept in Places as KML `gx:Tour`, played back
//! frame by frame (`TourPlayer::advance`), independent of UI timing and input.
use crate::{camera::Cam, earth_model::EarthModel, flight::Flight};

/// A recorded flight is never shorter or longer than this (seconds).
pub const MIN_FLY_SECS: f64 = 0.5;
pub const MAX_FLY_SECS: f64 = 30.0;
/// A pause at a stop is never longer than this (seconds).
pub const MAX_WAIT_SECS: f64 = 10.0;
/// How long the view must stay still before a recording keeps it as a stop.
pub const RECORD_REST_SECS: f64 = 0.75;
/// The first stop is flown to from wherever the camera is in this long.
const FIRST_FLY_SECS: f64 = 2.0;
/// A stop added by hand: the flight to it and the pause there (seconds).
pub const ADDED_FLY_SECS: f64 = 3.0;
pub const ADDED_WAIT_SECS: f64 = 1.0;

/// One stop: the view, the app's time there (`None`: the time is left as it is),
/// the flight to it and the pause once there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TourStop {
    pub cam: Cam,
    pub time: Option<f64>,
    pub fly_secs: f64,
    pub wait_secs: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tour {
    pub name: String,
    pub desc: String,
    pub stops: Vec<TourStop>,
}

impl Tour {
    /// How long playing it takes, seconds.
    pub fn duration_secs(&self) -> f64 {
        self.stops.iter().map(|s| s.fly_secs + s.wait_secs).sum()
    }

    /// Stop `number` (counted from 1, as the user sees them).
    pub fn stop(&self, number: usize) -> Result<&TourStop, String> {
        number
            .checked_sub(1)
            .and_then(|index| self.stops.get(index))
            .ok_or_else(|| self.no_stop(number))
    }

    fn stop_mut(&mut self, number: usize) -> Result<&mut TourStop, String> {
        let error = self.no_stop(number);
        number
            .checked_sub(1)
            .and_then(|index| self.stops.get_mut(index))
            .ok_or(error)
    }

    fn no_stop(&self, number: usize) -> String {
        format!(
            "'{}' has no stop {number} (it has {})",
            self.name,
            self.stops.len()
        )
    }

    /// Adds the view `cam` at `time` as a stop after stop `after` (0: first; `None`:
    /// last), with the default flight and pause. Its number.
    pub fn add_stop(&mut self, after: Option<usize>, cam: Cam, time: Option<f64>) -> usize {
        let index = after.unwrap_or(self.stops.len()).min(self.stops.len());
        self.stops.insert(
            index,
            TourStop {
                cam,
                time,
                fly_secs: ADDED_FLY_SECS,
                wait_secs: ADDED_WAIT_SECS,
            },
        );
        index + 1
    }

    /// Stop `number` shows `cam` at `time` from now on; its flight and pause stay.
    pub fn set_view(&mut self, number: usize, cam: Cam, time: Option<f64>) -> Result<(), String> {
        let stop = self.stop_mut(number)?;
        (stop.cam, stop.time) = (cam, time);
        Ok(())
    }

    /// The flight to stop `number` and the pause there (seconds; `None` keeps one),
    /// within `MIN_FLY_SECS`–`MAX_FLY_SECS` and 0–`MAX_WAIT_SECS`.
    pub fn set_timing(
        &mut self,
        number: usize,
        fly_secs: Option<f64>,
        wait_secs: Option<f64>,
    ) -> Result<&TourStop, String> {
        let stop = self.stop_mut(number)?;
        if let Some(fly) = fly_secs.filter(|s| s.is_finite()) {
            stop.fly_secs = fly.clamp(MIN_FLY_SECS, MAX_FLY_SECS);
        }
        if let Some(wait) = wait_secs.filter(|s| s.is_finite()) {
            stop.wait_secs = wait.clamp(0.0, MAX_WAIT_SECS);
        }
        Ok(stop)
    }

    pub fn remove_stop(&mut self, number: usize) -> Result<TourStop, String> {
        self.stop(number)?;
        Ok(self.stops.remove(number - 1))
    }

    /// Moves stop `number` to place `to` (both from 1; past the end: last).
    pub fn move_stop(&mut self, number: usize, to: usize) -> Result<usize, String> {
        let stop = self.remove_stop(number)?;
        let index = to.saturating_sub(1).min(self.stops.len());
        self.stops.insert(index, stop);
        Ok(index + 1)
    }
}

/// Plays a tour: from the camera where it starts, a flight to each stop in its time,
/// then its pause. The time moves from where it was to each stop's time along the
/// flight, so the sun and the dated layers follow.
pub struct TourPlayer {
    stops: Vec<TourStop>,
    model: EarthModel,
    index: usize,
    leg: Option<Leg>,
    /// Seconds still to wait at stop `index`, once there.
    waiting: Option<f64>,
}

struct Leg {
    flight: Flight,
    from_time: f64,
}

impl TourPlayer {
    pub fn new(tour: &Tour, model: EarthModel) -> Self {
        Self {
            stops: tour.stops.clone(),
            model,
            index: 0,
            leg: None,
            waiting: None,
        }
    }

    /// The view and time after `dt` more seconds, from `cam` and `time` now; `None`
    /// once the last pause is over.
    pub fn advance(&mut self, dt: f64, cam: Cam, time: f64) -> Option<(Cam, f64)> {
        let mut dt = dt;
        loop {
            let stop = *self.stops.get(self.index)?;
            if let Some(left) = self.waiting {
                if left > dt {
                    self.waiting = Some(left - dt);
                    return Some((stop.cam, stop.time.unwrap_or(time)));
                }
                dt -= left;
                self.waiting = None;
                self.index += 1;
                continue;
            }
            let leg = self.leg.get_or_insert_with(|| Leg {
                flight: Flight::new_for_model(
                    cam,
                    stop.cam.lat,
                    stop.cam.lon,
                    stop.cam.alt,
                    self.model,
                )
                .with_orientation(Some(stop.cam.heading), Some(stop.cam.tilt))
                .with_duration(stop.fly_secs),
                from_time: time,
            });
            let view = leg.flight.advance(dt);
            let time = stop.time.map_or(time, |to| {
                leg.from_time + (to - leg.from_time) * leg.flight.progress()
            });
            if leg.flight.is_finished() {
                // Arrived: this frame shows the stop; the pause starts with the next.
                self.leg = None;
                self.waiting = Some(stop.wait_secs);
            }
            return Some((view, time));
        }
    }

    /// The stop being flown to or waited at, from 0.
    pub fn stop_index(&self) -> usize {
        self.index
    }
}

/// Records a tour from the user's moves: the view where the recording starts, then
/// each view the camera rests at for `RECORD_REST_SECS` after moving (or where the
/// app's time was moved), with the time it took to get there and the pause before
/// the next move.
pub struct TourRecorder {
    stops: Vec<TourStop>,
    last: (Cam, Option<f64>),
    /// When the view last changed (seconds since the recording started).
    changed_at: f64,
    /// When it started moving after the last stop.
    moving_since: Option<f64>,
    /// When the last stop was kept.
    kept_at: f64,
    clock: f64,
}

impl TourRecorder {
    pub fn new(cam: Cam, time: Option<f64>) -> Self {
        Self {
            stops: vec![TourStop {
                cam,
                time,
                fly_secs: FIRST_FLY_SECS,
                wait_secs: 0.0,
            }],
            last: (cam, time),
            changed_at: 0.0,
            moving_since: None,
            kept_at: 0.0,
            clock: 0.0,
        }
    }

    /// One frame `dt` seconds after the last, with the view and the app's time now
    /// (`None` while it is the real time). Whether a stop was kept.
    pub fn step(&mut self, dt: f64, cam: Cam, time: Option<f64>) -> bool {
        self.clock += dt;
        if (cam, time) != self.last {
            self.last = (cam, time);
            self.changed_at = self.clock;
            self.moving_since.get_or_insert(self.clock - dt);
            return false;
        }
        let Some(started) = self.moving_since else {
            return false;
        };
        if self.clock - self.changed_at < RECORD_REST_SECS {
            return false;
        }
        if let Some(previous) = self.stops.last_mut() {
            previous.wait_secs = (started - self.kept_at).clamp(0.0, MAX_WAIT_SECS);
        }
        self.stops.push(TourStop {
            cam,
            time,
            fly_secs: (self.changed_at - started).clamp(MIN_FLY_SECS, MAX_FLY_SECS),
            wait_secs: 0.0,
        });
        self.kept_at = self.clock;
        self.moving_since = None;
        true
    }

    /// The stops kept so far.
    pub fn stops(&self) -> &[TourStop] {
        &self.stops
    }

    /// The tour, named `name`: the stops kept (a move still under way is left out).
    pub fn finish(self, name: String) -> Tour {
        Tour {
            name,
            desc: String::new(),
            stops: self.stops,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stops are added after any one, replaced, timed within the limits, moved and
    /// removed by their numbers from 1; a number past the stops is an error.
    #[test]
    fn stops_are_edited_by_their_numbers() {
        let mut tour = Tour {
            name: "T".into(),
            desc: String::new(),
            stops: Vec::new(),
        };
        assert_eq!(tour.add_stop(None, cam(1.0, 0.0, 100.0), None), 1);
        assert_eq!(tour.add_stop(None, cam(3.0, 0.0, 100.0), Some(5.0)), 2);
        assert_eq!(tour.add_stop(Some(1), cam(2.0, 0.0, 100.0), None), 2);
        assert_eq!(tour.add_stop(Some(0), cam(0.0, 0.0, 100.0), None), 1);
        let lats = |t: &Tour| t.stops.iter().map(|s| s.cam.lat).collect::<Vec<_>>();
        assert_eq!(lats(&tour), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(tour.stops[3].time, Some(5.0));
        assert_eq!(tour.stops[0].fly_secs, ADDED_FLY_SECS);
        tour.set_view(2, cam(1.5, 0.0, 50.0), Some(9.0)).unwrap();
        assert_eq!(
            (tour.stops[1].cam.lat, tour.stops[1].time),
            (1.5, Some(9.0))
        );
        let timed = *tour.set_timing(2, Some(100.0), Some(-1.0)).unwrap();
        assert_eq!((timed.fly_secs, timed.wait_secs), (MAX_FLY_SECS, 0.0));
        let timed = *tour.set_timing(2, None, Some(4.0)).unwrap();
        assert_eq!((timed.fly_secs, timed.wait_secs), (MAX_FLY_SECS, 4.0));
        assert_eq!(tour.move_stop(1, 9).unwrap(), 4);
        assert_eq!(lats(&tour), [1.5, 2.0, 3.0, 0.0]);
        assert_eq!(tour.move_stop(4, 1).unwrap(), 1);
        assert_eq!(tour.remove_stop(2).unwrap().cam.lat, 1.5);
        assert_eq!(lats(&tour), [0.0, 2.0, 3.0]);
        assert!(
            tour.remove_stop(0).is_err() && tour.set_view(4, cam(0.0, 0.0, 1.0), None).is_err()
        );
        assert!(tour.move_stop(5, 1).is_err());
        assert_eq!(tour.stops.len(), 3);
    }

    fn cam(lat: f64, lon: f64, alt: f64) -> Cam {
        Cam {
            lat,
            lon,
            heading: 0.0,
            alt,
            tilt: 0.0,
            look_up: 0.0,
        }
    }

    #[test]
    fn a_recording_keeps_each_view_rested_at_with_its_flight_and_pause() {
        let start = cam(50.0, 11.0, 500.0);
        let mut recorder = TourRecorder::new(start, None);
        let frame = 0.1;
        // Rest 1 s, move for 2 s, rest 1 s.
        for _ in 0..10 {
            assert!(!recorder.step(frame, start, None));
        }
        let mut kept = 0;
        for step in 1..=20 {
            let view = cam(50.0 + f64::from(step) * 0.1, 11.0, 500.0);
            kept += u32::from(recorder.step(frame, view, None));
        }
        let end = cam(52.0, 11.0, 500.0);
        for _ in 0..10 {
            kept += u32::from(recorder.step(frame, end, Some(1_000.0)));
        }
        assert_eq!(
            kept, 1,
            "the time moved with the last step: still the same stop"
        );
        let stops = recorder.stops();
        assert_eq!(stops.len(), 2);
        assert!(
            (stops[0].wait_secs - 1.0).abs() < 0.11,
            "{}",
            stops[0].wait_secs
        );
        assert!(
            (stops[1].fly_secs - 2.0).abs() < 0.21,
            "{}",
            stops[1].fly_secs
        );
        assert_eq!(stops[1].time, Some(1_000.0));
    }

    #[test]
    fn a_tour_plays_its_flights_and_pauses_with_the_time_riding_along() {
        let tour = Tour {
            name: "Trip".into(),
            desc: String::new(),
            stops: vec![
                TourStop {
                    cam: cam(50.0, 11.0, 500.0),
                    time: Some(0.0),
                    fly_secs: 1.0,
                    wait_secs: 1.0,
                },
                TourStop {
                    cam: cam(52.0, 13.0, 300.0),
                    time: Some(3_600.0),
                    fly_secs: 2.0,
                    wait_secs: 0.5,
                },
            ],
        };
        assert_eq!(tour.duration_secs(), 4.5);
        let mut player = TourPlayer::new(&tour, EarthModel::PerfectSphere);
        let (mut view, mut time) = (cam(0.0, 0.0, 10_000.0), 100.0);
        let mut seen = Vec::new();
        let mut elapsed = 0.0_f64;
        while let Some((next, at)) = player.advance(0.05, view, time) {
            (view, time) = (next, at);
            elapsed += 0.05;
            seen.push((elapsed, player.stop_index(), time));
        }
        assert!((elapsed - 4.5).abs() < 0.11, "{elapsed}");
        assert!((view.lat - 52.0).abs() < 1e-9 && (view.alt - 300.0).abs() < 1e-6);
        assert_eq!(time, 3_600.0);
        // Halfway through the second flight, the time is about halfway too.
        let (_, _, middle) = seen
            .iter()
            .find(|(at, index, _)| *index == 1 && *at >= 3.0)
            .unwrap();
        assert!((1_000.0..2_600.0).contains(middle), "{middle}");
        // During the first pause the view and time stay at the first stop.
        let pause: Vec<_> = seen
            .iter()
            .filter(|(at, ..)| (1.1..1.9).contains(at))
            .collect();
        assert!(pause.iter().all(|(_, index, at)| *index == 0 && *at == 0.0));
    }
}
