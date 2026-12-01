//! Tours (E2): recording one from the user's moves, playing one back with the app's
//! time riding along (so the sun and the dated layers follow), kept in Places.
use super::App;
use globecraft_core::camera::Cam;
use globecraft_core::placemark::{PlaceItem, PlaceNode};
use globecraft_core::tour::{Tour, TourPlayer, TourRecorder};
use serde_json::{Value, json};

/// A time this close to the one shown is the same (seconds): a stop without a time
/// leaves the app's time, live or not, as it is.
const SAME_TIME_SECS: f64 = 1e-3;

/// A tour being played: its node, the player, and the view it set last (a different
/// view means the user moved, which stops it).
pub(super) struct Playing {
    pub(super) id: u64,
    player: TourPlayer,
    shown: Cam,
}

impl App {
    /// `tour.record`: starts recording from the view now, or stops and keeps the tour
    /// in Places (the selected folder), selected.
    pub(super) fn record_tour(&mut self, on: Option<bool>) -> Result<Value, String> {
        let recording = self.places.recorder.is_some();
        if on.unwrap_or(!recording) == recording {
            return Ok(json!({"recording": recording}));
        }
        if !recording {
            self.stop_tour();
            let time = (!self.time.is_live()).then(|| self.scene_unix());
            self.places.recorder = Some(TourRecorder::new(self.cam, time));
            return Ok(json!({"recording": true}));
        }
        let recorder = self.places.recorder.take().expect("recording");
        let existing = {
            let mut count = 0;
            self.places.items.walk(|_, node| {
                count += usize::from(matches!(node.item, PlaceItem::Tour(_)));
            });
            count
        };
        let name = self.lang.format(
            "tour-generated-name",
            &[("number", (existing + 1).to_string().into())],
        );
        let tour = recorder.finish(name.clone());
        let stops = tour.stops.len();
        let parent = self.places.selection.filter(|id| {
            self.places
                .items
                .find(*id)
                .is_some_and(|node| matches!(node.item, PlaceItem::Folder { .. }))
        });
        let node = PlaceNode::tour(tour);
        self.places.selection = Some(node.id());
        self.places.items.insert(parent, node);
        self.reveal_places();
        Ok(json!({"recording": false, "added": name, "stops": stops}))
    }

    /// The tour named `name`, or the selected one.
    fn tour_named(&self, name: Option<&str>) -> Result<(u64, &Tour), String> {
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

    /// The selected place, when it is a tour.
    pub(super) fn selected_tour(&self) -> Option<&Tour> {
        self.tour_named(None).ok().map(|(_, tour)| tour)
    }

    /// `tour.play`: plays the named or selected tour from the view now.
    pub(super) fn play_tour(&mut self, name: Option<&str>) -> Result<Value, String> {
        let (id, tour) = self.tour_named(name)?;
        if tour.stops.is_empty() {
            return Err(format!("'{}' has no stops", tour.name));
        }
        let (name, seconds) = (tour.name.clone(), tour.duration_secs());
        let player = TourPlayer::new(tour, self.active_earth_model());
        self.places.recorder = None;
        self.motion.fly = None;
        self.places.playing = Some(Playing {
            id,
            player,
            shown: self.cam,
        });
        Ok(json!({"playing": name, "seconds": seconds}))
    }

    /// `tour.stop`; also when the user moves the view during a tour.
    pub(super) fn stop_tour(&mut self) -> bool {
        self.places.playing.take().is_some()
    }

    /// Each frame: a tour playing moves the view and the time on; a recording looks
    /// whether the view rested at a new stop.
    pub(super) fn step_tour(&mut self, dt: f64) {
        let scene = self.scene_unix();
        if let Some(recorder) = &mut self.places.recorder {
            let time = (!self.time.is_live()).then_some(scene);
            recorder.step(dt, self.cam, time);
            self.ctx.request_repaint();
        }
        let Some(playing) = &mut self.places.playing else {
            return;
        };
        if self.cam != playing.shown {
            self.places.playing = None;
            return;
        }
        match playing.player.advance(dt, self.cam, scene) {
            Some((cam, time)) => {
                playing.shown = cam;
                self.cam = cam;
                if (time - scene).abs() > SAME_TIME_SECS {
                    self.time.set(time, globecraft_core::math::now_unix());
                }
                self.touch();
                self.ctx.request_repaint();
            }
            None => self.places.playing = None,
        }
    }

    /// Stops kept by the recording under way.
    pub(super) fn recorded_stops(&self) -> Option<usize> {
        self.places.recorder.as_ref().map(|r| r.stops().len())
    }
}
