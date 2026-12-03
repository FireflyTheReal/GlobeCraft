//! Network links (E6): a folder whose places are loaded from a web address or a file,
//! again on its interval, while it shows; a view-based one (`onStop`) is asked for
//! the view's box again once the view has rested. What it loads is never saved (only
//! the link is) and does not count as a change to the places.
use super::App;
use eframe::egui;
use globecraft_core::commands::params::{AddLink, RefreshLink};
use globecraft_core::placemark::{NetworkLink, PlaceItem, PlaceNode, Places};
use globecraft_data::files::LinkedPlaces;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Links inside links are loaded this deep at most (a link loading itself stops here).
const MAX_LINK_DEPTH: usize = 4;
/// After a failed load, the next try waits this long, doubling with each failure in
/// a row up to [`MAX_RETRY_SECS`].
const FIRST_RETRY_SECS: u64 = 30;
const MAX_RETRY_SECS: u64 = 3600;

/// When a shown link loads next, and whether a load is on its way.
struct LinkClock {
    href: String,
    /// The address last asked for (the link's, with the view's box for a view-based
    /// link): its load is matched by it.
    asked_for: String,
    /// `None`: loaded once and not again.
    next: Option<Instant>,
    asked: bool,
    failures: u32,
}

/// The shown links' clocks, and the Network Link dialog's fields.
#[derive(Default)]
pub(super) struct NetworkLinks {
    by_id: HashMap<u64, LinkClock>,
    /// The view's box (as asked for) and since when it has not changed.
    view_rest: Option<(String, Instant)>,
    pub(super) draft: Option<LinkDraft>,
}

/// The Network Link dialog's fields.
#[derive(Default)]
pub(super) struct LinkDraft {
    name: String,
    href: String,
    refresh_secs: String,
}

/// The shown links (id, link), no deeper than [`MAX_LINK_DEPTH`].
fn shown_links(nodes: &[PlaceNode], depth: usize, out: &mut Vec<(u64, NetworkLink)>) {
    for node in nodes.iter().filter(|node| node.visible) {
        if let PlaceItem::Folder { children, link, .. } = &node.item {
            if let Some(link) = link
                && depth < MAX_LINK_DEPTH
            {
                out.push((node.id(), link.clone()));
            }
            shown_links(children, depth + 1, out);
        }
    }
}

/// What a link loaded, as its children: a lone document's contents, else the whole.
fn children_of(places: Places) -> Vec<PlaceNode> {
    match <[PlaceNode; 1]>::try_from(places.roots) {
        Ok(
            [
                PlaceNode {
                    item:
                        PlaceItem::Folder {
                            document: true,
                            children,
                            link: None,
                            ..
                        },
                    ..
                },
            ],
        ) => children,
        Ok([single]) => vec![single],
        Err(roots) => roots,
    }
}

fn set_children(places: &mut Places, id: u64, loaded: Vec<PlaceNode>) {
    if let Some(PlaceNode {
        item: PlaceItem::Folder { children, .. },
        ..
    }) = places.find_mut(id)
    {
        *children = loaded;
    }
}

impl App {
    /// Asks for the shown links that are due, and wakes the interface for the next.
    pub(super) fn refresh_network_links(&mut self, ctx: &egui::Context) {
        let mut shown = Vec::new();
        shown_links(&self.places.items.roots, 0, &mut shown);
        let now = Instant::now();
        // The view as a view-based link is asked for it, and how long it has rested.
        let view = self
            .frame
            .renderer
            .displayed_view()
            .zip(self.frame.renderer.displayed_rect())
            .and_then(|((cam, basis), rect)| Some((basis.view_box(rect)?, (cam.lat, cam.lon))));
        let key = view.map_or_else(String::new, |(view_box, _)| format!("{view_box:.5?}"));
        let rest = &mut self.places.links.view_rest;
        if rest.as_ref().is_none_or(|(shown, _)| *shown != key) {
            *rest = Some((key, now));
        }
        let rested_since = rest.as_ref().map_or(now, |(_, since)| *since);
        let clocks = &mut self.places.links.by_id;
        // A hidden or removed link, or one whose address changed, starts afresh.
        clocks.retain(|id, clock| {
            shown
                .iter()
                .any(|(shown, link)| shown == id && link.href == clock.href)
        });
        let mut wake: Option<Instant> = None;
        for (id, link) in shown {
            let clock = clocks.entry(id).or_insert_with(|| LinkClock {
                href: link.href.clone(),
                asked_for: String::new(),
                next: Some(now),
                asked: false,
                failures: 0,
            });
            let address = match (&link.view, view) {
                (Some(refresh), Some((view_box, look_at))) => {
                    refresh.href_for(&link.href, view_box, look_at)
                }
                _ => link.href.clone(),
            };
            // A view-based link whose view changed is due once the view has rested.
            let view_due = link
                .view
                .as_ref()
                // Not before a failure's retry, nor before the first load.
                .filter(|_| {
                    clock.failures == 0 && !clock.asked_for.is_empty() && clock.asked_for != address
                })
                .map(|refresh| rested_since + Duration::from_secs_f64(refresh.delay_secs));
            let due = [clock.next, view_due].into_iter().flatten().min();
            match due {
                Some(at) if !clock.asked && at <= now => {
                    // A full file queue asks again on a later frame.
                    if self
                        .files
                        .jobs
                        .load_link(address.clone(), self.lang)
                        .is_ok()
                    {
                        clock.asked = true;
                        clock.asked_for = address;
                    } else {
                        wake = Some(now);
                    }
                }
                Some(at) if !clock.asked => wake = Some(wake.map_or(at, |w| w.min(at))),
                _ => {}
            }
        }
        if let Some(at) = wake {
            ctx.request_repaint_after(
                at.saturating_duration_since(now)
                    .max(Duration::from_millis(50)),
            );
        }
    }

    /// A link's load arrived: its places become the children of every shown link
    /// asking for `href`.
    pub(super) fn network_link_loaded(&mut self, href: String, places: LinkedPlaces) {
        let now = Instant::now();
        let waiting: Vec<u64> = self
            .places
            .links
            .by_id
            .iter()
            .filter(|(_, clock)| clock.asked && clock.asked_for == href)
            .map(|(id, _)| *id)
            .collect();
        let loaded = match places {
            Ok(places) => Ok(children_of(places)),
            Err(error) => {
                globecraft_data::log_line!("Network link {href} could not be loaded: {error}");
                self.status = globecraft_core::language::Lang::En
                    .format("places-link-error", &[("error", error.to_string().into())]);
                Err(())
            }
        };
        for id in waiting {
            let refresh = match self.places.items.find(id).map(|node| &node.item) {
                Some(PlaceItem::Folder {
                    link: Some(link), ..
                }) => link.refresh_secs,
                _ => None,
            };
            let Some(clock) = self.places.links.by_id.get_mut(&id) else {
                continue;
            };
            clock.asked = false;
            match &loaded {
                Ok(children) => {
                    clock.failures = 0;
                    clock.next = refresh.map(|secs| now + Duration::from_secs_f64(secs));
                    // In the saved copy too: what a link loads is not a change.
                    set_children(&mut self.places.items, id, children.clone());
                    set_children(&mut self.places.saved, id, children.clone());
                }
                Err(()) => {
                    clock.failures += 1;
                    let backoff = FIRST_RETRY_SECS
                        .saturating_mul(1 << clock.failures.min(8).saturating_sub(1))
                        .min(MAX_RETRY_SECS);
                    let wait = refresh.map_or(backoff as f64, |secs| secs.max(backoff as f64));
                    clock.next = Some(now + Duration::from_secs_f64(wait));
                }
            }
        }
    }

    /// `places.addLink`: a network link into the selected folder, loaded at once;
    /// without an address, the Network Link dialog.
    pub(super) fn add_link(&mut self, p: AddLink) -> Result<Value, String> {
        let Some(href) = p
            .url
            .map(|url| url.trim().to_owned())
            .filter(|url| !url.is_empty())
        else {
            self.places.links.draft = Some(LinkDraft::default());
            return Ok(json!({"dialog": true}));
        };
        let refresh_secs = p
            .refresh_secs
            .filter(|secs| secs.is_finite() && *secs > 0.0)
            .map(|secs| secs.max(globecraft_data::kml::MIN_REFRESH_SECS));
        let name = p
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| self.lang.text("places-link-fallback-name").into());
        let node = PlaceNode::link(
            name.clone(),
            String::new(),
            NetworkLink {
                href,
                refresh_secs,
                view: None,
            },
        );
        let parent = self.places.selection.filter(|id| {
            self.places
                .items
                .find(*id)
                .is_some_and(|node| matches!(node.item, PlaceItem::Folder { link: None, .. }))
        });
        let id = node.id();
        self.places.items.insert(parent, node);
        self.places.selection = Some(id);
        self.reveal_places();
        Ok(json!({"added": name}))
    }

    /// `places.refreshLink`: the named or selected network link loaded again now.
    pub(super) fn refresh_link(&mut self, p: RefreshLink) -> Result<Value, String> {
        let node = match p.name.as_deref().filter(|name| !name.is_empty()) {
            Some(name) => self.places.items.find_by_name(name),
            None => self
                .places
                .selection
                .and_then(|id| self.places.items.find(id)),
        };
        let Some(id) = node
            .filter(|node| matches!(node.item, PlaceItem::Folder { link: Some(_), .. }))
            .map(PlaceNode::id)
        else {
            return Err("select a network link in Places first".into());
        };
        if let Some(clock) = self.places.links.by_id.get_mut(&id)
            && !clock.asked
        {
            clock.next = Some(Instant::now());
        }
        Ok(json!({"refreshing": id}))
    }

    /// The Network Link dialog, while open.
    pub(super) fn link_dialog(&mut self, ctx: &egui::Context) {
        let Some(draft) = &mut self.places.links.draft else {
            return;
        };
        let lang = self.lang;
        let mut add = false;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("network_link")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(lang.text("places-link-dialog-title"));
            egui::Grid::new("network_link_fields")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(lang.text("places-link-dialog-name"));
                    ui.text_edit_singleline(&mut draft.name);
                    ui.end_row();
                    ui.label(lang.text("places-link-dialog-url"));
                    ui.text_edit_singleline(&mut draft.href);
                    ui.end_row();
                    ui.label(lang.text("places-link-dialog-refresh"));
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.refresh_secs)
                            .hint_text(lang.text("places-link-dialog-refresh-hint")),
                    );
                    ui.end_row();
                });
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ready = !draft.href.trim().is_empty();
                add = ui
                    .add_enabled(
                        ready,
                        egui::Button::new(lang.text("places-link-dialog-add")),
                    )
                    .clicked();
                close = ui.button(lang.text("quit-places-cancel")).clicked();
            });
        });
        if modal.should_close() {
            close = true;
        }
        if add {
            let refresh = draft.refresh_secs.trim().parse::<f64>().ok();
            let params = json!({"url": draft.href, "name": draft.name, "refresh_secs": refresh});
            self.places.links.draft = None;
            self.run_reporting("places.addLink", params);
        } else if close {
            self.places.links.draft = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_document_gives_its_contents() {
        let marker = || PlaceNode::folder("A".into(), String::new(), false, vec![]);
        let document =
            PlaceNode::folder("Doc".into(), String::new(), true, vec![marker(), marker()]);
        assert_eq!(
            children_of(Places {
                roots: vec![document]
            })
            .len(),
            2
        );
        assert_eq!(
            children_of(Places {
                roots: vec![marker()]
            })
            .len(),
            1
        );
        assert_eq!(
            children_of(Places {
                roots: vec![marker(), marker()]
            })
            .len(),
            2
        );
    }

    #[test]
    fn hidden_and_deep_links_do_not_load() {
        let link = |name: &str| {
            PlaceNode::link(
                name.into(),
                String::new(),
                NetworkLink {
                    href: name.into(),
                    refresh_secs: None,
                    view: None,
                },
            )
        };
        let mut hidden = link("hidden");
        hidden.visible = false;
        let mut deep = link("deep");
        for depth in 0..MAX_LINK_DEPTH {
            deep = PlaceNode::folder(format!("{depth}"), String::new(), false, vec![deep]);
        }
        let mut shown = Vec::new();
        shown_links(&[link("shown"), hidden, deep], 0, &mut shown);
        let names: Vec<_> = shown.iter().map(|(_, link)| link.href.as_str()).collect();
        assert_eq!(names, ["shown"]);
    }
}
