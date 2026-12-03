//! Tours (E2): recording one from the user's moves, playing one back with the app's
//! time riding along (so the sun and the dated layers follow), kept in Places.
use super::App;
use globecraft_core::camera::Cam;
use globecraft_core::placemark::{PlaceItem, PlaceNode};
use globecraft_core::tour::{Tour, TourPlayer, TourRecorder};
use serde_json::{Value, json};
use std::time::Instant;

/// A time this close to the one shown is the same (seconds): a stop without a time
/// leaves the app's time, live or not, as it is.
pub(super) const SAME_TIME_SECS: f64 = 1e-3;

/// A tour being played: its node, the player, and the view it set last (a different
/// view means the user moved, which stops it).
pub(super) struct Playing {
    pub(super) id: u64,
    player: TourPlayer,
    /// When the tour last moved the view itself: input after that is the user's, which
    /// stops it. The camera is not compared: following the relief nudges it under each
    /// view, which stopped tours over mountains early (2026-12-02).
    moved: Instant,
}

impl Playing {
    /// The stop being flown to or waited at, from 0.
    pub(super) fn stop_index(&self) -> usize {
        self.player.stop_index()
    }
}

impl App {
    /// `tour.record`: starts recording onto the selected tour (a new one when no tour
    /// is selected), the view now its next stop; or stops. The stops go into the tour
    /// as they are kept, so its editor shows them at once.
    pub(super) fn record_tour(&mut self, on: Option<bool>) -> Result<Value, String> {
        let recording = self.places.recording.is_some();
        if on.unwrap_or(!recording) == recording {
            return Ok(json!({"recording": recording}));
        }
        if recording {
            let (id, _) = self.places.recording.take().expect("recording");
            let stops = self.tour_mut(id).map_or(0, |tour| tour.stops.len());
            return Ok(json!({"recording": false, "stops": stops}));
        }
        let id = match self.tour_named(None) {
            Ok((id, _)) => id,
            Err(_) => self.add_tour(None),
        };
        self.start_recording(id);
        Ok(json!({"recording": true}))
    }

    /// `tour.new`: a new, empty tour in Places (the selected folder), chosen in the
    /// Tour panel; Record Tour or Add Stop fill it. It no longer records at once
    /// (Julien, 2026-12-02): a recording in progress stops.
    pub(super) fn new_tour(&mut self, name: Option<String>) -> Result<Value, String> {
        self.places.recording = None;
        let id = self.add_tour(name);
        let name = self
            .tour_mut(id)
            .map(|tour| tour.name.clone())
            .unwrap_or_default();
        Ok(json!({"added": name, "recording": false}))
    }

    /// An empty tour in the selected folder (or at the top), selected; its node.
    fn add_tour(&mut self, name: Option<String>) -> u64 {
        let existing = {
            let mut count = 0;
            self.places.items.walk(|_, node| {
                count += usize::from(matches!(node.item, PlaceItem::Tour(_)));
            });
            count
        };
        let name = name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| {
                self.lang.format(
                    "tour-generated-name",
                    &[("number", (existing + 1).to_string().into())],
                )
            });
        let parent = self.places.selection.filter(|id| {
            self.places
                .items
                .find(*id)
                .is_some_and(|node| matches!(node.item, PlaceItem::Folder { link: None, .. }))
        });
        let node = PlaceNode::tour(Tour {
            name,
            desc: String::new(),
            stops: Vec::new(),
        });
        let id = node.id();
        self.places.selection = Some(id);
        self.places.items.insert(parent, node);
        // Its stops are edited in the Tour panel, which stays in front (it showed
        // Places, 2026-12-02).
        self.settings
            .workspace
            .open_right(globecraft_data::settings::workspace::PaneTab::Tour);
        id
    }

    /// Records onto tour `id` from the view now, which becomes its next stop unless
    /// its last stop already shows it.
    fn start_recording(&mut self, id: u64) {
        self.stop_tour();
        let (cam, time) = self.view_now();
        if let Some(tour) = self.tour_mut(id) {
            match tour.stops.last() {
                None => tour.stops.push(TourRecorder::first_stop(cam, time)),
                Some(last) if last.cam == cam && last.time == time => {}
                Some(_) => {
                    tour.add_stop(None, cam, time);
                }
            }
        }
        self.places.selection = Some(id);
        self.places.recording = Some((id, TourRecorder::new(cam, time)));
    }

    fn tour_mut(&mut self, id: u64) -> Option<&mut Tour> {
        match self.places.items.find_mut(id) {
            Some(PlaceNode {
                item: PlaceItem::Tour(tour),
                ..
            }) => Some(tour),
            _ => None,
        }
    }

    /// The tour named `name`, or the selected one.
    pub(super) fn tour_named(&self, name: Option<&str>) -> Result<(u64, &Tour), String> {
        let node = match name.filter(|name| !name.is_empty()) {
            Some(name) => self.places.items.find_by_name(name),
            None => self
                .places
                .selection
                .and_then(|id| self.places.items.find(id)),
        };
        match node {
            Some(
                node @ PlaceNode {
                    item: PlaceItem::Tour(tour),
                    ..
                },
            ) => Ok((node.id(), tour)),
            _ => Err(match name {
                Some(name) if !name.is_empty() => format!("no tour named '{name}'"),
                _ => "select a tour in Places first".into(),
            }),
        }
    }

    /// Changes the named or selected tour with `edit`; it stays selected.
    pub(super) fn edit_tour(
        &mut self,
        name: Option<&str>,
        edit: impl FnOnce(&mut Tour) -> Result<Value, String>,
    ) -> Result<Value, String> {
        let (id, _) = self.tour_named(name)?;
        let Some(PlaceNode {
            item: PlaceItem::Tour(tour),
            ..
        }) = self.places.items.find_mut(id)
        else {
            unreachable!("tour_named found a tour");
        };
        let done = edit(tour)?;
        self.places.selection = Some(id);
        Ok(done)
    }

    /// The view now and the time shown, unless it is live: what a stop keeps.
    fn view_now(&self) -> (Cam, Option<f64>) {
        (self.cam, (!self.time.is_live()).then(|| self.scene_unix()))
    }

    /// `tour.addStop`: the view now, after stop `after` (none: last).
    pub(super) fn add_stop(
        &mut self,
        name: Option<&str>,
        after: Option<u64>,
    ) -> Result<Value, String> {
        let (cam, time) = self.view_now();
        self.edit_tour(name, |tour| {
            let number = tour.add_stop(after.map(stop_number), cam, time);
            Ok(json!({"added": number, "stops": tour.stops.len()}))
        })
    }

    /// `tour.updateStop`: stop `stop` shows the view now.
    pub(super) fn update_stop(&mut self, name: Option<&str>, stop: u64) -> Result<Value, String> {
        let (cam, time) = self.view_now();
        self.edit_tour(name, |tour| {
            tour.set_view(stop_number(stop), cam, time)
                .map(|()| json!({"updated": stop}))
        })
    }

    /// `tour.goToStop`: flies to stop `stop` and sets its time.
    pub(super) fn go_to_stop(&mut self, name: Option<&str>, stop: u64) -> Result<Value, String> {
        let (id, tour) = self.tour_named(name)?;
        let to = *tour.stop(stop_number(stop))?;
        self.stop_tour();
        self.places.selection = Some(id);
        self.fly_to_with_orientation(
            to.cam.lat,
            to.cam.lon,
            to.cam.alt,
            Some(to.cam.heading),
            Some(to.cam.tilt),
        );
        if let Some(time) = to.time {
            self.time.set(time, globecraft_core::math::now_unix());
        }
        Ok(json!({"flying_to": stop}))
    }

    /// The selected place, when it is a tour.
    pub(super) fn selected_tour(&self) -> Option<&Tour> {
        self.tour_named(None).ok().map(|(_, tour)| tour)
    }

    /// `tour.play`: plays the named or selected tour from the view now, from its
    /// first stop or stop `from` (counted from 1).
    pub(super) fn play_tour(
        &mut self,
        name: Option<&str>,
        from: Option<u64>,
    ) -> Result<Value, String> {
        let (id, tour) = self.tour_named(name)?;
        if tour.stops.is_empty() {
            return Err(format!("'{}' has no stops", tour.name));
        }
        let first = match from {
            Some(number) => {
                tour.stop(stop_number(number))?;
                stop_number(number) - 1
            }
            None => 0,
        };
        let (name, seconds) = (tour.name.clone(), tour.duration_secs());
        let player = TourPlayer::from_stop(tour, self.active_earth_model(), first);
        self.places.recording = None;
        self.places.resume = None;
        self.motion.fly = None;
        self.places.selection = Some(id);
        self.places.playing = Some(Playing {
            id,
            player,
            moved: Instant::now(),
        });
        Ok(json!({"playing": name, "from": first + 1, "seconds": seconds}))
    }

    /// `tour.resume`: plays the named or selected tour on from the stop it was flying
    /// to when it stopped.
    pub(super) fn resume_tour(&mut self, name: Option<&str>) -> Result<Value, String> {
        let (id, _) = self.tour_named(name)?;
        let Some((_, stop)) = self.places.resume.filter(|(tour, _)| *tour == id) else {
            return Err("this tour was not stopped on its way; play it from the start".into());
        };
        self.play_tour(name, Some(stop as u64 + 1))
    }

    /// The stop the named or selected tour resumes from (counted from 0).
    pub(super) fn resume_stop(&self) -> Option<usize> {
        let (id, _) = self.tour_named(None).ok()?;
        self.places
            .resume
            .filter(|(tour, _)| *tour == id)
            .map(|(_, stop)| stop)
    }

    /// `tour.stop`; also when the user moves the view during a tour. Where it was on
    /// its way is kept for `tour.resume`.
    pub(super) fn stop_tour(&mut self) -> bool {
        let Some(playing) = self.places.playing.take() else {
            return false;
        };
        let stops = self.tour_mut(playing.id).map_or(0, |tour| tour.stops.len());
        let next = playing.player.stop_index();
        self.places.resume = (next < stops).then_some((playing.id, next));
        true
    }

    /// Each frame: a tour playing moves the view and the time on; a recording looks
    /// whether the view rested at a new stop and adds it to its tour.
    pub(super) fn step_tour(&mut self, dt: f64) {
        let scene = self.scene_unix();
        if let Some((id, recorder)) = &mut self.places.recording {
            let id = *id;
            let time = (!self.time.is_live()).then_some(scene);
            let kept = recorder.step(dt, self.cam, time);
            self.ctx.request_repaint();
            match self.tour_mut(id) {
                // The tour went (deleted): the recording ends with it.
                None => self.places.recording = None,
                Some(tour) => {
                    if let Some(kept) = kept {
                        if let Some(last) = tour.stops.last_mut() {
                            last.wait_secs = kept.wait_before_secs;
                        }
                        tour.stops.push(kept.stop);
                    }
                }
            }
        }
        let Some(playing) = &mut self.places.playing else {
            return;
        };
        if self.frame.last_input > playing.moved {
            self.stop_tour();
            return;
        }
        match playing.player.advance(dt, self.cam, scene) {
            Some((cam, time)) => {
                self.cam = cam;
                if (time - scene).abs() > SAME_TIME_SECS {
                    self.time.set(time, globecraft_core::math::now_unix());
                }
                self.touch();
                if let Some(playing) = &mut self.places.playing {
                    playing.moved = Instant::now();
                }
                self.ctx.request_repaint();
            }
            None => {
                self.places.playing = None;
                self.places.resume = None;
            }
        }
    }

    /// The stops of the tour being recorded.
    pub(super) fn recorded_stops(&self) -> Option<usize> {
        let (id, _) = self.places.recording.as_ref()?;
        match self.places.items.find(*id) {
            Some(PlaceNode {
                item: PlaceItem::Tour(tour),
                ..
            }) => Some(tour.stops.len()),
            _ => None,
        }
    }
}

/// A stop's number from a command (from 1; past `usize`: none such).
pub(super) fn stop_number(stop: u64) -> usize {
    usize::try_from(stop).unwrap_or(usize::MAX)
}
