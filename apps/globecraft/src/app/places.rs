//! The places' state (roadmap 10.2: one of the feature states split out of `App`).
use super::files;
use super::quit::QuitAsk;
use globecraft_core::placemark::Places;

/// The user's places: the list, the one selected, the name typed for a new one and
/// the KML file they were read from or are saved to.
pub(super) struct PlacesState {
    pub(super) items: Places,
    pub(super) selection: Option<u64>,
    /// Open the Places pane on the next frame.
    pub(super) reveal_requested: bool,
    pub(super) new_name: String,
    pub(super) kml_path: String,
    pub(super) kml_session: files::KmlSession,
    /// The file being opened whose contents are told once it is read.
    pub(super) tell_of: Option<std::path::PathBuf>,
    /// What reopening the session would bring back: the places as their files hold
    /// them (read, or saved). Differing from `items` means unsaved changes (E1).
    pub(super) saved: Places,
    /// The tree of each places save not yet finished, oldest first: it becomes `saved`
    /// when its write lands.
    pub(super) pending_saves: std::collections::VecDeque<Places>,
    /// A quit asking about, or saving, unsaved places.
    pub(super) quit: QuitAsk,
    /// The pictures of the pictures on the ground shown (E5).
    pub(super) pictures: super::ground_overlays::OverlayPictures,
    /// The icons of the placemarks shown.
    pub(super) icons: super::place_icons::PlaceIcons,
    /// The 3D models shown, and the pictures on the screen.
    pub(super) models: super::placed_models::PlacedModels,
    pub(super) screen: super::screen_pictures::ScreenPictures,
    /// The viewshed shown from a placemark (E8).
    pub(super) viewshed: Option<super::sight::ViewshedState>,
    /// The shown network links' clocks and the Network Link dialog (E6).
    pub(super) links: super::network_links::NetworkLinks,
    /// A drag moving, scaling or turning the selected picture on the ground (E5).
    pub(super) overlay_drag: Option<super::overlay_handles::OverlayDrag>,
    /// The path place whose points the ruler is editing (E4).
    pub(super) editing: Option<u64>,
    /// A tour being pre-rendered, and a pre-rendered one playing (`tour_video`).
    pub(super) prerender: Option<super::tour_video::Prerender>,
    pub(super) video: Option<super::tour_video::Video>,
    /// The last pre-render looked for (its identity) and whether it was complete.
    pub(super) prerender_known: Option<(u64, bool)>,
    /// The placemark being dragged on the globe, and where it stood when the drag began.
    pub(super) dragging: Option<(u64, (f64, f64))>,
    /// A tour being recorded, or played (E2).
    /// The tour being recorded (its node) and its recorder: the stops go straight
    /// into the tour, so its editor shows them as they come.
    pub(super) recording: Option<(u64, globecraft_core::tour::TourRecorder)>,
    /// Where the tour stopped on its way (its node, the stop it was flying to), for
    /// `tour.resume`.
    pub(super) resume: Option<(u64, usize)>,
    pub(super) playing: Option<super::tours::Playing>,
    /// How dark the view is while a tour goes from one world to another.
    pub(super) dark: f32,
    /// Deleted and moved places Undo can put back, newest last, each with how many
    /// steps the ruler's own history held then: the one history the user sees runs
    /// through both.
    pub(super) undo: Vec<(PlaceStep, usize)>,
    /// What Undo took back, which Redo does again, with the ruler's redo steps then.
    pub(super) redo: Vec<(PlaceRedo, usize)>,
}

/// A change to the places that Undo takes back.
pub(super) enum PlaceStep {
    Deleted(Box<Deleted>),
    /// Placemark `id` dragged on the globe from (`lat`, `lon`).
    Moved {
        id: u64,
        from: (f64, f64),
    },
}

/// A change Undo took back, for Redo.
pub(super) enum PlaceRedo {
    /// Delete place `id` again.
    Delete(u64),
    /// Move placemark `id` back to (`lat`, `lon`).
    Move { id: u64, to: (f64, f64) },
}

/// A deleted place or folder (with what was inside it) and where it was.
pub(super) struct Deleted {
    parent: Option<u64>,
    index: usize,
    node: globecraft_core::placemark::PlaceNode,
}

/// Undo keeps this many deletions.
const MAX_PLACE_STEPS: usize = 100;

impl PlacesState {
    /// Whether the places differ from what their files hold.
    pub(super) fn unsaved(&self) -> bool {
        self.items != self.saved
    }
    /// Removes place or folder `id` (with what is inside it) so that Undo can put it back;
    /// a Redo passes `redo` to keep the steps it can still redo.
    pub(super) fn delete(&mut self, id: u64, ruler_steps: usize, redo: bool) {
        let Some((parent, index, node)) = self.items.take(id) else {
            return;
        };
        self.record(
            PlaceStep::Deleted(Box::new(Deleted {
                parent,
                index,
                node,
            })),
            ruler_steps,
            redo,
        );
        if self.selection == Some(id) {
            self.selection = None;
        }
    }
    /// Records that placemark `id` was dragged from `from`, for Undo; a Redo passes
    /// `redo` to keep the steps it can still redo.
    pub(super) fn moved(&mut self, id: u64, from: (f64, f64), ruler_steps: usize, redo: bool) {
        self.record(PlaceStep::Moved { id, from }, ruler_steps, redo);
    }
    fn record(&mut self, step: PlaceStep, ruler_steps: usize, redo: bool) {
        if self.undo.len() == MAX_PLACE_STEPS {
            self.undo.remove(0);
        }
        self.undo.push((step, ruler_steps));
        if !redo {
            self.redo.clear();
        }
    }
    /// Takes back the last change: a deleted place goes back where it was, a moved
    /// placemark back where it stood. What Redo does again.
    pub(super) fn restore(&mut self) -> Option<PlaceRedo> {
        let (step, _) = self.undo.pop()?;
        match step {
            PlaceStep::Deleted(deleted) => {
                let id = deleted.node.id();
                let Deleted {
                    parent,
                    index,
                    node,
                } = *deleted;
                self.items.insert_at(parent, index, node);
                Some(PlaceRedo::Delete(id))
            }
            PlaceStep::Moved { id, from } => {
                let to = self.place_at(id, from)?;
                Some(PlaceRedo::Move { id, to })
            }
        }
    }
    /// Moves placemark `id` to `at`; where it stood, when it is a placemark.
    pub(super) fn place_at(&mut self, id: u64, at: (f64, f64)) -> Option<(f64, f64)> {
        match self.items.find_mut(id) {
            Some(globecraft_core::placemark::PlaceNode {
                item: globecraft_core::placemark::PlaceItem::Marker(pm),
                ..
            }) => {
                let was = (pm.lat, pm.lon);
                (pm.lat, pm.lon) = at;
                Some(was)
            }
            _ => None,
        }
    }
}

impl Default for PlacesState {
    fn default() -> Self {
        Self {
            items: Places::default(),
            selection: None,
            reveal_requested: false,
            new_name: String::new(),
            kml_path: "placemarks.kml".into(),
            kml_session: files::KmlSession::default(),
            tell_of: None,
            saved: Places::default(),
            pending_saves: Default::default(),
            quit: QuitAsk::Idle,
            pictures: Default::default(),
            icons: Default::default(),
            models: Default::default(),
            screen: Default::default(),
            overlay_drag: None,
            links: Default::default(),
            viewshed: None,
            editing: None,
            dragging: None,
            prerender: None,
            video: None,
            prerender_known: None,
            recording: None,
            resume: None,
            playing: None,
            dark: 0.0,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::placemark::Placemark;

    fn place(name: &str) -> Placemark {
        Placemark {
            name: name.into(),
            desc: String::new(),
            lat: 50.98,
            lon: 11.03,
            ..Default::default()
        }
    }

    #[test]
    fn places_are_unsaved_until_their_file_holds_them() {
        let mut places = PlacesState::default();
        assert!(!places.unsaved(), "nothing yet");
        places.items.push(place("Erfurt"));
        assert!(places.unsaved(), "a new place");
        // What a landed save records (`pending_saves` → `saved`).
        places.saved = places.items.clone();
        assert!(!places.unsaved());
        // Hiding it changes the file (KML keeps visibility), so it counts.
        let id = places.items.roots[0].id();
        places.items.find_mut(id).unwrap().visible = false;
        assert!(places.unsaved());
        places.saved = places.items.clone();
        places
            .items
            .find_mut(id)
            .unwrap()
            .name_mut()
            .push_str(" Dom");
        assert!(places.unsaved(), "a renamed place");
        places.delete(id, 0, false);
        assert!(places.unsaved(), "a deleted place");
    }

    #[test]
    fn a_placemark_moved_goes_back_and_again_with_undo_and_redo() {
        let mut places = PlacesState::default();
        places.items.push(place("Erfurt"));
        let id = places.items.roots[0].id();
        // Dragged on the globe to Weimar: the drag moves it, then records where it was.
        assert_eq!(places.place_at(id, (50.98, 11.33)), Some((50.98, 11.03)));
        places.moved(id, (50.98, 11.03), 0, false);
        let at = |places: &PlacesState| match &places.items.find(id).unwrap().item {
            globecraft_core::placemark::PlaceItem::Marker(pm) => (pm.lat, pm.lon),
            _ => unreachable!(),
        };
        let redo = places.restore().expect("undone");
        assert_eq!(at(&places), (50.98, 11.03));
        let PlaceRedo::Move { id: moved, to } = redo else {
            panic!("a move to redo");
        };
        assert_eq!((moved, to), (id, (50.98, 11.33)));
        // Redo: moved again, and Undo can take that back once more.
        let from = places.place_at(id, to).unwrap();
        places.moved(id, from, 0, true);
        assert_eq!(at(&places), (50.98, 11.33));
        assert!(places.restore().is_some());
        assert_eq!(at(&places), (50.98, 11.03));
        // Only a placemark moves: a folder has no place.
        let folder = globecraft_core::placemark::PlaceNode::folder(
            "Trips".into(),
            String::new(),
            false,
            Vec::new(),
        );
        let folder_id = folder.id();
        places.items.insert(None, folder);
        assert_eq!(places.place_at(folder_id, (0.0, 0.0)), None);
    }
}
