//! Icons drawn in code on a 24-unit grid: neutral ink strokes with accent fills, independent of
//! font glyph coverage.
//!
//! The general-purpose icons are RustGIS's (`crates/ui-egui/src/icons.rs`, Apache-2.0); the globe,
//! live-layer and GlobeCraft icons at the end are GlobeCraft's own. See CREDITS.md.

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};
use std::f32::consts::{PI, TAU};

mod worlds;

struct P<'a> {
    p: &'a Painter,
    r: Rect,
    ink: Color32,
    acc: Color32,
    /// Monochrome icons (Settings › Appearance): every colour but greys in this one.
    mono: Option<Color32>,
}

/// Where the app leaves the Monochrome icons setting for `paint`, which has no `App`.
const MONO_KEY: &str = "icons-mono";

/// Sets the one colour icons draw every hue in, or `None` for their own colours.
pub(in crate::app) fn set_mono(ctx: &egui::Context, mono: Option<Color32>) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(MONO_KEY), mono));
}

/// The one colour icons draw in, if Monochrome Icons is on.
pub(in crate::app) fn mono(ctx: &egui::Context) -> Option<Color32> {
    ctx.data(|d| d.get_temp(egui::Id::new(MONO_KEY)).flatten())
}

impl P<'_> {
    /// A colour as drawn: in monochrome, a hue becomes the monochrome colour, with its
    /// opacity; greys, white and black stay.
    fn c(&self, c: Color32) -> Color32 {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let Some(mono) = self.mono else { return c };
        if max == 0 || f32::from(max - min) / f32::from(max) < 0.25 {
            return c;
        }
        let [ar, ag, ab, _] = mono.to_srgba_unmultiplied();
        Color32::from_rgba_unmultiplied(ar, ag, ab, a)
    }
    fn s(&self) -> f32 {
        self.r.width() / 24.0
    }
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.r.min.x + x * self.s(), self.r.min.y + y * self.s())
    }
    fn w(&self, w: f32) -> f32 {
        (w * self.s()).max(1.0)
    }
    fn line(&self, pts: &[(f32, f32)], w: f32, c: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        self.p
            .add(Shape::line(v, Stroke::new(self.w(w), self.c(c))));
    }
    fn closed(&self, pts: &[(f32, f32)], w: f32, c: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        self.p
            .add(Shape::closed_line(v, Stroke::new(self.w(w), self.c(c))));
    }
    /// A band between two curves of the same length, shaded from `low` along the
    /// first to `high` along the second (aurora light, gradients).
    fn band(&self, lower: &[(f32, f32)], upper: &[(f32, f32)], low: Color32, high: Color32) {
        let mut mesh = egui::Mesh::default();
        for (&(x0, y0), &(x1, y1)) in lower.iter().zip(upper) {
            mesh.colored_vertex(self.pt(x0, y0), self.c(low));
            mesh.colored_vertex(self.pt(x1, y1), self.c(high));
        }
        for i in 0..lower.len().min(upper.len()).saturating_sub(1) as u32 {
            let k = 2 * i;
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 3, k + 2);
        }
        self.p.add(Shape::mesh(mesh));
    }
    /// A fill of a shape every edge of which `centre` sees (a flame's tongues),
    /// fanned out from it.
    fn fan(&self, centre: (f32, f32), pts: &[(f32, f32)], c: Color32) {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(self.pt(centre.0, centre.1), self.c(c));
        for &(x, y) in pts {
            mesh.colored_vertex(self.pt(x, y), self.c(c));
        }
        let corners = pts.len() as u32;
        for i in 0..corners {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % corners);
        }
        self.p.add(Shape::mesh(mesh));
    }
    /// Convex fill.
    fn fill(&self, pts: &[(f32, f32)], c: Color32) {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        self.p
            .add(Shape::convex_polygon(v, self.c(c), Stroke::NONE));
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "icon drawing primitives mirror the 24-unit grid coordinates"
    )]
    fn rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
        round: f32,
    ) {
        let r = Rect::from_min_max(self.pt(x, y), self.pt(x + w, y + h));
        if let Some(f) = fill {
            self.p.rect_filled(r, round * self.s(), self.c(f));
        }
        if let Some((sw, c)) = stroke {
            self.p.rect_stroke(
                r,
                round * self.s(),
                Stroke::new(self.w(sw), self.c(c)),
                egui::StrokeKind::Middle,
            );
        }
    }
    fn circle(
        &self,
        x: f32,
        y: f32,
        rad: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    ) {
        let c = self.pt(x, y);
        if let Some(f) = fill {
            self.p.circle_filled(c, rad * self.s(), self.c(f));
        }
        if let Some((sw, col)) = stroke {
            self.p
                .circle_stroke(c, rad * self.s(), Stroke::new(self.w(sw), self.c(col)));
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "icon drawing primitives mirror the 24-unit grid coordinates"
    )]
    fn arc(&self, cx: f32, cy: f32, rad: f32, a0: f32, a1: f32, w: f32, c: Color32) {
        let n = 24;
        let pts: Vec<(f32, f32)> = (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
                (cx + rad * a.cos(), cy + rad * a.sin())
            })
            .collect();
        self.line(&pts, w, c);
    }
    fn dashed_rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        let pts = [
            self.pt(x, y),
            self.pt(x + w, y),
            self.pt(x + w, y + h),
            self.pt(x, y + h),
            self.pt(x, y),
        ];
        self.p.extend(Shape::dashed_line(
            &pts,
            Stroke::new(self.w(1.3), self.c(c)),
            2.2 * self.s(),
            1.6 * self.s(),
        ));
    }
    fn text(&self, x: f32, y: f32, s: &str, size: f32, c: Color32) {
        self.p.text(
            self.pt(x, y),
            egui::Align2::CENTER_CENTER,
            s,
            super::theme::semibold(size * self.s()),
            self.c(c),
        );
    }
    fn tint(&self, a: u8) -> Color32 {
        self.acc.gamma_multiply(a as f32 / 255.0)
    }

    // Composite pieces.
    fn globe(&self, cx: f32, cy: f32, r: f32) {
        self.circle(cx, cy, r, Some(self.tint(60)), Some((1.4, self.ink)));
        self.line(&[(cx - r, cy), (cx + r, cy)], 1.1, self.ink);
        let n = 16;
        let mer: Vec<(f32, f32)> = (0..=n)
            .map(|i| {
                let a = (-90.0 + 180.0 * i as f32 / n as f32).to_radians();
                (cx + r * 0.45 * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.line(&mer, 1.1, self.ink);
        let mer2: Vec<(f32, f32)> = mer.iter().map(|(x, y)| (2.0 * cx - x, *y)).collect();
        self.line(&mer2, 1.1, self.ink);
    }
    fn magnifier(&self, cx: f32, cy: f32, r: f32) {
        self.circle(cx, cy, r, Some(self.tint(45)), Some((1.6, self.ink)));
        let d = r * 0.72;
        self.line(
            &[(cx + d, cy + d), (cx + d + 5.0, cy + d + 5.0)],
            2.4,
            self.ink,
        );
    }
    fn cursor(&self, x: f32, y: f32, k: f32) {
        let pts = [
            (x, y),
            (x, y + 11.0 * k),
            (x + 3.0 * k, y + 8.2 * k),
            (x + 5.2 * k, y + 12.5 * k),
            (x + 7.0 * k, y + 11.6 * k),
            (x + 4.9 * k, y + 7.4 * k),
            (x + 8.5 * k, y + 7.2 * k),
        ];
        let v: Vec<Pos2> = pts.iter().map(|(a, b)| self.pt(*a, *b)).collect();
        self.p.add(Shape::Path(egui::epaint::PathShape {
            points: v,
            closed: true,
            fill: Color32::WHITE,
            stroke: Stroke::new(self.w(1.2), self.ink).into(),
        }));
    }
    /// Paper: a page or a table's white, dark grey in the dark theme. Asked of the theme, not
    /// guessed from the ink, which may be a mid grey (the light theme's disabled text).
    fn paper(&self) -> Color32 {
        if self.p.ctx().global_style().visuals.dark_mode {
            Color32::from_gray(40)
        } else {
            Color32::WHITE
        }
    }
    fn page(&self, x: f32, y: f32, w: f32, h: f32) {
        let f = 4.0;
        self.fill(
            &[
                (x, y),
                (x + w - f, y),
                (x + w, y + f),
                (x + w, y + h),
                (x, y + h),
            ],
            self.paper(),
        );
        self.closed(
            &[
                (x, y),
                (x + w - f, y),
                (x + w, y + f),
                (x + w, y + h),
                (x, y + h),
            ],
            1.3,
            self.ink,
        );
        self.line(
            &[(x + w - f, y), (x + w - f, y + f), (x + w, y + f)],
            1.1,
            self.ink,
        );
    }
    fn table(&self, x: f32, y: f32, w: f32, h: f32) {
        self.rect(x, y, w, h, Some(self.paper()), None, 1.0);
        self.rect(x, y, w, 3.5, Some(self.acc), None, 1.0);
        self.rect(x, y, w, h, None, Some((1.3, self.ink)), 1.0);
        let rows = 3;
        for i in 1..rows {
            let yy = y + 3.5 + (h - 3.5) * i as f32 / rows as f32;
            self.line(&[(x, yy), (x + w, yy)], 0.9, self.ink);
        }
        self.line(
            &[(x + w * 0.4, y + 3.5), (x + w * 0.4, y + h)],
            0.9,
            self.ink,
        );
    }
    /// A bookmark ribbon in the box `x, y, w, h` (the tab's notch and accent band scale with it).
    fn bookmark(&self, x: f32, y: f32, w: f32, h: f32) {
        let k = h / 18.0;
        let outline = [
            (x, y),
            (x + w, y),
            (x + w, y + h),
            (x + w / 2.0, y + h - 5.0 * k),
            (x, y + h),
        ];
        self.fill(&outline, self.tint(60));
        self.fill(
            &[(x, y), (x + w, y), (x + w, y + 5.0 * k), (x, y + 5.0 * k)],
            self.acc,
        );
        self.closed(&outline, 1.5, self.ink);
    }
    fn plus_badge(&self, x: f32, y: f32) {
        self.circle(x, y, 4.2, Some(Color32::from_rgb(0x16, 0x9A, 0x5A)), None);
        self.line(&[(x - 2.2, y), (x + 2.2, y)], 1.5, Color32::WHITE);
        self.line(&[(x, y - 2.2), (x, y + 2.2)], 1.5, Color32::WHITE);
    }
    fn layers(&self, x: f32, y: f32, k: f32) {
        for (i, a) in [(2.0, 90u8), (0.0, 170u8)] {
            let yy = y + i * k * 2.0;
            let pts = [
                (x + 10.0 * k, yy),
                (x + 20.0 * k, yy + 5.0 * k),
                (x + 10.0 * k, yy + 10.0 * k),
                (x, yy + 5.0 * k),
            ];
            self.fill(&pts, self.tint(a));
            self.closed(&pts, 1.3, self.ink);
        }
    }
    fn polygon_shape(&self, pts: &[(f32, f32)], a: u8) {
        // Fan triangulation from the first vertex (fine for these small, near-convex shapes).
        let Some(first) = pts.first() else { return };
        for w in pts.windows(2).skip(1) {
            if let [b, c] = w {
                self.fill(&[*first, *b, *c], self.tint(a));
            }
        }
        self.closed(pts, 1.4, self.ink);
    }
}

/// A small frameless button showing only icon `name`, with `help` as its tooltip and
/// accessible name.
pub(in crate::app) fn icon_button(ui: &mut egui::Ui, name: &str, help: &str) -> egui::Response {
    let side = ui.spacing().interact_size.y;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), help));
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if response.hovered() || response.is_pointer_button_down_on() {
            ui.painter()
                .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let accent = super::theme::Tokens::get(ui.ctx()).accent;
        paint(
            ui.painter(),
            Rect::from_center_size(rect.center(), egui::vec2(side - 6.0, side - 6.0)),
            name,
            visuals.text_color(),
            if ui.is_enabled() {
                accent
            } else {
                visuals.text_color()
            },
        );
    }
    response.on_hover_text(help)
}

/// A row or choice of a list with icon `name` before `text`: egui's `selectable_label`.
pub(in crate::app) fn selectable(
    ui: &mut egui::Ui,
    chosen: bool,
    name: &str,
    text: impl Into<String>,
) -> egui::Response {
    const SIDE_POINTS: f32 = 16.0;
    let id = egui::Id::new("icon-of-choice");
    let icon = egui::Atom::custom(id, egui::Vec2::splat(SIDE_POINTS));
    let button = egui::Button::selectable(chosen, (icon, text.into())).atom_ui(ui);
    if let Some(rect) = button.rect(id) {
        let ink = ui.style().interact_selectable(&button.response, chosen);
        let accent = super::theme::Tokens::get(ui.ctx()).accent;
        paint(ui.painter(), rect, name, ink.text_color(), accent);
    }
    button.response
}

/// A button with icon `name` before `text`, styled like egui's own buttons (framed, or
/// frameless with a hover fill inside menus).
pub(in crate::app) fn button(
    ui: &mut egui::Ui,
    name: &str,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let pad = ui.spacing().button_padding;
    let icon = ui.text_style_height(&egui::TextStyle::Button).max(14.0);
    let gap = ui.spacing().icon_spacing.max(4.0);
    let galley = text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let size = egui::vec2(
        pad.x * 2.0 + icon + gap + galley.size().x,
        (pad.y * 2.0 + galley.size().y.max(icon)).max(ui.spacing().interact_size.y),
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), galley.text())
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let framed = ui.visuals().button_frame;
        if framed || response.hovered() || response.is_pointer_button_down_on() {
            ui.painter().rect(
                rect.expand(visuals.expansion),
                visuals.corner_radius,
                visuals.weak_bg_fill,
                if framed {
                    visuals.bg_stroke
                } else {
                    Stroke::NONE
                },
                egui::StrokeKind::Inside,
            );
        }
        let ink = visuals.text_color();
        let accent = super::theme::Tokens::get(ui.ctx()).accent;
        let icon_rect = Rect::from_min_size(
            pos2(rect.left() + pad.x, rect.center().y - icon / 2.0),
            egui::vec2(icon, icon),
        );
        paint(ui.painter(), icon_rect, name, ink, accent);
        let text_pos = pos2(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(text_pos, galley, ink);
    }
    response
}

// Colours and shapes of GlobeCraft's own icons.
const GREEN: Color32 = Color32::from_rgb(0x16, 0x9A, 0x5A);
const RED: Color32 = Color32::from_rgb(0xD1, 0x3C, 0x3C);
const AMBER: Color32 = Color32::from_rgb(0xE5, 0x9E, 0x1A);
const SKY: Color32 = Color32::from_rgb(0x3B, 0x9C, 0xE8);
const SEA: Color32 = Color32::from_rgb(0x2F, 0x6F, 0xD6);
const LAND: Color32 = Color32::from_rgb(0x3C, 0xA8, 0x5C);
const W: Color32 = Color32::WHITE;

impl P<'_> {
    /// A star-shaped polygon, filled as a fan from its centre.
    fn poly(&self, pts: &[(f32, f32)], c: Color32) {
        let n = pts.len() as f32;
        let (cx, cy) = pts
            .iter()
            .fold((0.0, 0.0), |(x, y), (px, py)| (x + px / n, y + py / n));
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(self.pt(cx, cy), self.c(c));
        for &(x, y) in pts {
            mesh.colored_vertex(self.pt(x, y), self.c(c));
        }
        let k = pts.len() as u32;
        for i in 0..k {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % k);
        }
        self.p.add(Shape::mesh(mesh));
    }
    fn head(&self, x: f32, y: f32, angle_deg: f32, size: f32, c: Color32) {
        let a = angle_deg.to_radians();
        let (dx, dy) = (a.cos(), a.sin());
        let (nx, ny) = (-dy, dx);
        self.fill(
            &[
                (x + dx * size, y + dy * size),
                (x + nx * size * 0.8, y + ny * size * 0.8),
                (x - nx * size * 0.8, y - ny * size * 0.8),
            ],
            c,
        );
    }
    fn star5(&self, cx: f32, cy: f32, r: f32, c: Color32, outline: Option<f32>) {
        let pts: Vec<(f32, f32)> = (0..10)
            .map(|i| {
                let a = -PI / 2.0 + i as f32 * PI / 5.0;
                let rr = if i % 2 == 0 { r } else { r * 0.45 };
                (cx + rr * a.cos(), cy + rr * a.sin())
            })
            .collect();
        match outline {
            Some(w) => self.closed(&pts, w, c),
            None => self.poly(&pts, c),
        }
    }
    fn pin_shape(
        &self,
        cx: f32,
        top: f32,
        r: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    ) {
        let cy = top + r;
        let tip = cy + r * 2.0;
        // Over the top of the head, from lower right round to lower left.
        let mut pts: Vec<(f32, f32)> = (0..=24)
            .map(|i| {
                let a = (-35.0 + 250.0 * i as f32 / 24.0).to_radians();
                (cx + r * a.cos(), cy - r * a.sin())
            })
            .collect();
        pts.push((cx, tip));
        if let Some(f) = fill {
            self.poly(&pts, f);
        }
        if let Some((w, c)) = stroke {
            self.closed(&pts, w, c);
        }
    }
    fn folder_shape(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    ) {
        let tab = [
            (x, y + 2.0),
            (x, y),
            (x + w * 0.4, y),
            (x + w * 0.5, y + 2.0),
        ];
        let body = [(x, y + 2.0), (x + w, y + 2.0), (x + w, y + h), (x, y + h)];
        if let Some(f) = fill {
            self.fill(&tab, f);
            self.fill(&body, f);
        }
        if let Some((sw, c)) = stroke {
            self.line(
                &[
                    (x, y + h),
                    (x, y),
                    (x + w * 0.4, y),
                    (x + w * 0.5, y + 2.0),
                    (x + w, y + 2.0),
                    (x + w, y + h),
                    (x, y + h),
                ],
                sw,
                c,
            );
        }
    }
    fn cloud_shape(
        &self,
        cx: f32,
        cy: f32,
        s: f32,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    ) {
        let parts = [(-4.0, 1.5, 3.5), (0.5, -1.0, 5.0), (4.5, 1.8, 3.2)];
        if let Some(f) = fill {
            for (dx, dy, r) in parts {
                self.circle(cx + dx * s, cy + dy * s, r * s, Some(f), None);
            }
            self.rect(
                cx - 4.0 * s,
                cy + 1.0 * s,
                8.5 * s,
                4.0 * s,
                Some(f),
                None,
                0.0,
            );
        }
        if let Some((w, c)) = stroke {
            self.arc(cx - 4.0 * s, cy + 1.5 * s, 3.5 * s, 90.0, 250.0, w, c);
            self.arc(cx + 0.5 * s, cy - 1.0 * s, 5.0 * s, 195.0, 345.0, w, c);
            self.arc(cx + 4.5 * s, cy + 1.8 * s, 3.2 * s, 270.0, 450.0, w, c);
            self.line(
                &[(cx - 4.0 * s, cy + 5.0 * s), (cx + 4.5 * s, cy + 5.0 * s)],
                w,
                c,
            );
        }
    }
    fn gear_shape(
        &self,
        cx: f32,
        cy: f32,
        r: f32,
        teeth: usize,
        fill: Option<Color32>,
        stroke: Option<(f32, Color32)>,
    ) {
        let n = teeth * 4;
        let pts: Vec<(f32, f32)> = (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * TAU;
                let rr = if (i / 2) % 2 == 0 { r } else { r * 0.78 };
                (cx + rr * a.cos(), cy + rr * a.sin())
            })
            .collect();
        if let Some(f) = fill {
            self.poly(&pts, f);
        }
        if let Some((w, c)) = stroke {
            self.closed(&pts, w, c);
        }
    }
    fn wave(&self, x0: f32, x1: f32, y: f32, amp: f32, w: f32, c: Color32) {
        let pts: Vec<(f32, f32)> = (0..=24)
            .map(|i| {
                let x = x0 + (x1 - x0) * i as f32 / 24.0;
                (x, y + amp * ((x - x0) / (x1 - x0) * TAU * 1.5).sin())
            })
            .collect();
        self.line(&pts, w, c);
    }
    fn earth_disc(&self, cx: f32, cy: f32, r: f32) {
        self.circle(cx, cy, r, Some(SEA), None);
        let k = r / 8.0;
        self.poly(
            &[
                (cx - 5.0 * k, cy - 4.0 * k),
                (cx - 1.0 * k, cy - 6.0 * k),
                (cx + 1.0 * k, cy - 2.0 * k),
                (cx - 2.0 * k, cy + 1.0 * k),
                (cx - 5.5 * k, cy - 1.0 * k),
            ],
            LAND,
        );
        self.poly(
            &[
                (cx + 2.0 * k, cy + 1.0 * k),
                (cx + 6.0 * k, cy),
                (cx + 5.0 * k, cy + 5.0 * k),
                (cx + 2.5 * k, cy + 6.0 * k),
            ],
            LAND,
        );
    }
}

/// Paints icon `name` into `r`. `ink` draws outlines, `accent` the colour parts.
pub(in crate::app) fn paint(painter: &Painter, r: Rect, name: &str, ink: Color32, accent: Color32) {
    let p = P {
        p: painter,
        r,
        ink,
        acc: accent,
        mono: mono(painter.ctx()),
    };
    let green = Color32::from_rgb(0x16, 0x9A, 0x5A);
    let red = Color32::from_rgb(0xD1, 0x3C, 0x3C);
    let amber = Color32::from_rgb(0xE5, 0x9E, 0x1A);
    let teal = Color32::from_rgb(0x0E, 0x93, 0x84);
    match name {
        // The GlobeCraft logo (Bloom), drawn from its generated mask in the icon's ink.
        "logo" => super::brand::paint_bloom(painter, r, ink),
        "settings" => {
            p.gear_shape(12.0, 12.0, 9.5, 8, None, Some((1.4, ink)));
            p.circle(12.0, 12.0, 3.0, None, Some((1.4, accent)));
        }
        "fullscreen" => {
            for (x, y, dx, dy) in [
                (3.0, 3.0, 1.0, 1.0),
                (21.0, 3.0, -1.0, 1.0),
                (3.0, 21.0, 1.0, -1.0),
                (21.0, 21.0, -1.0, -1.0),
            ] {
                p.line(&[(x, y + 5.0 * dy), (x, y), (x + 5.0 * dx, y)], 1.4, ink);
            }
        }
        "nav_controls" => {
            p.circle(12.0, 12.0, 10.0, Some(p.tint(40)), Some((1.2, ink)));
            for a in [-90.0f32, 0.0, 90.0, 180.0] {
                let r = a.to_radians();
                p.head(12.0 + 5.5 * r.cos(), 12.0 + 5.5 * r.sin(), a, 2.6, ink);
            }
            p.circle(12.0, 12.0, 1.6, Some(accent), None);
        }
        "satellite" => {
            p.rect(
                9.0,
                9.0,
                6.0,
                6.0,
                Some(Color32::from_gray(200)),
                Some((1.2, ink)),
                1.0,
            );
            p.rect(1.5, 9.5, 6.0, 5.0, Some(SEA), Some((0.8, ink)), 0.5);
            p.rect(16.5, 9.5, 6.0, 5.0, Some(SEA), Some((0.8, ink)), 0.5);
            p.line(&[(7.5, 12.0), (9.0, 12.0)], 1.0, ink);
            p.line(&[(15.0, 12.0), (16.5, 12.0)], 1.0, ink);
            p.arc(12.0, 5.0, 2.5, 200.0, 340.0, 1.0, AMBER);
            p.line(&[(12.0, 9.0), (12.0, 6.0)], 1.0, ink);
        }
        "plane" => {
            p.fill(
                &[
                    (12.0, 2.0),
                    (13.6, 5.0),
                    (13.6, 19.0),
                    (12.0, 21.5),
                    (10.4, 19.0),
                    (10.4, 5.0),
                ],
                accent,
            );
            p.fill(
                &[(13.6, 9.0), (22.0, 14.0), (22.0, 15.5), (13.6, 13.5)],
                accent,
            );
            p.fill(
                &[(10.4, 9.0), (2.0, 14.0), (2.0, 15.5), (10.4, 13.5)],
                accent,
            );
            p.fill(
                &[(13.0, 17.5), (17.0, 20.5), (17.0, 21.5), (12.5, 20.5)],
                accent,
            );
            p.fill(
                &[(11.0, 17.5), (7.0, 20.5), (7.0, 21.5), (11.5, 20.5)],
                accent,
            );
        }
        "coast" => {
            // Land, its shore drawn as a border is, and the sea's waves beside it.
            p.fill(
                &[(3.0, 3.0), (10.5, 3.0), (12.0, 21.0), (3.0, 21.0)],
                p.tint(60),
            );
            let shore: Vec<(f32, f32)> = (0..=18)
                .map(|i| {
                    let y = 3.0 + i as f32;
                    (11.0 + (y * 0.6).sin() * 1.6, y)
                })
                .collect();
            p.line(&shore, 2.2, red);
            for y in [8.0, 13.0, 18.0] {
                let wave: Vec<(f32, f32)> = (0..=8)
                    .map(|i| {
                        let x = 15.0 + i as f32 * 0.75;
                        (x, y + (x * 1.4).sin() * 1.0)
                    })
                    .collect();
                p.line(&wave, 1.5, SKY);
            }
        }
        "cloud" => {
            // As wide as the other icons are tall, centred (Julien, 2 Dec 2026).
            p.cloud_shape(
                12.0,
                12.6,
                1.25,
                Some(Color32::from_gray(225)),
                Some((1.2, ink)),
            );
        }
        "air_quality" => {
            // Haze: three wavy lines over a dot.
            for (row, colour) in [(7.0, SKY), (12.0, AMBER), (17.0, RED)] {
                let wave: Vec<(f32, f32)> = (0..=12)
                    .map(|step| {
                        let x = 4.0 + step as f32 * (16.0 / 12.0);
                        (x, row + 1.5 * (x * 0.8).sin())
                    })
                    .collect();
                p.line(&wave, 2.0, colour);
            }
        }
        "point_cloud" => {
            // Points scattered over a slope: ground below, a tree and a roof above.
            for (x, y, colour) in [
                (4.0, 19.0, AMBER),
                (8.0, 18.0, AMBER),
                (12.0, 18.5, AMBER),
                (16.0, 17.5, AMBER),
                (20.0, 18.0, AMBER),
                (6.0, 13.0, GREEN),
                (8.5, 9.0, GREEN),
                (10.0, 13.5, GREEN),
                (15.0, 11.0, RED),
                (18.5, 11.0, RED),
                (16.5, 7.0, RED),
            ] {
                p.circle(x, y, 1.4, Some(colour), None);
            }
        }
        "lightning" => {
            // A bolt: two wedges, the upper one down to the left, the lower one on
            // from its middle down to a point.
            let upper = [(14.5, 2.0), (6.0, 13.5), (13.0, 12.0)];
            let lower = [(11.0, 10.5), (18.5, 9.5), (9.0, 22.0)];
            p.poly(&upper, AMBER);
            p.poly(&lower, AMBER);
            p.line(&[upper[0], upper[1], (11.0, 12.6)], 1.0, ink);
            p.line(&[(13.0, 10.3), lower[1], lower[2]], 1.0, ink);
        }
        "cyclone" => {
            // The storm's symbol: an eye with two arms curling out of it.
            let arm = |start: f32| -> Vec<(f32, f32)> {
                (0..=14)
                    .map(|step| {
                        let t = step as f32 / 14.0;
                        let angle = start + t * 1.4 * std::f32::consts::PI;
                        let radius = 3.0 + t * 6.5;
                        (12.0 + radius * angle.cos(), 12.0 + radius * angle.sin())
                    })
                    .collect()
            };
            p.line(&arm(0.0), 2.2, SKY);
            p.line(&arm(std::f32::consts::PI), 2.2, SKY);
            p.circle(12.0, 12.0, 3.0, None, Some((1.8, ink)));
        }
        "wind" => {
            // Three gusts, each a stroke ending in a curl (up, up, down).
            let gust = |from: f32, y: f32, curl: (f32, f32), up: bool| {
                let (cx, radius) = curl;
                let mut points = vec![(from, y), (cx, y)];
                let centre = if up { y - radius } else { y + radius };
                // From under (or over) the curl's centre, three quarters round.
                for step in 1..=12 {
                    let turn = step as f32 / 12.0 * 1.5 * std::f32::consts::PI;
                    let (sin, cos) = turn.sin_cos();
                    points.push(if up {
                        (cx + radius * sin, centre + radius * cos)
                    } else {
                        (cx + radius * sin, centre - radius * cos)
                    });
                }
                points
            };
            p.line(&gust(2.0, 9.0, (14.0, 3.0), true), 1.8, ink);
            p.line(&gust(2.0, 13.5, (18.0, 3.0), true), 2.0, SKY);
            p.line(&gust(4.0, 18.0, (13.0, 2.5), false), 1.8, ink);
        }
        "sunset" => {
            // Half a sun on the horizon, its rays, and the ground.
            for i in 0..5 {
                let a = (180.0 + i as f32 * 45.0).to_radians();
                p.line(
                    &[
                        (12.0 + 7.5 * a.cos(), 15.0 + 7.5 * a.sin()),
                        (12.0 + 10.5 * a.cos(), 15.0 + 10.5 * a.sin()),
                    ],
                    2.0,
                    AMBER,
                );
            }
            let half: Vec<_> = (0..=12)
                .map(|i| {
                    let a = (180.0 + i as f32 * 15.0).to_radians();
                    (12.0 + 5.0 * a.cos(), 15.0 + 5.0 * a.sin())
                })
                .collect();
            p.line(&half, 2.0, AMBER);
            p.line(&[(2.0, 15.5), (22.0, 15.5)], 2.0, ink);
            p.line(&[(6.0, 20.0), (18.0, 20.0)], 1.8, ink);
        }
        "sun" => {
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                p.line(
                    &[
                        (12.0 + 7.0 * a.cos(), 12.0 + 7.0 * a.sin()),
                        (12.0 + 10.5 * a.cos(), 12.0 + 10.5 * a.sin()),
                    ],
                    2.0,
                    AMBER,
                );
            }
            p.circle(12.0, 12.0, 5.0, Some(AMBER), None);
        }
        "atmosphere" => {
            p.circle(12.0, 12.0, 10.5, Some(SKY.gamma_multiply(0.25)), None);
            p.circle(12.0, 12.0, 9.0, Some(SKY.gamma_multiply(0.45)), None);
            p.earth_disc(12.0, 12.0, 7.0);
        }
        "river" => {
            for y in [7.0, 12.0, 17.0] {
                p.wave(3.0, 21.0, y, 1.5, 1.4, if y == 12.0 { accent } else { ink });
            }
        }
        "peak" => {
            p.fill(
                &[(2.0, 21.0), (12.0, 7.0), (22.0, 21.0)],
                ink.gamma_multiply(0.75),
            );
            p.line(&[(12.0, 7.0), (12.0, 1.5)], 1.3, ink);
            p.fill(&[(12.0, 1.8), (17.5, 3.3), (12.0, 4.8)], RED);
        }
        "poi" => {
            p.pin_shape(12.0, 2.0, 6.5, Some(RED), None);
            p.star5(12.0, 8.6, 3.6, W, None);
        }
        "borders" => {
            p.poly(
                &[
                    (2.0, 5.0),
                    (12.0, 3.0),
                    (13.0, 12.0),
                    (10.0, 21.0),
                    (3.0, 18.0),
                ],
                p.tint(60),
            );
            p.poly(
                &[
                    (12.0, 3.0),
                    (22.0, 6.0),
                    (21.0, 19.0),
                    (10.0, 21.0),
                    (13.0, 12.0),
                ],
                p.tint(25),
            );
            p.line(&[(12.0, 3.0), (13.0, 12.0), (10.0, 21.0)], 1.8, RED);
            p.closed(
                &[
                    (2.0, 5.0),
                    (12.0, 3.0),
                    (22.0, 6.0),
                    (21.0, 19.0),
                    (10.0, 21.0),
                    (3.0, 18.0),
                ],
                1.2,
                ink,
            );
        }
        "borders_fine" => {
            p.poly(
                &[
                    (2.0, 5.0),
                    (12.0, 3.0),
                    (22.0, 6.0),
                    (21.0, 19.0),
                    (10.0, 21.0),
                    (3.0, 18.0),
                ],
                p.tint(40),
            );
            for line in [
                [(7.0, 4.0), (8.0, 11.0), (3.0, 12.0)],
                [(8.0, 11.0), (14.0, 12.0), (17.0, 5.0)],
                [(14.0, 12.0), (15.0, 20.0), (15.0, 20.0)],
                [(8.0, 11.0), (9.0, 20.5), (9.0, 20.5)],
                [(14.0, 12.0), (21.5, 13.0), (21.5, 13.0)],
            ] {
                p.line(&line, 0.9, RED);
            }
            p.closed(
                &[
                    (2.0, 5.0),
                    (12.0, 3.0),
                    (22.0, 6.0),
                    (21.0, 19.0),
                    (10.0, 21.0),
                    (3.0, 18.0),
                ],
                1.4,
                ink,
            );
        }
        "catalog" => {
            for (x, y, c) in [
                (3.0, 3.0, SEA),
                (13.0, 3.0, AMBER),
                (3.0, 13.0, GREEN),
                (13.0, 13.0, RED),
            ] {
                p.rect(x, y, 8.0, 8.0, Some(c), None, 2.5);
            }
        }
        "contents" => {
            for (i, c) in [SEA, GREEN, AMBER].into_iter().enumerate() {
                let y = 5.0 + i as f32 * 7.0;
                p.rect(2.5, y - 2.0, 4.0, 4.0, Some(c), None, 1.0);
                p.line(&[(9.0, y), (21.0, y)], 2.0, ink);
            }
        }
        "open" => {
            p.folder_shape(2.0, 4.0, 20.0, 16.0, Some(AMBER.gamma_multiply(0.7)), None);
            // The front flap spans the folder's full width at the bottom, leaning back.
            p.fill(
                &[(4.5, 10.0), (23.5, 10.0), (22.0, 20.0), (2.0, 20.0)],
                AMBER,
            );
        }
        "add_folder" => {
            p.folder_shape(2.0, 4.0, 20.0, 16.0, Some(AMBER), None);
            p.plus_badge(18.5, 18.0);
        }
        "pin_add" => {
            p.pin_shape(12.0, 2.0, 6.5, Some(RED), None);
            p.circle(12.0, 8.5, 2.4, Some(W), None);
            p.plus_badge(18.0, 17.5);
        }
        "north" => {
            p.circle(12.0, 12.0, 9.5, Some(p.tint(30)), Some((1.3, ink)));
            p.fill(&[(12.0, 3.5), (15.0, 12.0), (9.0, 12.0)], red);
            p.fill(&[(12.0, 20.5), (15.0, 12.0), (9.0, 12.0)], ink);
        }
        "rotate" => {
            p.globe(12.0, 12.0, 6.0);
            p.arc(12.0, 12.0, 10.0, 200.0, 330.0, 1.6, accent);
            // The head continues the arc: at its end, along the circle.
            let end = 330f32.to_radians();
            p.head(
                12.0 + 10.0 * end.cos(),
                12.0 + 10.0 * end.sin(),
                60.0,
                3.0,
                accent,
            );
        }
        // Two arrows chasing each other round: the timeline's loop.
        "loop" => {
            for (from, to) in [(200.0f32, 340.0f32), (20.0, 160.0)] {
                p.arc(12.0, 12.0, 8.0, from, to, 1.6, ink);
                let end = to.to_radians();
                p.head(
                    12.0 + 8.0 * end.cos(),
                    12.0 + 8.0 * end.sin(),
                    to + 90.0,
                    3.0,
                    accent,
                );
            }
        }
        "goto_xy" => {
            p.pin_shape(12.0, 2.0, 6.5, Some(accent), None);
            p.circle(12.0, 8.5, 2.4, Some(W), None);
            p.text(19.5, 19.5, "XY", 6.5, ink);
        }
        "places" => {
            // A folder holding a pin.
            p.folder_shape(2.0, 4.0, 20.0, 16.0, Some(AMBER), None);
            p.pin_shape(12.0, 7.0, 3.6, Some(RED), None);
            p.circle(12.0, 10.6, 1.3, Some(W), None);
        }
        "ship" => {
            p.fill(
                &[(2.5, 13.0), (21.5, 13.0), (18.5, 19.0), (5.5, 19.0)],
                accent,
            );
            p.rect(7.0, 8.0, 9.0, 5.0, Some(p.tint(60)), Some((1.2, ink)), 1.0);
            p.rect(10.0, 4.0, 2.5, 4.0, Some(red), None, 0.5);
            p.wave(2.0, 22.0, 21.5, 0.8, 1.1, SKY);
        }
        "explore" => {
            p.globe(10.0, 10.0, 7.5);
            p.cursor(12.5, 10.5, 0.85);
        }
        "zoom_full" => {
            p.globe(12.0, 12.0, 6.0);
            for (x, y, dx, dy) in [
                (3.0, 3.0, 1.0, 1.0),
                (21.0, 3.0, -1.0, 1.0),
                (3.0, 21.0, 1.0, -1.0),
                (21.0, 21.0, -1.0, -1.0),
            ] {
                p.line(&[(x, y + 4.0 * dy), (x, y), (x + 4.0 * dx, y)], 1.6, ink);
            }
        }
        "zoom_world" => p.globe(12.0, 12.0, 9.0),
        "zoom_in" | "zoom_out" => {
            p.magnifier(10.0, 10.0, 6.5);
            p.line(&[(7.0, 10.0), (13.0, 10.0)], 1.7, ink);
            if name == "zoom_in" {
                p.line(&[(10.0, 7.0), (10.0, 13.0)], 1.7, ink);
            }
        }
        "bookmark" => p.bookmark(6.0, 3.0, 12.0, 18.0),
        // Export and Import Bookmarks (#351): the export arrow of Export Map and Export Layer,
        // leaving the bookmark over its corner, or turned round, coming into it. A halo of paper
        // keeps the arrow off the bookmark's outline.
        // New and Update Bookmark (#351): the bookmark with a green badge on its corner, as New
        // wears its plus: a plus, or an arrow turning.
        "basemap" => {
            p.fill(
                &[(2.0, 6.0), (8.0, 3.5), (8.0, 18.0), (2.0, 20.5)],
                p.tint(80),
            );
            p.fill(
                &[(8.0, 3.5), (16.0, 6.0), (16.0, 20.5), (8.0, 18.0)],
                p.tint(150),
            );
            p.fill(
                &[(16.0, 6.0), (22.0, 3.5), (22.0, 18.0), (16.0, 20.5)],
                p.tint(80),
            );
            p.closed(
                &[
                    (2.0, 6.0),
                    (8.0, 3.5),
                    (16.0, 6.0),
                    (22.0, 3.5),
                    (22.0, 18.0),
                    (16.0, 20.5),
                    (8.0, 18.0),
                    (2.0, 20.5),
                ],
                1.4,
                ink,
            );
            p.line(&[(8.0, 3.5), (8.0, 18.0)], 1.1, ink);
            p.line(&[(16.0, 6.0), (16.0, 20.5)], 1.1, ink);
            p.line(
                &[
                    (4.0, 13.0),
                    (7.0, 11.0),
                    (11.0, 13.5),
                    (14.0, 10.0),
                    (19.0, 12.0),
                ],
                1.3,
                green,
            );
        }
        "add_data" => {
            p.layers(2.0, 5.0, 0.9);
            p.plus_badge(18.0, 17.5);
        }
        "web_data" => {
            p.globe(10.0, 10.0, 7.5);
            p.plus_badge(18.0, 17.5);
        }
        "clear_sel" => {
            p.dashed_rect(3.0, 3.0, 14.0, 12.0, ink);
            p.circle(17.5, 17.5, 5.0, Some(red), None);
            p.line(&[(15.5, 15.5), (19.5, 19.5)], 1.6, Color32::WHITE);
            p.line(&[(19.5, 15.5), (15.5, 19.5)], 1.6, Color32::WHITE);
        }
        // A virtual reality headset from the front: its strap, its body, its two lenses.
        "headset" => {
            p.line(
                &[(2.0, 9.0), (6.0, 5.0), (18.0, 5.0), (22.0, 9.0)],
                1.5,
                ink,
            );
            p.rect(
                2.0,
                8.0,
                20.0,
                10.5,
                Some(p.tint(60)),
                Some((1.3, ink)),
                3.5,
            );
            p.circle(8.0, 13.0, 2.6, Some(accent), None);
            p.circle(16.0, 13.0, 2.6, Some(accent), None);
        }
        "measure" => {
            p.fill(&[(2.0, 15.0), (15.0, 2.0), (22.0, 9.0), (9.0, 22.0)], amber);
            p.closed(
                &[(2.0, 15.0), (15.0, 2.0), (22.0, 9.0), (9.0, 22.0)],
                1.3,
                ink,
            );
            for i in 0..5 {
                let t = 3.5 + i as f32 * 2.6;
                let l = if i % 2 == 0 { 3.2 } else { 2.0 };
                p.line(
                    &[(2.0 + t, 15.0 - t), (2.0 + t + l * 0.7, 15.0 - t + l * 0.7)],
                    1.1,
                    ink,
                );
            }
        }
        "identify" => {
            p.circle(12.0, 12.0, 9.0, Some(accent), None);
            p.circle(12.0, 7.5, 1.4, Some(Color32::WHITE), None);
            p.line(&[(12.0, 10.5), (12.0, 17.0)], 2.2, Color32::WHITE);
        }
        "help" => {
            p.circle(12.0, 12.0, 9.0, Some(accent), None);
            p.text(12.0, 12.3, "?", 12.0, Color32::WHITE);
        }
        "label" => {
            p.fill(
                &[
                    (2.0, 7.0),
                    (17.0, 7.0),
                    (22.0, 12.0),
                    (17.0, 17.0),
                    (2.0, 17.0),
                ],
                p.tint(70),
            );
            p.closed(
                &[
                    (2.0, 7.0),
                    (17.0, 7.0),
                    (22.0, 12.0),
                    (17.0, 17.0),
                    (2.0, 17.0),
                ],
                1.3,
                ink,
            );
            p.text(10.0, 12.0, "Abc", 6.8, ink);
        }
        "map" => {
            p.fill(
                &[
                    (2.0, 5.0),
                    (8.0, 3.0),
                    (16.0, 5.0),
                    (22.0, 3.0),
                    (22.0, 19.0),
                    (16.0, 21.0),
                    (8.0, 19.0),
                    (2.0, 21.0),
                ],
                p.tint(50),
            );
            p.closed(
                &[
                    (2.0, 5.0),
                    (8.0, 3.0),
                    (16.0, 5.0),
                    (22.0, 3.0),
                    (22.0, 19.0),
                    (16.0, 21.0),
                    (8.0, 19.0),
                    (2.0, 21.0),
                ],
                1.3,
                ink,
            );
            p.line(&[(8.0, 3.0), (8.0, 19.0)], 1.0, ink);
            p.line(&[(16.0, 5.0), (16.0, 21.0)], 1.0, ink);
            p.polygon_shape(&[(10.0, 8.0), (14.0, 9.0), (13.0, 14.0), (9.5, 13.0)], 200);
            if name == "new_map" {
                p.plus_badge(19.0, 18.5);
            }
        }
        "tools" => {
            p.line(&[(4.0, 20.0), (13.0, 11.0)], 3.0, ink);
            p.circle(15.5, 8.5, 5.0, Some(accent), Some((1.3, ink)));
            p.circle(15.5, 8.5, 1.8, Some(Color32::WHITE), None);
            p.line(&[(15.0, 15.0), (20.0, 20.0)], 3.0, amber);
        }
        "assistant" => {
            // A speech bubble with a sparkle.
            p.rect(
                2.0,
                5.0,
                15.5,
                11.5,
                Some(p.tint(40)),
                Some((1.4, ink)),
                3.0,
            );
            p.fill(&[(5.5, 16.0), (10.0, 16.0), (5.5, 20.5)], ink);
            for x in [6.0, 9.75, 13.5] {
                p.circle(x, 10.75, 1.1, Some(ink), None);
            }
            p.fill(&[(19.0, 1.0), (20.2, 5.3), (19.0, 9.6), (17.8, 5.3)], p.acc);
            p.fill(&[(14.7, 5.3), (19.0, 4.1), (23.3, 5.3), (19.0, 6.5)], p.acc);
        }
        "history" => {
            p.circle(12.5, 12.0, 8.5, Some(p.tint(40)), Some((1.4, ink)));
            p.line(&[(12.5, 7.0), (12.5, 12.0), (16.0, 14.0)], 1.6, ink);
            p.fill(&[(1.5, 9.5), (6.0, 9.5), (3.5, 13.5)], ink);
        }
        "time_slider" => {
            // A clock over a slider track with its thumb.
            p.circle(12.0, 9.0, 7.0, Some(p.tint(40)), Some((1.4, ink)));
            p.line(&[(12.0, 5.0), (12.0, 9.0), (15.0, 10.5)], 1.5, ink);
            p.line(&[(2.0, 20.0), (22.0, 20.0)], 1.6, ink);
            p.rect(14.0, 17.5, 3.5, 5.0, Some(p.acc), None, 1.0);
        }
        "time_first" | "time_last" => {
            let flip = |x: f32| if name == "time_last" { 24.0 - x } else { x };
            p.line(&[(flip(6.0), 6.0), (flip(6.0), 18.0)], 2.0, ink);
            p.fill(
                &[(flip(18.0), 6.0), (flip(8.0), 12.0), (flip(18.0), 18.0)],
                ink,
            );
        }
        "time_prev" => p.fill(&[(17.0, 6.0), (7.0, 12.0), (17.0, 18.0)], ink),
        "time_next" => p.fill(&[(7.0, 6.0), (17.0, 12.0), (7.0, 18.0)], ink),
        "time_pause" => {
            p.rect(6.5, 5.0, 4.0, 14.0, Some(ink), None, 1.0);
            p.rect(13.5, 5.0, 4.0, 14.0, Some(ink), None, 1.0);
        }
        "stats" => {
            p.line(&[(3.0, 3.0), (3.0, 21.0), (21.0, 21.0)], 1.4, ink);
            for (i, h) in [8.0, 13.0, 6.0, 16.0].iter().enumerate() {
                let x = 5.5 + i as f32 * 4.0;
                p.rect(
                    x,
                    20.0 - h,
                    3.0,
                    *h,
                    Some(if i == 3 { accent } else { p.tint(120) }),
                    None,
                    0.5,
                );
            }
        }
        "count" => {
            p.polygon_shape(
                &[
                    (3.0, 6.0),
                    (14.0, 3.0),
                    (20.0, 12.0),
                    (11.0, 20.0),
                    (3.0, 16.0),
                ],
                50,
            );
            for (x, y) in [(7.0, 8.0), (11.0, 12.0), (8.0, 15.0), (14.0, 8.0)] {
                p.circle(x, y, 1.6, Some(ink), None);
            }
            p.circle(19.0, 19.0, 4.5, Some(accent), None);
            p.text(19.0, 19.2, "4", 6.5, Color32::WHITE);
        }
        "field" => {
            p.table(2.0, 4.0, 15.0, 16.0);
            p.plus_badge(19.0, 18.5);
        }
        "export" => {
            p.rect(
                2.0,
                4.0,
                16.0,
                14.0,
                Some(p.tint(60)),
                Some((1.3, ink)),
                1.0,
            );
            p.polygon_shape(
                &[
                    (4.0, 15.0),
                    (8.0, 9.0),
                    (11.0, 13.0),
                    (13.0, 11.0),
                    (16.0, 15.0),
                ],
                160,
            );
            p.line(&[(15.0, 20.0), (22.0, 13.0)], 1.8, green);
            p.line(&[(17.5, 13.0), (22.0, 13.0), (22.0, 17.5)], 1.8, green);
        }
        "symbology" => {
            p.circle(
                12.0,
                12.0,
                9.5,
                Some(Color32::from_gray(245)),
                Some((1.3, ink)),
            );
            for (x, y, c) in [
                (8.0, 8.0, red),
                (13.0, 6.5, amber),
                (17.0, 10.0, green),
                (16.0, 15.5, accent),
            ] {
                p.circle(x, y, 2.2, Some(c), None);
            }
            p.circle(9.0, 15.0, 2.6, Some(Color32::WHITE), Some((1.0, ink)));
        }
        "transparency" => {
            for i in 0..4 {
                for j in 0..4 {
                    if (i + j) % 2 == 0 {
                        p.rect(
                            3.0 + i as f32 * 4.5,
                            3.0 + j as f32 * 4.5,
                            4.5,
                            4.5,
                            Some(ink.gamma_multiply(0.35)),
                            None,
                            0.0,
                        );
                    }
                }
            }
            p.rect(
                3.0,
                3.0,
                18.0,
                18.0,
                Some(p.tint(110)),
                Some((1.3, ink)),
                1.0,
            );
        }
        "scale_range" => {
            p.globe(12.0, 9.0, 5.5);
            p.line(&[(3.0, 19.0), (21.0, 19.0)], 1.6, ink);
            p.rect(8.0, 17.0, 3.0, 4.0, Some(accent), None, 0.5);
            p.rect(14.0, 17.0, 3.0, 4.0, Some(accent), None, 0.5);
        }
        "save" => {
            p.rect(3.0, 3.0, 18.0, 18.0, Some(accent), Some((1.3, ink)), 2.0);
            p.rect(7.0, 3.0, 10.0, 6.0, Some(Color32::WHITE), None, 0.0);
            p.rect(6.0, 13.0, 12.0, 8.0, Some(Color32::WHITE), None, 0.5);
        }
        "save_as" => {
            paint(
                painter,
                Rect::from_min_size(r.min, r.size() * 0.85),
                "save",
                ink,
                accent,
            );
            p.line(&[(13.0, 21.0), (21.0, 13.0)], 2.2, amber);
        }
        "undo" | "redo" => {
            let d = if name == "undo" { 1.0 } else { -1.0 };
            let cx = 12.0;
            let pts: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let a = (-90.0 + 180.0 * i as f32 / 16.0f32).to_radians();
                    (cx + d * 6.5 * a.cos(), 13.0 + 6.0 * a.sin())
                })
                .collect();
            p.line(&pts, 1.8, ink);
            p.line(&[(cx, 19.0), (cx - d * 6.0, 19.0)], 1.8, ink);
            p.fill(
                &[
                    (cx - d * 1.0, 3.5),
                    (cx - d * 1.0, 10.5),
                    (cx - d * 5.5, 7.0),
                ],
                ink,
            );
        }
        "delete" => {
            p.rect(
                5.0,
                6.0,
                14.0,
                16.0,
                Some(p.tint(50)),
                Some((1.3, ink)),
                1.5,
            );
            p.line(&[(3.0, 6.0), (21.0, 6.0)], 1.6, ink);
            p.line(
                &[(9.0, 6.0), (9.0, 3.0), (15.0, 3.0), (15.0, 6.0)],
                1.3,
                ink,
            );
            for x in [9.5, 12.0, 14.5] {
                p.line(&[(x, 9.5), (x, 18.5)], 1.1, ink);
            }
        }
        "point_tool" => {
            p.circle(12.0, 12.0, 4.5, Some(accent), Some((1.5, Color32::WHITE)));
            p.circle(12.0, 12.0, 6.0, None, Some((1.0, ink)));
        }
        "vertices" => {
            // A shape with one vertex dragged out of place.
            p.line(&[(3.0, 19.0), (6.0, 6.0), (12.0, 11.0)], 1.4, ink);
            p.line(&[(12.0, 11.0), (21.0, 19.0), (3.0, 19.0)], 1.4, ink);
            p.line(&[(12.0, 11.0), (17.0, 3.0)], 1.0, accent);
            for (x, y) in [(3.0, 19.0), (6.0, 6.0), (21.0, 19.0), (12.0, 11.0)] {
                p.rect(
                    x - 1.6,
                    y - 1.6,
                    3.2,
                    3.2,
                    Some(Color32::WHITE),
                    Some((1.0, ink)),
                    0.0,
                );
            }
            p.rect(
                15.0,
                1.0,
                4.0,
                4.0,
                Some(accent),
                Some((1.0, Color32::WHITE)),
                0.0,
            );
        }
        "shape" => {
            // A closed outline with its area shaded: the ruler measuring a shape.
            p.polygon_shape(
                &[
                    (4.0, 18.0),
                    (6.0, 6.0),
                    (15.0, 3.0),
                    (21.0, 12.0),
                    (14.0, 20.0),
                ],
                60,
            );
            for (x, y) in [
                (4.0, 18.0),
                (6.0, 6.0),
                (15.0, 3.0),
                (21.0, 12.0),
                (14.0, 20.0),
            ] {
                p.rect(
                    x - 1.5,
                    y - 1.5,
                    3.0,
                    3.0,
                    Some(Color32::WHITE),
                    Some((1.0, ink)),
                    0.0,
                );
            }
        }
        "dark" => {
            p.circle(
                12.0,
                12.0,
                8.0,
                Some(Color32::from_rgb(0x3B, 0x44, 0x60)),
                None,
            );
            p.circle(
                15.5,
                9.0,
                6.5,
                Some(if ink.r() > 128 {
                    Color32::from_rgb(0x24, 0x29, 0x31)
                } else {
                    Color32::WHITE
                }),
                None,
            );
        }
        "graticule" => {
            p.circle(12.0, 12.0, 9.0, Some(p.tint(40)), Some((1.3, ink)));
            for y in [7.0, 12.0, 17.0] {
                p.line(&[(4.0, y), (20.0, y)], 0.9, ink);
            }
            for x in [7.0, 12.0, 17.0] {
                p.line(&[(x, 3.5), (x, 20.5)], 0.9, ink);
            }
        }
        "search" => p.magnifier(10.0, 10.0, 6.0),
        "command" => {
            p.rect(
                2.0,
                5.0,
                20.0,
                14.0,
                Some(p.tint(40)),
                Some((1.3, ink)),
                3.0,
            );
            p.magnifier(9.0, 11.0, 3.3);
            p.line(&[(15.0, 12.0), (19.0, 12.0)], 1.4, ink);
        }
        "pane" => {
            p.rect(2.0, 4.0, 20.0, 16.0, None, Some((1.3, ink)), 1.5);
            p.rect(
                2.0,
                4.0,
                7.0,
                16.0,
                Some(p.tint(110)),
                Some((1.3, ink)),
                1.5,
            );
        }
        "eye" => {
            p.arc(12.0, 18.0, 10.0, 210.0, 330.0, 1.5, ink);
            p.arc(12.0, 6.0, 10.0, 30.0, 150.0, 1.5, ink);
            p.circle(12.0, 12.0, 3.0, Some(accent), None);
        }
        // Someone walking: head, body, a leg and an arm each way.
        "walk" => {
            p.circle(13.0, 4.2, 2.3, Some(accent), None);
            p.line(&[(12.6, 8.2), (11.4, 14.0)], 2.6, ink);
            p.line(&[(11.4, 14.0), (14.6, 17.0), (15.6, 21.5)], 1.9, ink);
            p.line(&[(11.4, 14.0), (9.6, 18.0), (6.6, 21.3)], 1.9, ink);
            p.line(&[(12.6, 8.4), (15.4, 11.4), (18.2, 12.4)], 1.6, ink);
            p.line(&[(12.2, 8.4), (8.6, 10.2), (7.4, 13.4)], 1.6, ink);
        }
        "close" => {
            p.line(&[(6.0, 6.0), (18.0, 18.0)], 1.8, ink);
            p.line(&[(18.0, 6.0), (6.0, 18.0)], 1.8, ink);
        }
        "chevron_right" => p.line(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)], 1.8, ink),
        "chevron_left" => p.line(&[(15.0, 6.0), (9.0, 12.0), (15.0, 18.0)], 1.8, ink),
        "chevron_down" => p.line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)], 1.8, ink),
        "globe_lang" => {
            p.globe(9.5, 9.5, 7.0);
            p.rect(11.5, 11.5, 11.0, 11.0, Some(accent), None, 2.5);
            p.text(17.0, 17.2, "A", 7.5, Color32::WHITE);
        }
        "run" => p.fill(&[(7.0, 4.0), (20.0, 12.0), (7.0, 20.0)], green),
        "up" => p.line(&[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)], 1.8, ink),
        "down" => p.line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)], 1.8, ink),
        "point_layer" => p.circle(12.0, 12.0, 5.0, Some(accent), Some((1.2, ink))),
        // A lit globe with an orbit: the 3D view.
        "globe_view" => {
            p.circle(11.0, 12.0, 8.0, Some(teal.gamma_multiply(0.85)), None);
            p.circle(9.0, 9.5, 4.0, Some(Color32::from_white_alpha(70)), None);
            p.globe(11.0, 12.0, 8.0);
            let orbit: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let a = (i as f32 * 15.0).to_radians();
                    (11.0 + 11.5 * a.cos(), 12.0 + 3.6 * a.sin() - 2.0 * a.cos())
                })
                .collect();
            p.line(&orbit, 1.3, amber);
        }
        // A ringed planet: the celestial body switcher.
        "planet" => {
            let ring = |a0: f32, a1: f32| -> Vec<(f32, f32)> {
                (0..=16)
                    .map(|i| {
                        let a = (a0 + (a1 - a0) * i as f32 / 16.0).to_radians();
                        (12.0 + 10.5 * a.cos(), 12.5 + 3.4 * a.sin() - 2.6 * a.cos())
                    })
                    .collect()
            };
            // The ring's far half behind the planet, its near half in front.
            p.line(&ring(180.0, 360.0), 1.3, ink);
            p.circle(
                12.0,
                12.0,
                6.5,
                Some(amber.gamma_multiply(0.9)),
                Some((1.3, ink)),
            );
            p.circle(10.0, 9.8, 2.2, Some(Color32::from_white_alpha(80)), None);
            p.line(&ring(0.0, 180.0), 1.3, ink);
        }
        // The Sun with a planet on its way round it.
        "orbit" => {
            let ring: Vec<(f32, f32)> = (0..=40)
                .map(|i| {
                    let angle = (i as f32 * 9.0).to_radians();
                    (12.0 + 10.0 * angle.cos(), 12.0 + 5.6 * angle.sin())
                })
                .collect();
            p.line(&ring, 1.2, ink);
            p.circle(12.0, 12.0, 3.4, Some(amber), None);
            p.circle(19.1, 8.1, 2.3, Some(teal), Some((1.0, ink)));
        }
        // A lump of rock with two craters.
        "asteroid" => {
            let rock = [
                (4.0, 13.0),
                (5.5, 7.5),
                (10.0, 4.5),
                (15.5, 5.0),
                (20.0, 9.0),
                (19.5, 14.0),
                (15.5, 18.5),
                (9.0, 19.0),
            ];
            p.fill(&rock, ink.gamma_multiply(0.3));
            p.closed(&rock, 1.3, ink);
            p.circle(10.0, 10.5, 2.0, None, Some((1.1, ink)));
            p.circle(14.5, 14.0, 1.4, None, Some((1.1, ink)));
        }
        // A head with its tail blown to the upper right.
        "comet" => {
            for (from, to) in [
                ((9.5, 10.5), (17.0, 3.0)),
                ((11.0, 12.0), (21.0, 5.5)),
                ((12.5, 14.0), (20.0, 10.5)),
            ] {
                p.line(&[from, to], 1.3, teal);
            }
            p.circle(
                7.5,
                16.0,
                4.2,
                Some(teal.gamma_multiply(0.45)),
                Some((1.3, ink)),
            );
        }
        // Stars joined by lines.
        "constellation" => {
            let stars = [
                (4.0, 6.0),
                (9.5, 9.0),
                (13.0, 14.5),
                (20.0, 12.5),
                (18.0, 20.0),
            ];
            p.line(&stars[..4], 1.1, ink);
            p.line(&[stars[2], stars[4]], 1.1, ink);
            for (x, y) in stars {
                p.circle(x, y, 1.9, Some(amber), None);
            }
        }
        // A star under the line of the ground.
        "below" => {
            p.line(&[(2.5, 10.0), (21.5, 10.0)], 1.5, ink);
            p.line(&[(12.0, 3.0), (12.0, 6.5)], 1.2, ink);
            for (x, y, r) in [(6.0, 14.5, 1.4), (13.0, 17.5, 2.0), (19.0, 14.0, 1.2)] {
                p.circle(x, y, r, Some(amber), None);
            }
        }
        // A floe between two waves.
        "ice" => {
            let top = [(3.0, 11.0), (8.0, 5.0), (14.0, 6.5), (20.5, 11.0)];
            let foot = [(20.5, 11.0), (17.0, 14.5), (7.0, 14.5), (3.0, 11.0)];
            let whole: Vec<(f32, f32)> = top.into_iter().chain(foot).collect();
            p.fill(&whole, teal.gamma_multiply(0.35));
            p.line(&top, 1.3, ink);
            p.line(&foot, 1.3, ink);
            p.line(&[(3.0, 11.0), (10.5, 11.0), (14.0, 6.5)], 1.0, ink);
            for y in [18.0, 21.0] {
                p.line(
                    &[
                        (3.0, y),
                        (7.5, y - 1.2),
                        (12.0, y),
                        (16.5, y - 1.2),
                        (21.0, y),
                    ],
                    1.2,
                    teal,
                );
            }
        }
        // A grid of cells shaded low to high.
        "raster_layer" => {
            for (i, a) in [40u8, 90, 150, 70, 130, 200, 110, 180, 240]
                .into_iter()
                .enumerate()
            {
                let (x, y) = (4.0 + (i % 3) as f32 * 5.4, 4.0 + (i / 3) as f32 * 5.4);
                p.rect(
                    x,
                    y,
                    5.4,
                    5.4,
                    Some(teal.gamma_multiply(a as f32 / 255.0)),
                    None,
                    0.0,
                );
            }
            p.rect(4.0, 4.0, 16.2, 16.2, None, Some((1.2, ink)), 1.0);
        }
        // A smooth ramp.
        // A lit and a shaded mountain face.
        // A histogram with a view window.
        "copy" => {
            p.page(3.0, 3.0, 11.0, 14.0);
            p.page(9.0, 7.0, 11.0, 14.0);
            p.rect(11.5, 12.0, 6.0, 1.2, Some(accent), None, 0.5);
            p.rect(11.5, 15.0, 6.0, 1.2, Some(accent), None, 0.5);
        }
        "label_properties" => {
            // The label with a gear at its lower right: its settings (the Labeling pane).
            paint(painter, r, "label", ink, accent);
            // At the corner, clear of the text: the teeth are turned so that a gap, not a tooth,
            // faces the "c", and only the body reaches towards it.
            let (cx, cy) = (18.8, 18.8);
            for i in 0..8 {
                let a = (i as f32 * 45.0 + 22.5).to_radians();
                p.line(
                    &[
                        (cx + 3.0 * a.cos(), cy + 3.0 * a.sin()),
                        (cx + 5.0 * a.cos(), cy + 5.0 * a.sin()),
                    ],
                    1.9,
                    ink,
                );
            }
            p.circle(cx, cy, 3.6, Some(accent), Some((1.0, ink)));
            p.circle(cx, cy, 1.25, Some(Color32::WHITE), None);
        }
        // A gradient bar over its tick marks.
        // ── GlobeCraft: globe, live layers and application icons ──
        "tour" => {
            // A film frame with sprocket holes and a play triangle (chosen by Julien, 2026-12-02).
            p.rect(
                3.0,
                5.0,
                18.0,
                14.0,
                Some(p.tint(40)),
                Some((1.3, ink)),
                2.0,
            );
            for x in [5.5, 9.5, 13.5, 17.5] {
                p.rect(x - 0.9, 6.3, 1.8, 1.6, Some(ink), None, 0.3);
                p.rect(x - 0.9, 16.1, 1.8, 1.6, Some(ink), None, 0.3);
            }
            p.fill(&[(10.0, 9.0), (15.5, 12.0), (10.0, 15.0)], green);
        }
        "top_down" => {
            // Straight down (Julien, 2026-12-02: "just arrow down").
            p.line(&[(12.0, 3.0), (12.0, 13.5)], 3.2, accent);
            p.fill(&[(4.5, 12.0), (19.5, 12.0), (12.0, 21.0)], accent);
        }
        "fly" => {
            // A globe and a flight arc ending in an arrowhead.
            p.globe(9.0, 15.0, 6.5);
            p.arc(13.0, 15.0, 9.0, 200.0, 315.0, 1.6, accent);
            p.fill(&[(19.8, 6.0), (20.6, 10.6), (16.6, 8.8)], accent);
        }
        "compass" => {
            p.circle(12.0, 12.0, 9.5, Some(p.tint(30)), Some((1.3, ink)));
            p.fill(&[(12.0, 4.0), (14.5, 12.0), (9.5, 12.0)], red);
            p.fill(&[(12.0, 20.0), (14.5, 12.0), (9.5, 12.0)], ink);
        }
        "pin" => {
            p.pin_shape(12.0, 2.0, 6.5, Some(red), None);
            p.circle(12.0, 8.5, 2.4, Some(W), None);
        }
        "clear_all" => {
            p.rect(
                5.0,
                7.0,
                14.0,
                14.0,
                Some(p.tint(30)),
                Some((1.3, ink)),
                2.0,
            );
            p.line(&[(3.5, 7.0), (20.5, 7.0)], 1.6, ink);
            p.line(
                &[(9.5, 7.0), (10.0, 4.0), (14.0, 4.0), (14.5, 7.0)],
                1.3,
                ink,
            );
            for x in [9.5, 12.0, 14.5] {
                p.line(&[(x, 10.0), (x, 18.0)], 1.2, red);
            }
        }
        "minimize" => {
            p.rect(
                3.0,
                4.0,
                18.0,
                16.0,
                Some(p.tint(25)),
                Some((1.3, ink)),
                2.0,
            );
            p.line(&[(7.0, 16.0), (17.0, 16.0)], 2.0, accent);
        }
        "keyboard" => {
            p.rect(
                2.5,
                6.0,
                19.0,
                12.0,
                Some(p.tint(30)),
                Some((1.3, ink)),
                2.0,
            );
            for row in 0..2 {
                for col in 0..5 {
                    p.rect(
                        4.5 + col as f32 * 3.1,
                        8.0 + row as f32 * 3.0,
                        2.0,
                        1.8,
                        Some(ink),
                        None,
                        0.3,
                    );
                }
            }
            p.line(&[(7.5, 15.5), (16.5, 15.5)], 1.5, ink);
        }
        "bug" => {
            p.circle(12.0, 13.5, 6.0, Some(p.tint(60)), Some((1.3, ink)));
            p.circle(12.0, 6.5, 2.6, Some(ink), None);
            p.line(&[(12.0, 8.0), (12.0, 19.5)], 1.1, ink);
            for (y, d) in [(11.0, 4.0), (14.0, 4.5), (17.0, 4.0)] {
                p.line(&[(6.0, y), (6.0 - d * 0.6, y - 1.0)], 1.2, ink);
                p.line(&[(18.0, y), (18.0 + d * 0.6, y - 1.0)], 1.2, ink);
            }
        }
        "camera" => {
            p.rect(
                2.5,
                7.0,
                19.0,
                13.0,
                Some(p.tint(35)),
                Some((1.3, ink)),
                2.5,
            );
            p.fill(&[(8.0, 7.0), (9.5, 4.0), (14.5, 4.0), (16.0, 7.0)], ink);
            p.circle(12.0, 13.5, 4.2, Some(accent), Some((1.3, ink)));
            p.circle(18.5, 9.5, 0.9, Some(amber), None);
        }
        "terrain" => {
            p.fill(
                &[(2.0, 20.0), (9.0, 7.0), (16.0, 20.0)],
                ink.gamma_multiply(0.75),
            );
            p.fill(&[(9.0, 20.0), (15.5, 10.0), (22.0, 20.0)], accent);
            p.fill(&[(9.0, 7.0), (10.9, 10.5), (7.1, 10.5)], Color32::WHITE);
            p.line(&[(2.0, 20.0), (22.0, 20.0)], 1.3, ink);
        }
        "borders_states" => {
            p.polygon_shape(
                &[
                    (3.0, 6.0),
                    (11.0, 3.0),
                    (20.0, 6.0),
                    (21.0, 17.0),
                    (12.0, 21.0),
                    (4.0, 17.0),
                ],
                40,
            );
            let w = 1.6;
            p.line(&[(11.0, 3.0), (12.5, 11.0), (21.0, 12.0)], w, red);
            p.line(&[(12.5, 11.0), (8.0, 19.5)], w, red);
        }
        "stars" => {
            let star = |cx: f32, cy: f32, r: f32| {
                let pts: Vec<(f32, f32)> = (0..8)
                    .map(|i| {
                        let a = (i as f32 * 45.0 - 90.0).to_radians();
                        let rr = if i % 2 == 0 { r } else { r * 0.35 };
                        (cx + rr * a.cos(), cy + rr * a.sin())
                    })
                    .collect();
                for k in 0..4 {
                    p.fill(
                        &[
                            (cx, cy),
                            pts[2 * k],
                            pts[(2 * k + 1) % 8],
                            pts[(2 * k + 2) % 8],
                        ],
                        amber,
                    );
                }
            };
            star(8.0, 9.0, 6.0);
            star(17.0, 16.0, 4.0);
            p.circle(18.0, 5.0, 1.0, Some(ink), None);
            p.circle(5.0, 19.0, 1.0, Some(ink), None);
        }
        "thermometer" => {
            // A thermometer: its tube and bulb, red up to the middle, with a scale.
            let tube = [(10.0, 15.0), (10.0, 4.5), (14.0, 4.5), (14.0, 15.0)];
            p.line(&tube, 1.4, ink);
            p.line(&[(10.0, 4.5), (12.0, 2.5), (14.0, 4.5)], 1.4, ink);
            p.circle(12.0, 18.0, 4.0, Some(red), Some((1.4, ink)));
            p.line(&[(12.0, 9.0), (12.0, 16.0)], 2.2, red);
            for y in [6.0, 9.0, 12.0] {
                p.line(&[(15.5, y), (18.0, y)], 1.1, ink);
            }
        }
        "rain" => {
            // A cloud with rain falling from it.
            p.cloud_shape(
                12.0,
                8.2,
                1.15,
                Some(Color32::from_gray(225)),
                Some((1.2, ink)),
            );
            for (x, y) in [(7.0, 16.5), (11.5, 17.5), (16.0, 16.5)] {
                p.line(&[(x + 1.0, y), (x - 0.8, y + 4.0)], 1.8, SKY);
            }
        }
        "barometer" => {
            // A barometer: its dial with a scale over the top and the needle.
            p.circle(12.0, 12.5, 9.5, None, Some((1.5, ink)));
            for step in 0..=8 {
                let angle = (210.0 - 30.0 * step as f32).to_radians();
                let (sin, cos) = angle.sin_cos();
                let (inner, outer) = if step % 2 == 0 {
                    (6.0, 8.3)
                } else {
                    (7.0, 8.3)
                };
                p.line(
                    &[
                        (12.0 + cos * inner, 12.5 - sin * inner),
                        (12.0 + cos * outer, 12.5 - sin * outer),
                    ],
                    1.1,
                    ink,
                );
            }
            p.line(&[(12.0, 12.5), (16.6, 7.6)], 1.8, red);
            p.circle(12.0, 12.5, 1.6, Some(ink), None);
        }
        "earthquake" => {
            // A seismograph's trace: quiet, then a jolt.
            p.line(
                &[
                    (2.0, 12.0),
                    (6.0, 12.0),
                    (7.5, 9.0),
                    (9.0, 15.0),
                    (10.5, 4.5),
                    (12.5, 19.5),
                    (14.0, 7.5),
                    (15.5, 14.5),
                    (17.0, 10.5),
                    (18.0, 12.0),
                    (22.0, 12.0),
                ],
                1.6,
                red,
            );
        }
        "fire" => {
            // A flame with a tall middle tongue and a lower one each side, round
            // below, and a bright core.
            let outer = [
                (12.0, 22.5),
                (8.2, 21.6),
                (5.6, 18.8),
                (5.2, 15.0),
                (6.4, 11.2),
                (8.4, 8.6),
                (9.0, 12.0),
                (10.6, 8.6),
                (11.6, 5.4),
                (12.6, 1.8),
                (15.0, 5.2),
                (16.6, 9.4),
                (17.4, 11.6),
                (18.6, 9.6),
                (19.2, 13.4),
                (18.8, 17.6),
                (16.8, 20.8),
            ];
            let core = [
                (12.0, 21.6),
                (9.8, 20.8),
                (8.6, 18.6),
                (8.8, 15.8),
                (10.2, 13.2),
                (11.0, 15.0),
                (12.4, 11.0),
                (13.4, 8.4),
                (15.0, 12.2),
                (15.8, 15.8),
                (15.2, 19.0),
                (13.8, 21.0),
            ];
            p.fan((12.0, 16.5), &outer, red);
            p.fan((12.0, 17.5), &core, amber);
        }
        "alert" => {
            // A warning triangle with an exclamation mark.
            p.fill(&[(12.0, 3.0), (22.0, 20.5), (2.0, 20.5)], amber);
            p.line(
                &[(12.0, 3.0), (22.0, 20.5), (2.0, 20.5), (12.0, 3.0)],
                1.2,
                ink,
            );
            p.line(&[(12.0, 8.5), (12.0, 14.5)], 2.0, ink);
            p.circle(12.0, 17.5, 1.2, Some(ink), None);
        }
        "radar" => {
            p.circle(
                12.0,
                12.0,
                9.5,
                Some(green.gamma_multiply(0.15)),
                Some((1.3, ink)),
            );
            p.circle(12.0, 12.0, 5.5, None, Some((1.0, green)));
            p.fill(
                &[(12.0, 12.0), (12.0, 2.5), (19.0, 5.5)],
                green.gamma_multiply(0.6),
            );
            p.line(&[(12.0, 12.0), (19.0, 5.5)], 1.5, green);
            p.circle(15.5, 15.0, 1.4, Some(green), None);
        }
        "time_zones" => {
            // A globe cut into zones by meridians, with a clock face over it.
            p.circle(10.0, 12.0, 8.5, Some(p.tint(50)), Some((1.3, ink)));
            for x in [5.5, 10.0, 14.5] {
                p.line(&[(x, 4.0), (x, 20.0)], 1.0, ink.gamma_multiply(0.7));
            }
            p.circle(17.0, 17.0, 5.5, Some(p.paper()), Some((1.3, ink)));
            p.line(&[(17.0, 13.8), (17.0, 17.0), (19.4, 18.3)], 1.3, accent);
        }
        "aurora" => {
            // A curtain of light, bright along its folded hem, fading upward, over hills.
            let xs: Vec<f32> = (0..=40).map(|i| 2.5 + i as f32 * 0.475).collect();
            let hem: Vec<(f32, f32)> = xs
                .iter()
                .map(|&x| (x, 14.0 + (x * 0.55).sin() * 1.5))
                .collect();
            let top: Vec<(f32, f32)> = hem
                .iter()
                .map(|&(x, y)| (x, y - 6.5 - (x * 0.8).sin().abs() * 3.5))
                .collect();
            p.band(&hem, &top, green, Color32::TRANSPARENT);
            p.line(&hem, 1.4, green);
            p.fill(
                &[
                    (2.0, 21.0),
                    (2.0, 18.0),
                    (7.0, 16.0),
                    (12.0, 18.5),
                    (12.0, 21.0),
                ],
                ink,
            );
            p.fill(
                &[
                    (10.0, 21.0),
                    (10.0, 18.5),
                    (16.0, 16.5),
                    (22.0, 18.5),
                    (22.0, 21.0),
                ],
                ink,
            );
        }
        "park" => {
            p.circle(12.0, 9.0, 6.5, Some(green), None);
            p.rect(
                11.0,
                14.0,
                2.0,
                7.5,
                Some(ink.gamma_multiply(0.7)),
                None,
                0.5,
            );
            p.line(&[(4.0, 21.5), (20.0, 21.5)], 1.2, green);
        }
        "railway" => {
            // Two rails on sleepers, running into the distance.
            for (y, half) in [(4.0, 3.0), (8.5, 4.2), (13.0, 5.4), (17.5, 6.6)] {
                p.line(
                    &[(12.0 - half - 1.5, y), (12.0 + half + 1.5, y)],
                    1.6,
                    amber,
                );
            }
            p.line(&[(9.5, 2.0), (4.5, 21.5)], 1.6, ink);
            p.line(&[(14.5, 2.0), (19.5, 21.5)], 1.6, ink);
        }
        "ferry" => {
            p.fill(
                &[(4.0, 12.0), (20.0, 12.0), (17.5, 17.0), (6.5, 17.0)],
                accent,
            );
            p.rect(8.0, 8.0, 8.0, 4.0, Some(p.tint(60)), Some((1.2, ink)), 1.0);
            for x in [3.0, 8.0, 13.0, 18.0] {
                p.line(&[(x, 20.5), (x + 3.0, 20.5)], 1.4, teal);
            }
        }
        "airport" => {
            // A runway with its centre line, and a plane taking off over it.
            p.fill(
                &[(9.5, 22.0), (14.5, 22.0), (13.2, 12.0), (10.8, 12.0)],
                ink.gamma_multiply(0.7),
            );
            p.line(&[(12.0, 20.5), (12.0, 18.5)], 1.0, p.paper());
            p.line(&[(12.0, 16.5), (12.0, 14.5)], 1.0, p.paper());
            p.fill(
                &[
                    (12.0, 1.5),
                    (13.0, 4.0),
                    (13.0, 9.5),
                    (12.0, 11.0),
                    (11.0, 9.5),
                    (11.0, 4.0),
                ],
                accent,
            );
            p.fill(&[(11.0, 5.5), (6.0, 8.5), (6.0, 9.5), (11.0, 8.0)], accent);
            p.fill(
                &[(13.0, 5.5), (18.0, 8.5), (18.0, 9.5), (13.0, 8.0)],
                accent,
            );
        }
        "road" => {
            p.fill(
                &[(8.0, 2.0), (16.0, 2.0), (21.0, 22.0), (3.0, 22.0)],
                ink.gamma_multiply(0.75),
            );
            for (y0, y1) in [(3.5, 6.5), (9.5, 13.0), (16.0, 20.5)] {
                p.line(&[(12.0, y0), (12.0, y1)], 1.6, amber);
            }
        }
        "building" => {
            // A low block and a tower beside it, its windows lit.
            p.fill(
                &[(3.0, 11.0), (10.0, 11.0), (10.0, 22.0), (3.0, 22.0)],
                ink.gamma_multiply(0.6),
            );
            p.fill(
                &[(11.0, 3.0), (21.0, 3.0), (21.0, 22.0), (11.0, 22.0)],
                ink.gamma_multiply(0.85),
            );
            for y in [5.5, 9.5, 13.5, 17.5] {
                for x in [13.0, 17.0] {
                    p.rect(x, y, 2.0, 2.0, Some(amber), None, 0.0);
                }
            }
        }
        "traffic" => {
            p.rect(
                7.5,
                2.0,
                9.0,
                20.0,
                Some(ink.gamma_multiply(0.85)),
                None,
                3.0,
            );
            p.circle(12.0, 6.5, 2.4, Some(red), None);
            p.circle(12.0, 12.0, 2.4, Some(amber), None);
            p.circle(12.0, 17.5, 2.4, Some(green), None);
        }
        "ruler_units" => {
            p.rect(
                2.5,
                8.0,
                19.0,
                8.0,
                Some(amber.gamma_multiply(0.5)),
                Some((1.3, ink)),
                1.0,
            );
            for k in 1..6 {
                let x = 2.5 + k as f32 * 19.0 / 6.0;
                let len = if k % 2 == 0 { 4.0 } else { 2.5 };
                p.line(&[(x, 8.0), (x, 8.0 + len)], 1.1, ink);
            }
        }
        "moon" => {
            p.circle(
                12.0,
                12.0,
                9.0,
                Some(Color32::from_gray(205)),
                Some((1.2, ink)),
            );
            p.circle(9.0, 9.0, 2.0, Some(Color32::from_gray(160)), None);
            p.circle(15.0, 14.0, 2.6, Some(Color32::from_gray(165)), None);
            p.circle(10.0, 16.0, 1.3, Some(Color32::from_gray(160)), None);
        }
        "earth" => {
            p.circle(12.0, 12.0, 9.0, Some(accent), Some((1.2, ink)));
            p.fill(
                &[
                    (7.0, 6.0),
                    (12.0, 5.0),
                    (13.0, 9.0),
                    (9.0, 12.0),
                    (6.0, 10.0),
                ],
                green,
            );
            p.fill(
                &[(13.0, 13.0), (18.0, 12.0), (19.0, 16.0), (15.0, 19.0)],
                green,
            );
        }
        _ if worlds::paint(&p, name) => {}
        _ => {
            p.rect(
                4.0,
                4.0,
                16.0,
                16.0,
                Some(p.tint(60)),
                Some((1.2, ink)),
                3.0,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    /// Monochrome keeps greys (ink, outlines) and alpha; saturated hues take its colour.
    #[test]
    fn mono_maps_hues_to_its_colour() {
        let ctx = eframe::egui::Context::default();
        let painter = eframe::egui::Painter::new(
            ctx,
            eframe::egui::LayerId::background(),
            eframe::egui::Rect::EVERYTHING,
        );
        let acc = eframe::egui::Color32::from_rgb(0x25, 0x63, 0xEB);
        let mono = eframe::egui::Color32::from_rgb(0x0A, 0x84, 0xFF);
        let p = super::P {
            p: &painter,
            r: eframe::egui::Rect::EVERYTHING,
            ink: eframe::egui::Color32::GRAY,
            acc,
            mono: Some(mono),
        };
        let grey = eframe::egui::Color32::from_rgb(0x5F, 0x6B, 0x7A);
        assert_eq!(p.c(grey), grey);
        assert_eq!(p.c(acc), mono);
        let red = eframe::egui::Color32::from_rgba_unmultiplied(0xD1, 0x3C, 0x3C, 128);
        assert_eq!(
            p.c(red),
            eframe::egui::Color32::from_rgba_unmultiplied(0x0A, 0x84, 0xFF, 128)
        );
        assert_eq!(super::P { mono: None, ..p }.c(red), red);
    }

    /// Every icon the interface names draws something other than the fallback square.
    #[test]
    fn named_icons_exist() {
        let source = include_str!("icons.rs");
        let mut names: Vec<&str> = globecraft_core::commands::COMMANDS
            .iter()
            .map(|c| c.icon)
            .collect();
        names.extend(
            globecraft_core::layers::MapLayer::ALL
                .iter()
                .map(|l| l.icon()),
        );
        for name in names {
            assert!(
                source.contains(&format!("\"{name}\"")),
                "icon {name} has no drawing"
            );
        }
    }
}
