//! Desktop adapter for the KML hierarchy; mutations remain in core.
use crate::app::App;
use eframe::egui::{self, collapsing_header::CollapsingState};
use globecraft_core::body::Body;
use globecraft_core::{
    language::Lang,
    placemark::{HeightFrom, MarkerStyle, PlaceItem, PlaceModel, PlaceNode, Placemark, Places},
};

const DESCRIPTION_ROWS: usize = 3;
const TREE_INDENT_POINTS: f32 = 8.0;
const TREE_ICON_SIZE_POINTS: f32 = 12.0;
const TREE_ITEM_GAP_POINTS: f32 = 2.0;

fn tree_scroll_area(height_points: f32) -> egui::ScrollArea {
    egui::ScrollArea::vertical()
        .id_salt("places-tree")
        .max_height(height_points)
        .min_scrolled_height(height_points)
        .auto_shrink([false, false])
}

fn compact_tree_style(ui: &mut egui::Ui) {
    // Rows stay at least Apple's 20 pt minimum target (HIG: Accessibility, Mobility).
    let row_height = (ui.text_style_height(&egui::TextStyle::Body) + 2.0).max(20.0);
    let spacing = ui.spacing_mut();
    spacing.indent = TREE_INDENT_POINTS;
    spacing.item_spacing = egui::vec2(TREE_ITEM_GAP_POINTS, 0.0);
    spacing.button_padding = egui::vec2(2.0, 0.0);
    spacing.interact_size.y = row_height;
    spacing.icon_width = TREE_ICON_SIZE_POINTS;
    spacing.icon_width_inner = TREE_ICON_SIZE_POINTS - 4.0;
    spacing.icon_spacing = TREE_ITEM_GAP_POINTS;
}

/// What a tree row's icon shows.
#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Folder,
    Marker,
    Path,
    Polygon,
    Tour,
    Overlay,
    Link,
    Model,
    Photo,
}

impl Icon {
    fn of(item: &PlaceItem) -> Self {
        match item {
            PlaceItem::Folder { link: Some(_), .. } => Self::Link,
            PlaceItem::Folder { .. } => Self::Folder,
            PlaceItem::Marker(pm) if pm.photo.is_some() => Self::Photo,
            PlaceItem::Marker(_) => Self::Marker,
            PlaceItem::Path(path) if path.is_polygon() => Self::Polygon,
            PlaceItem::Path(_) => Self::Path,
            PlaceItem::Tour(_) => Self::Tour,
            PlaceItem::Overlay(_) | PlaceItem::Screen(_) => Self::Overlay,
            PlaceItem::Model(_) => Self::Model,
        }
    }
}

fn paint_icon(ui: &egui::Ui, rect: egui::Rect, icon: Icon, stroke: egui::Stroke) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let rect = rect.shrink(1.0);
    let at = |x, y| rect.min + rect.size() * egui::vec2(x, y);
    if icon == Icon::Tour {
        // A play triangle.
        ui.painter().add(egui::Shape::closed_line(
            vec![at(0.15, 0.05), at(0.95, 0.5), at(0.15, 0.95)],
            stroke,
        ));
    } else if icon == Icon::Path {
        ui.painter().add(egui::Shape::line(
            vec![at(0.0, 0.9), at(0.35, 0.35), at(0.65, 0.65), at(1.0, 0.1)],
            stroke,
        ));
    } else if icon == Icon::Polygon {
        ui.painter().add(egui::Shape::closed_line(
            vec![
                at(0.1, 0.9),
                at(0.0, 0.3),
                at(0.5, 0.0),
                at(1.0, 0.35),
                at(0.85, 0.95),
            ],
            stroke,
        ));
    } else if icon == Icon::Overlay {
        // A picture: its frame with a hill inside.
        ui.painter().rect_stroke(
            egui::Rect::from_min_max(at(0.0, 0.1), at(1.0, 0.9)),
            0.0,
            stroke,
            egui::StrokeKind::Middle,
        );
        ui.painter().add(egui::Shape::line(
            vec![
                at(0.1, 0.8),
                at(0.4, 0.45),
                at(0.6, 0.65),
                at(0.75, 0.5),
                at(0.9, 0.8),
            ],
            stroke,
        ));
    } else if icon == Icon::Model {
        // A box seen from a corner.
        let top = [at(0.5, 0.0), at(1.0, 0.25), at(0.5, 0.5), at(0.0, 0.25)];
        ui.painter()
            .add(egui::Shape::closed_line(top.to_vec(), stroke));
        for side in [
            vec![
                at(0.0, 0.25),
                at(0.0, 0.75),
                at(0.5, 1.0),
                at(1.0, 0.75),
                at(1.0, 0.25),
            ],
            vec![at(0.5, 0.5), at(0.5, 1.0)],
        ] {
            ui.painter().add(egui::Shape::line(side, stroke));
        }
    } else if icon == Icon::Photo {
        // A camera: its body with the lens.
        let body = egui::Rect::from_min_max(at(0.0, 0.2), at(1.0, 0.9));
        ui.painter()
            .rect_stroke(body, 1.0, stroke, egui::StrokeKind::Middle);
        ui.painter()
            .circle_stroke(body.center(), rect.width() * 0.2, stroke);
        ui.painter()
            .line_segment([at(0.3, 0.05), at(0.7, 0.05)], stroke);
    } else if icon == Icon::Link {
        // A network link: a globe with its meridian and equator.
        let (centre, radius) = (rect.center(), rect.width() * 0.45);
        ui.painter().circle_stroke(centre, radius, stroke);
        ui.painter()
            .line_segment([at(0.05, 0.5), at(0.95, 0.5)], stroke);
        ui.painter().add(egui::Shape::ellipse_stroke(
            centre,
            egui::vec2(radius * 0.45, radius),
            stroke,
        ));
    } else if icon == Icon::Folder {
        ui.painter().add(egui::Shape::closed_line(
            vec![
                at(0.0, 0.2),
                at(0.0, 0.0),
                at(0.4, 0.0),
                at(0.55, 0.2),
                at(1.0, 0.2),
                at(1.0, 1.0),
                at(0.0, 1.0),
            ],
            stroke,
        ));
    } else {
        let center = egui::pos2(rect.center().x, rect.top() + rect.height() * 0.3);
        let radius = rect.width() * 0.3;
        ui.painter().circle_stroke(center, radius, stroke);
        ui.painter().line_segment(
            [
                center + egui::vec2(0.0, radius),
                egui::pos2(center.x, rect.bottom()),
            ],
            stroke,
        );
    }
}
enum Action {
    Delete(u64),
    Move(u64, Option<u64>),
}

fn description_editor(
    ui: &mut egui::Ui,
    id: u64,
    description: &mut String,
    lang: Lang,
) -> egui::scroll_area::ScrollAreaOutput<egui::Response> {
    let height = ui.text_style_height(&egui::TextStyle::Body) * DESCRIPTION_ROWS as f32
        + 2.0 * ui.spacing().button_padding.y;
    egui::ScrollArea::vertical()
        .id_salt(("place-description", id))
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let field = ui.add(
                egui::TextEdit::multiline(description)
                    .hint_text(lang.text("places-description-placeholder"))
                    .desired_rows(DESCRIPTION_ROWS)
                    .desired_width(f32::INFINITY),
            );
            super::widgets::name_widget(&field, lang.text("places-description-placeholder"));
            field
        })
}

/// A place's name in the tree, with its world when it is not the Earth.
fn title(node: &PlaceNode, lang: Lang) -> std::borrow::Cow<'_, str> {
    if node.world == Body::Earth {
        return node.name().into();
    }
    let world = globecraft_core::world_facts::name(lang, node.world);
    format!("{} · {world}", node.name()).into()
}

fn row(
    ui: &mut egui::Ui,
    node: &mut PlaceNode,
    selected: &mut Option<u64>,
    action: &mut Option<Action>,
    goto: &mut Option<u64>,
    lang: Lang,
) -> egui::Response {
    let id = node.id();
    let folder = matches!(node.item, PlaceItem::Folder { link: None, .. });
    let icon = Icon::of(&node.item);
    ui.checkbox(&mut node.visible, "")
        .on_hover_text(lang.text("places-visible-help"));
    let icon_id = egui::Id::new("place-icon").with(id);
    let button = egui::Button::selectable(
        *selected == Some(id),
        (
            egui::Atom::custom(icon_id, egui::Vec2::splat(TREE_ICON_SIZE_POINTS)),
            title(node, lang),
            egui::Atom::grow(),
        ),
    )
    .truncate()
    .min_size(egui::vec2(
        ui.available_width(),
        ui.spacing().interact_size.y,
    ))
    .sense(egui::Sense::click_and_drag())
    .atom_ui(ui);
    if let Some(rect) = button.rect(icon_id) {
        paint_icon(
            ui,
            rect,
            icon,
            ui.style()
                .interact_selectable(&button.response, *selected == Some(id))
                .fg_stroke,
        );
    }
    let response = button.response.on_hover_text(node.name());
    if response.clicked() || response.secondary_clicked() {
        *selected = Some(id);
    }
    if response.double_clicked() && has_view(&node.item) {
        *goto = Some(id);
    }
    response.dnd_set_drag_payload(id);
    if folder && let Some(source) = response.dnd_release_payload::<u64>() {
        *action = Some(Action::Move(*source, Some(id)));
    }
    response.context_menu(|ui| {
        if has_view(&node.item) && ui.button(lang.text("placemarks-fly-to-action")).clicked() {
            *goto = Some(id);
            ui.close();
        }
        if ui.button(lang.text("places-delete-action")).clicked() {
            *action = Some(Action::Delete(id));
            ui.close();
        }
    });
    response
}

/// Whether a place can be flown to (`App::fly_to_place`).
fn has_view(item: &PlaceItem) -> bool {
    match item {
        PlaceItem::Marker(_) => true,
        PlaceItem::Path(path) => !path.points.is_empty(),
        PlaceItem::Tour(tour) => !tour.stops.is_empty(),
        PlaceItem::Overlay(_) | PlaceItem::Model(_) => true,
        PlaceItem::Screen(_) => false,
        PlaceItem::Folder { .. } => false,
    }
}

fn nodes(
    ui: &mut egui::Ui,
    entries: &mut [PlaceNode],
    selected: &mut Option<u64>,
    action: &mut Option<Action>,
    goto: &mut Option<u64>,
    lang: Lang,
) {
    for node in entries {
        if matches!(node.item, PlaceItem::Folder { .. }) {
            CollapsingState::load_with_default_open(
                ui.ctx(),
                egui::Id::new("place-node").with(node.id()),
                true,
            )
            .show_header(ui, |ui| row(ui, node, selected, action, goto, lang))
            .body(|ui| {
                if let PlaceItem::Folder { children, .. } = &mut node.item {
                    nodes(ui, children, selected, action, goto, lang);
                }
            });
        } else {
            ui.horizontal(|ui| {
                let gap = ui.spacing().item_spacing.x;
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(ui.spacing().indent);
                ui.spacing_mut().item_spacing.x = gap;
                row(ui, node, selected, action, goto, lang);
            });
        }
    }
}

impl App {
    pub(in crate::app) fn add_center_placemark(&mut self) {
        add_center_placemark(
            &mut self.places.items,
            &mut self.places.selection,
            &mut self.places.new_name,
            (self.cam.lat, self.cam.lon),
            self.explorer.active,
            self.lang,
        );
    }

    pub(in crate::app) fn add_places_folder(&mut self) {
        let lang = self.lang;
        let parent = self.places.selection.filter(|id| {
            self.places
                .items
                .find_mut(*id)
                .is_some_and(|node| matches!(node.item, PlaceItem::Folder { link: None, .. }))
        });
        let name = if self.places.new_name.trim().is_empty() {
            lang.text("places-folder-name").into()
        } else {
            self.places.new_name.trim().to_owned()
        };
        let node = PlaceNode::folder(name, String::new(), false, Vec::new());
        self.places.selection = Some(node.id());
        self.places.items.insert(parent, node);
        self.places.new_name.clear();
        self.places.reveal_requested = true;
    }

    pub(in crate::app) fn places_tree(
        &mut self,
        ui: &mut egui::Ui,
        tree_height_points: f32,
    ) -> Option<u64> {
        let lang = self.lang;
        let mut goto = None;
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            let name = ui.add(
                egui::TextEdit::singleline(&mut self.places.new_name)
                    .hint_text(lang.text("placemarks-name-placeholder"))
                    .min_size(egui::vec2(0.0, 20.0))
                    .desired_width(110.0),
            );
            super::widgets::name_widget(&name, lang.text("placemarks-name-placeholder"));
            if super::icons::button(ui, "point_tool", lang.text("placemarks-add-center-action"))
                .clicked()
            {
                self.add_center_placemark();
            }
            if ui.button(lang.text("places-add-folder-action")).clicked() {
                self.add_places_folder();
            }
        });
        if let Some(count) = self.recorded_stops() {
            ui.label(lang.format("tour-recording-label", &[("count", count.into())]));
        }
        egui::Frame::group(ui.style()).show(ui, |ui| {
            compact_tree_style(ui);
            ui.set_width(ui.available_width());
            let root = ui.add_sized(
                [ui.available_width(), ui.spacing().interact_size.y],
                egui::Button::selectable(
                    self.places.selection.is_none(),
                    (lang.text("places-root-name"), egui::Atom::grow()),
                )
                .truncate(),
            );
            if root.clicked() {
                self.places.selection = None;
            }
            if let Some(source) = root.dnd_release_payload::<u64>() {
                action = Some(Action::Move(*source, None));
            }
            tree_scroll_area(tree_height_points).show(ui, |ui| {
                nodes(
                    ui,
                    &mut self.places.items.roots,
                    &mut self.places.selection,
                    &mut action,
                    &mut goto,
                    lang,
                );
                if self.places.items.is_empty() {
                    ui.weak(lang.text("places-empty-help"));
                }
            });
        });
        let earth_model = self.settings.earth_model;
        let units = self.distance_units();
        let mut path_selected = false;
        let mut tour_selected = false;
        let mut overlay_opacity: Option<f32> = None;
        let mut stretch = false;
        let mut link_selected = false;
        let mut style: Option<serde_json::Value> = None;
        let mut pick_icon = false;
        let mut turned: Option<serde_json::Value> = None;
        let mut photo_selected = false;
        if let Some(id) = self.places.selection
            && let Some(node) = self.places.items.find_mut(id)
        {
            ui.add_space(4.0);
            selected_name_editor(ui, node.name_mut(), self.places.reveal_requested);
            description_editor(ui, id, node.description_mut(), lang);
            if let PlaceItem::Path(path) = &node.item {
                path_selected = true;
                style = path_details(ui, path, (node.world, earth_model), units, lang);
            }
            if let PlaceItem::Model(model) = &node.item {
                turned = model_details(ui, model, lang);
            }
            if let PlaceItem::Marker(pm) = &node.item {
                photo_selected = pm.photo.is_some();
                (style, pick_icon) = marker_details(ui, &pm.style, lang);
            }
            if let PlaceItem::Folder {
                link: Some(link), ..
            } = &node.item
            {
                link_selected = true;
                ui.add(
                    egui::Label::new(lang.format(
                        "places-link-address",
                        &[("href", link.href.as_str().into())],
                    ))
                    .truncate(),
                )
                .on_hover_text(&link.href);
            }
            if let PlaceItem::Overlay(overlay) = &node.item {
                let mut opacity = overlay.opacity;
                ui.horizontal(|ui| {
                    ui.label(lang.text("places-overlay-opacity-label"));
                    if ui
                        .add(egui::Slider::new(&mut opacity, 0.0..=1.0).show_value(false))
                        .on_hover_text(lang.text("places-overlay-handles-hint"))
                        .changed()
                    {
                        overlay_opacity = Some(opacity);
                    }
                    // Stretching one corner alone, after moving, scaling and turning.
                    stretch = ui
                        .button(lang.text("places-overlay-stretch"))
                        .on_hover_text(lang.text("places-overlay-stretch-help"))
                        .clicked();
                });
            }
            if let PlaceItem::Tour(tour) = &node.item {
                tour_selected = true;
                ui.label(lang.format(
                    "tour-stops-label",
                    &[
                        ("count", tour.stops.len().into()),
                        ("seconds", format!("{:.0}", tour.duration_secs()).into()),
                    ],
                ));
            }
            ui.horizontal(|ui| {
                if has_view(&node.item)
                    && ui.button(lang.text("placemarks-fly-to-action")).clicked()
                {
                    goto = Some(id);
                }
                if ui.button(lang.text("places-delete-action")).clicked() {
                    action = Some(Action::Delete(id));
                }
            });
        }
        if path_selected {
            super::widgets::small(ui, self, "places.editPoints", serde_json::Value::Null);
        }
        if link_selected {
            super::widgets::small(ui, self, "places.refreshLink", serde_json::Value::Null);
        }
        let marker_selected = self.places.selection.is_some_and(|id| {
            self.places
                .items
                .find(id)
                .is_some_and(|node| matches!(node.item, PlaceItem::Marker(_)))
        });
        if photo_selected {
            super::widgets::small(ui, self, "places.photo", serde_json::Value::Null);
        }
        if marker_selected {
            super::widgets::small(ui, self, "places.viewshed", serde_json::Value::Null);
        }
        if tour_selected {
            ui.horizontal(|ui| {
                super::widgets::small(ui, self, "tour.play", serde_json::Value::Null);
                if ui.button(lang.text("tour-pane-edit")).clicked()
                    && self.settings.workspace.right_pane
                        != Some(globecraft_data::settings::workspace::PaneTab::Tour)
                {
                    self.run_reporting("ui.pane.tour", serde_json::Value::Null);
                }
            });
        }
        if pick_icon && let Some(icon) = crate::app::ground_overlays::pick_picture() {
            self.run_reporting("places.style", serde_json::json!({"icon": icon}));
        }
        if let Some(params) = style {
            self.run_reporting("places.style", params);
        }
        if let Some(mut params) = turned {
            // Moved to where one looks, by the view's middle.
            if params.get("here").is_some() {
                params = serde_json::json!({"lat": self.cam.lat, "lon": self.cam.lon});
            }
            self.run_reporting("places.transformModel", params);
        }
        if stretch {
            self.run_reporting("places.editPoints", serde_json::Value::Null);
        }
        if let Some(opacity) = overlay_opacity {
            self.run_reporting("places.style", serde_json::json!({"opacity": opacity}));
        }
        match action {
            Some(Action::Delete(id)) => {
                self.places
                    .delete(id, self.measure.paths.undo_steps(), false);
                self.places.selection = None;
            }
            Some(Action::Move(id, parent)) => {
                self.places.items.move_into(id, parent);
            }
            None => {}
        }
        goto
    }
}

fn add_center_placemark(
    places: &mut Places,
    selection: &mut Option<u64>,
    new_name: &mut String,
    center: (f64, f64),
    world: Body,
    lang: Lang,
) {
    let parent = selection.filter(|id| {
        places
            .find_mut(*id)
            .is_some_and(|node| matches!(node.item, PlaceItem::Folder { link: None, .. }))
    });
    let name = if new_name.trim().is_empty() {
        lang.format(
            "placemarks-generated-name",
            &[("number", (places.len() + 1).to_string().into())],
        )
    } else {
        new_name.trim().to_owned()
    };
    let node = PlaceNode::marker(Placemark {
        name,
        desc: String::new(),
        lat: center.0,
        lon: center.1,
        ..Default::default()
    })
    .on(world);
    *selection = Some(node.id());
    places.insert(parent, node);
    new_name.clear();
}

/// A path's length (and a polygon's area) and its look: line colour and width, a
/// polygon's fill. A changed look, as `places.style` parameters.
fn path_details(
    ui: &mut egui::Ui,
    path: &globecraft_core::placemark::PlacePath,
    (world, model): (Body, globecraft_core::earth_model::EarthModel),
    units: globecraft_core::units::DistanceUnits,
    lang: Lang,
) -> Option<serde_json::Value> {
    // Another world is measured on a sphere of its size.
    let model = if world == Body::Earth {
        model
    } else {
        globecraft_core::earth_model::EarthModel::PerfectSphere
    };
    let length_km = path.length_km(model) * world.scale();
    ui.label(lang.format(
        "places-path-length-label",
        &[("length", units.distance(length_km).into())],
    ));
    if let Some(km2) = path.area_km2(model) {
        ui.label(lang.format(
            "places-path-area-label",
            &[("area", units.area(km2 * world.scale().powi(2)).into())],
        ));
    }
    let mut style = path.style;
    ui.horizontal(|ui| {
        ui.label(lang.text("places-path-line-label"));
        ui.color_edit_button_srgba_unmultiplied(&mut style.line);
        ui.label(lang.text("places-path-width-label"));
        ui.add(
            egui::DragValue::new(&mut style.width_points)
                .range(0.0..=crate::app::place_paths::MAX_LINE_WIDTH_POINTS)
                .speed(0.1)
                .suffix(" pt"),
        );
        if path.is_polygon() {
            ui.label(lang.text("places-path-fill-label"));
            ui.color_edit_button_srgba_unmultiplied(&mut style.fill);
        }
    });
    (style != path.style).then(|| {
        serde_json::json!({
            "line": crate::app::place_paths::hex_rgba(style.line),
            "width": style.width_points,
            "fill": crate::app::place_paths::hex_rgba(style.fill),
        })
    })
}

/// A placemark's colours, size and icon: a changed look as `places.style` parameters,
/// and whether to choose an icon.
fn marker_details(
    ui: &mut egui::Ui,
    style: &MarkerStyle,
    lang: Lang,
) -> (Option<serde_json::Value>, bool) {
    let mut now = style.clone();
    let mut pick = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(lang.text("places-mark-color-label"));
        let usual = match style.icon {
            Some(_) => [255; 4],
            None => MarkerStyle::DOT_RGBA,
        };
        let mut color = style.color.unwrap_or(usual);
        if (ui.color_edit_button_srgba_unmultiplied(&mut color)).changed() {
            now.color = Some(color);
        }
        ui.label(lang.text("places-mark-size-label"));
        let sizes = 0.0..=MarkerStyle::MAX_SCALE;
        ui.add(
            egui::DragValue::new(&mut now.scale)
                .range(sizes)
                .speed(0.02),
        );
        ui.label(lang.text("places-mark-name-label"));
        ui.color_edit_button_srgba_unmultiplied(&mut now.label);
        pick = ui.button(lang.text("places-mark-icon-action")).clicked();
        if style.icon.is_some() && ui.button(lang.text("places-mark-dot-action")).clicked() {
            now.icon = None;
        }
    });
    let hex = crate::app::place_paths::hex_rgba;
    let changed = (now != *style).then(|| {
        serde_json::json!({
            "color": now.color.map(hex),
            "scale": now.scale,
            "icon": now.icon.unwrap_or_default(),
            "label": hex(now.label),
        })
    });
    (changed, pick)
}

/// A 3D model's way, size and height. A change, as `places.transformModel` parameters;
/// `here` when it is to come to the middle of the view.
fn model_details(ui: &mut egui::Ui, model: &PlaceModel, lang: Lang) -> Option<serde_json::Value> {
    let mut changed = None;
    let mut number =
        |ui: &mut egui::Ui, label: &str, key: &str, value: f64, speed: f64, end: &str| {
            let mut now = value;
            let name = lang.text(label);
            ui.label(name);
            let drag = egui::DragValue::new(&mut now)
                .speed(speed)
                .suffix(end)
                .max_decimals(3);
            let field = ui.add(drag);
            super::widgets::name_widget(&field, name);
            if field.changed() {
                changed = Some(serde_json::json!({key: now}));
            }
        };
    ui.horizontal_wrapped(|ui| {
        number(
            ui,
            "places-model-heading",
            "heading_deg",
            model.heading_deg,
            1.0,
            "°",
        );
        let scale = model.scale[0];
        let speed = (scale.abs() * 0.01).max(0.001);
        number(ui, "places-model-size", "scale", scale, speed, "");
        let height = match model.from {
            HeightFrom::OnGround => 0.0,
            HeightFrom::Ground | HeightFrom::Sea => model.height_m,
        };
        number(ui, "places-model-height", "height_m", height, 0.5, " m");
    });
    let mut from = model.from;
    ui.horizontal_wrapped(|ui| {
        for (kind, label) in [
            (HeightFrom::OnGround, "places-model-on-ground"),
            (HeightFrom::Ground, "places-model-over-ground"),
            (HeightFrom::Sea, "places-model-over-sea"),
        ] {
            ui.selectable_value(&mut from, kind, lang.text(label));
        }
    });
    if from != model.from {
        let code = match from {
            HeightFrom::OnGround => "on_ground",
            HeightFrom::Ground => "ground",
            HeightFrom::Sea => "sea",
        };
        changed = Some(serde_json::json!({"height_from": code}));
    }
    let here = ui.button(lang.text("places-model-here"));
    if here
        .on_hover_text(lang.text("places-model-here-help"))
        .clicked()
    {
        changed = Some(serde_json::json!({"here": true}));
    }
    changed
}

fn selected_name_editor(ui: &mut egui::Ui, name: &mut String, reveal: bool) -> egui::Response {
    let response = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
    if reveal {
        response.request_focus();
        response.scroll_to_me(Some(egui::Align::Center));
    }
    response
}

#[cfg(test)]
mod tests;
