//! Draws the night sky: its air, stars, galaxies and nebulae, discs, satellites, the
//! constellations, the land before them, and names where there is room.
use super::SkyMode;
use super::draw::{SHADE, glow, light, net, outline, picture, rgb, star, tint, towards};
use super::facts::{long_arcmin, radius_arcmin};
use super::names::{InSky, MOON, SUN, object_rank};
use super::reckon::{DrawnBody, DrawnStar, Reckoner, Sky};
use eframe::egui::{
    self, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, TextureId, pos2, vec2,
};
use globecraft_core::language::Lang;
use globecraft_data::deep_sky::{DeepObject, OBJECTS, ObjectKind};
use globecraft_render::close_up::MoonStands;
use globecraft_render::horizon::{LAND_STEPS, Land};
use globecraft_render::night_sky::Direction;
use globecraft_render::sky_view::{SkyView, turned, vector};

/// What is picked, its ring and its pass.
pub(super) const PICKED: Color32 = Color32::from_rgb(0xFF, 0xC2, 0x4B);
/// Satellites and objects are told from stars by their colours.
pub(super) const CRAFT: Color32 = Color32::from_rgb(0xA6, 0xF2, 0xD4);
pub(super) const WANDERER: Color32 = Color32::from_rgb(0xFF, 0xD3, 0xA1);
/// A comet's gas is green.
const COMET_LIGHT: [u8; 3] = [0xB8, 0xF0, 0xDC];
pub(super) const OBJECT: Color32 = Color32::from_rgb(0xCF, 0xC2, 0xF2);
const FIGURE: Color32 = Color32::from_rgb(0xBF, 0xD4, 0xE4);
pub(super) const NAME: Color32 = Color32::from_rgb(0xF1, 0xF3, 0xF5);
const OBJECT_LIGHT: [u8; 3] = [0xE9, 0xEA, 0xE4];
/// The light of the bodies while they are dots, in the order of `BODIES`.
const BODY_LIGHT: [Color32; 9] = [
    Color32::from_rgb(0xFF, 0xF4, 0xD6),
    Color32::from_rgb(0xE9, 0xED, 0xF0),
    Color32::from_rgb(0xE3, 0xD9, 0xCC),
    Color32::from_rgb(0xFF, 0xF8, 0xE4),
    Color32::from_rgb(0xFF, 0xB4, 0x87),
    Color32::from_rgb(0xFF, 0xEB, 0xCB),
    Color32::from_rgb(0xF7, 0xDF, 0xA8),
    Color32::from_rgb(0xC4, 0xED, 0xF4),
    Color32::from_rgb(0x9E, 0xC4, 0xFF),
];
/// Io is yellow; the others are ice and rock.
const MOON_LIGHT: [Color32; 4] = [
    Color32::from_rgb(0xF6, 0xE7, 0xA6),
    Color32::from_rgb(0xED, 0xE6, 0xD8),
    Color32::from_rgb(0xD8, 0xCF, 0xC2),
    Color32::from_rgb(0xBD, 0xB4, 0xA8),
];
const PALE: Color32 = Color32::from_rgb(0xE3, 0xE1, 0xDC);
/// A degree this wide, points, leaves no room for shades of the sky.
const FLAT_FROM: f64 = 400.0;
/// The sky and the ground are laid on nets of so many cells.
const NET_ACROSS: usize = 72;
const NET_DOWN: usize = 24;
/// The sky's picture reaches this far under the horizon (`AIR_HEIGHTS`).
const LOWEST_DEG: f32 = -2.0;
/// The land's edge is drawn finely down to here.
const LAND_FOOT_DEG: f32 = -4.0;
/// An object's picture begins to show when it is this long, points, and shows whole so
/// much further.
const PICTURE_FROM: f32 = 26.0;
const PICTURE_GROWS: f32 = 60.0;
/// An object's light fades out this share of its length from its middle.
const GLOW: f32 = 0.42;
/// Jupiter's moons get this far from it.
const MOONS_REACH_ARCMIN: f64 = 5.0;

/// What was drawn where; the higher its weight, the easier it is clicked.
pub(super) struct Drawn {
    what: InSky,
    at: Pos2,
    weight: f32,
}

#[derive(Default)]
pub(super) struct SkyPainter {
    pub height: f32,
    drawn: Vec<Drawn>,
    /// Large things, clicked anywhere where nothing else is.
    areas: Vec<Drawn>,
    /// Where names stand already.
    taken: Vec<Rect>,
    /// The planets' moons drawn: which, where, how large.
    pub moons: Vec<(usize, Pos2, f32)>,
}

impl SkyPainter {
    /// What a click at `at` means.
    pub(super) fn at(&self, at: Pos2, reach: f32) -> Option<InSky> {
        let near = |one: &Drawn| one.at.distance(at) - one.weight;
        let nearest = self.drawn.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
        let over = self
            .areas
            .iter()
            .filter(|one| one.at.distance(at) < one.weight);
        nearest
            .filter(|one| near(one) < reach)
            .or_else(|| over.min_by(|a, b| a.weight.total_cmp(&b.weight)))
            .map(|one| one.what.clone())
    }

    pub(super) fn note(&mut self, what: InSky, at: Pos2, weight: f32) {
        self.drawn.push(Drawn { what, at, weight });
    }

    /// Writes a name if nothing stands there yet: right of `at`, or on it.
    pub(super) fn write(
        &mut self,
        painter: &Painter,
        words: &str,
        at: Pos2,
        (size, colour): (f32, Color32),
        centred: bool,
    ) -> Option<Rect> {
        let font = crate::app::fonts::map_font(painter.ctx(), size);
        let galley = painter.layout_no_wrap(words.to_owned(), font.clone(), colour);
        let anchor = if centred {
            Align2::CENTER_CENTER
        } else {
            Align2::LEFT_CENTER
        };
        let place = anchor.anchor_size(at, galley.size());
        if !painter.clip_rect().intersects(place)
            || self.taken.iter().any(|taken| taken.intersects(place))
        {
            return None;
        }
        self.taken.push(place);
        let shade = painter.layout_no_wrap(words.to_owned(), font, SHADE);
        for (x, y) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
            painter.galley(place.min + vec2(x, y), shade.clone(), SHADE);
        }
        painter.galley(place.min, galley, colour);
        Some(place)
    }
}

/// A small comet, for the legend.
pub(super) fn comet_sign(painter: &Painter, at: Pos2) {
    let light = super::draw::light(COMET_LIGHT, 0.7);
    let mut tail = egui::epaint::Mesh::default();
    tail.colored_vertex(at, light);
    tail.colored_vertex(at + vec2(14.0, -11.0), Color32::TRANSPARENT);
    tail.colored_vertex(at + vec2(16.0, -5.0), Color32::TRANSPARENT);
    tail.add_triangle(0, 1, 2);
    painter.add(Shape::mesh(tail));
    painter.circle_filled(at, 2.8, light);
}

/// The rank up to which objects are named in a view that enlarges so much.
pub(super) fn named_to(larger: f32) -> f32 {
    3.6 + 2.1 * larger.max(1.0).ln()
}

/// Everything a drawing function needs.
pub(super) struct Scene<'a> {
    pub painter: &'a Painter,
    pub rect: Rect,
    pub view: &'a SkyView,
    /// The view for the sky as it was reckoned.
    pub then: SkyView,
    pub sky: &'a Sky,
    pub picked: Option<&'a InSky>,
    pub figures: bool,
    pub larger: f32,
    pub unix: f64,
    pub lang: Lang,
}

impl SkyMode {
    pub(super) fn paint(
        &mut self,
        painter: &Painter,
        rect: Rect,
        view: &SkyView,
        unix: f64,
        lang: Lang,
    ) {
        let Some(sky) = self.reckoner.sky.take() else {
            return;
        };
        let scene = Scene {
            painter,
            rect,
            view,
            then: view.for_sky(turned(self.lat, unix - sky.of.unix)),
            sky: &sky,
            picked: self.picked.as_ref(),
            figures: self.figures(),
            larger: self.look().larger() as f32,
            unix,
            lang,
        };
        let mut on = std::mem::take(&mut self.painter);
        on.drawn.clear();
        on.areas.clear();
        on.moons.clear();
        on.taken.clear();
        // The words at the top left (`sky_words`).
        on.taken
            .push(Rect::from_min_size(rect.min, vec2(330.0, 92.0)));
        let reckoner = &mut self.reckoner;
        scene.air(reckoner.air.as_ref().map(egui::TextureHandle::id));
        // Looked through, the land lies behind what stands in the sky.
        let through = sky.of.through_ground;
        if through {
            scene.land(&reckoner.land);
        }
        if scene.figures {
            scene.lines();
        }
        scene.objects(&mut on, reckoner);
        if let Some(faint) = &reckoner.faint {
            let then = view.for_sky(turned(self.lat, unix - faint.of.unix));
            scene.stars(&mut on, &then, &faint.stars);
        }
        scene.stars(&mut on, &scene.then, &sky.stars);
        scene.wanderers(&mut on);
        for body in sky.bodies.iter().rev() {
            scene.body(&mut on, reckoner, body);
        }
        scene.craft(&mut on, reckoner);
        if !through {
            scene.land(&reckoner.land);
        }
        scene.names(&mut on, reckoner);
        let at = (self.picked.as_ref()).and_then(|picked| self.stands(picked, unix));
        if let Some(at) = at {
            scene.mark(&on, vector(at));
        }
        self.painter = on;
        self.reckoner.sky = Some(sky);
    }
}

impl Scene<'_> {
    pub(super) fn is_picked(&self, what: &InSky) -> bool {
        self.picked == Some(what)
    }

    /// The sky's colours stretched over it.
    fn air(&self, texture: Option<TextureId>) {
        // Drawn so near, the sky is of one colour.
        if self.view.points_per_degree() > FLAT_FROM {
            let middle = self.view.direction(self.rect.center());
            self.painter
                .rect_filled(self.rect, 0.0, self.sky.colour_at(middle));
            return;
        }
        self.painter.rect_filled(self.rect, 0.0, self.sky.low);
        let corner = |column: usize, row: usize| {
            let (across, down) = (
                column as f32 / NET_ACROSS as f32,
                row as f32 / NET_DOWN as f32,
            );
            let at = Direction {
                bearing: 360.0 * across,
                up: 90.0 - (90.0 - LOWEST_DEG) * down,
            };
            (at, pos2(across, down), Color32::WHITE)
        };
        let cells = (NET_ACROSS + 1, NET_DOWN + 1);
        self.painter.add(net(self.view, cells, corner, texture));
    }

    fn lines(&self) {
        // Over a bright sky a little stronger, or they would be lost.
        let bright = ((20.0 - self.sky.darkness) / 14.0).clamp(0.0, 1.0) as f32;
        let faint = Stroke::new(1.1, FIGURE.gamma_multiply(0.24 + 0.2 * bright));
        let bold = Stroke::new(1.6, PICKED.gamma_multiply(0.8));
        // They stop short of the stars, where stars show.
        let stars = ((self.sky.faintest - 3.0) / 2.5).clamp(0.0, 1.0) as f32;
        for (figure, [from, to]) in &self.sky.lines {
            let Some(ends) = self.then.way(*from, *to, 20.0, 5.0 * stars) else {
                continue;
            };
            let stroke = if self.is_picked(&InSky::Figure(*figure)) {
                bold
            } else {
                faint
            };
            self.painter.line_segment(ends, stroke);
        }
    }

    fn stars(&self, on: &mut SkyPainter, view: &SkyView, stars: &[DrawnStar]) {
        for one in stars {
            let Some(at) = view.see(one.at, 8.0) else {
                continue;
            };
            star(self.painter, at, one.over, one.colour, self.larger);
            if let Some(index) = one.index.filter(|_| one.over > 0.0) {
                on.note(InSky::Star(index), at, one.over * 1.5);
            }
        }
    }

    /// The galaxies, nebulae and clusters that show, that have a picture here, or are
    /// named.
    fn objects(&self, on: &mut SkyPainter, reckoner: &mut Reckoner) {
        let per_arcmin = (self.view.points_per_degree() / 60.0) as f32;
        let named = named_to(self.larger);
        for seen in &self.sky.objects {
            let one = &OBJECTS[seen.index];
            let picture_side = one.picture().map_or(0.0, |picture| picture.side);
            let (long, broad) = long_arcmin(one);
            let half = long.max(picture_side) / 2.0 * per_arcmin;
            let Some(at) = self.then.see(seen.at, half) else {
                continue;
            };
            let what = InSky::Object(seen.index);
            let marked = self.is_picked(&what) || self.figures && object_rank(one) <= named;
            if !marked && seen.over < -0.4 && half < 12.0 {
                continue;
            }
            let north = self.then.north_of(seen.at, seen.north);
            self.object(
                reckoner,
                (one, seen.index),
                at,
                north,
                (
                    long * per_arcmin,
                    broad * per_arcmin,
                    picture_side * per_arcmin,
                ),
                (seen.over, marked),
            );
            if marked || seen.over > 0.5 {
                on.note(what.clone(), at, 3.0);
                on.areas.push(Drawn {
                    what,
                    at,
                    weight: long / 2.0 * per_arcmin,
                });
            }
        }
    }

    fn object(
        &self,
        reckoner: &mut Reckoner,
        (one, index): (&DeepObject, usize),
        at: Pos2,
        north: f32,
        (long, broad, side): (f32, f32, f32),
        (over, marked): (f32, bool),
    ) {
        // The picture comes as it grows, and only when things are drawn larger than they
        // are.
        let grown = ((long.min(side) - PICTURE_FROM) / PICTURE_GROWS).clamp(0.0, 1.0)
            * ((self.larger - 1.0) / 1.2).clamp(0.0, 1.0);
        let shown = (grown > 0.0).then(|| reckoner.picture(index)).flatten();
        let strength = shown.map_or(0.0, |_| grown);
        if let Some(id) = shown {
            picture(self.painter, id, at, side / 2.0, north, tint(strength));
        }
        // Its length lies so far from north towards east, to the left.
        let turn = north - one.turned.to_radians();
        let seen = ((over + 0.4) / 3.4).clamp(0.0, 1.0) * (1.0 - strength);
        // Its middle is what shows; a cluster's stars shine for themselves.
        if seen > 0.0 && one.kind != ObjectKind::Dark {
            let share = if one.kind == ObjectKind::Cluster {
                0.3
            } else {
                0.85
            };
            glow(
                self.painter,
                at,
                ((broad * GLOW).max(2.4), (long * GLOW).max(2.4)),
                turn,
                (OBJECT_LIGHT, seen * share),
                &[
                    (0.0, 1.0),
                    (0.18, 0.62),
                    (0.45, 0.24),
                    (0.72, 0.07),
                    (1.0, 0.0),
                ],
            );
        }
        let line = (1.0 - strength) * (1.0 - (long - 260.0) / 200.0).clamp(0.0, 1.0);
        if marked && line > 0.0 {
            let least = if one.kind == ObjectKind::Galaxy {
                vec2(3.0, 5.5)
            } else {
                vec2(5.5, 5.5)
            };
            let half = vec2(broad / 2.0, long / 2.0).max(least);
            let colour = OBJECT.gamma_multiply(0.75 * line);
            self.painter
                .extend(outline(one.kind, at, half, turn, colour));
        }
    }

    fn body(&self, on: &mut SkyPainter, reckoner: &mut Reckoner, one: &DrawnBody) {
        let index = one.index;
        let per_degree = self.view.points_per_degree();
        let real = (radius_arcmin(&one.body) / 60.0 * per_degree) as f32;
        // However near it is drawn, a part of it may show.
        let Some(at) = self.then.see(one.at, 60.0 + real * 3.0) else {
            return;
        };
        let north = self.then.north_of(one.at, one.north);
        let ppp = self.painter.pixels_per_point();
        let mut lay = |radius: f32, strength: f32| {
            let wide = 2.0 * radius * if index == 6 { 2.27 } else { 1.0 } * ppp;
            let Some(disc) = reckoner.disc(index, wide, self.unix) else {
                return false;
            };
            let half = (disc.half_arcsec / 3_600.0 * per_degree) as f32 * radius / real;
            // What it hides has the colour of the sky before it.
            let before = self.sky.colour_at(one.at).gamma_multiply(strength);
            picture(self.painter, disc.hides.id(), at, half, north, before);
            let shine = tint(strength);
            picture(self.painter, disc.light.id(), at, half, north, shine);
            true
        };
        let shine = |radius: f32, far: f32, strength: f32| {
            let edge = radius / far;
            let on = |share: f32| edge + (1.0 - edge) * share;
            let stops = [
                (0.0, 1.0),
                (edge, 1.0),
                (on(0.25), 0.34),
                (on(0.6), 0.09),
                (1.0, 0.0),
            ];
            let colour = (rgb(BODY_LIGHT[index]), strength);
            glow(self.painter, at, (far, far), 0.0, colour, &stops);
        };
        // As large as it is, but never too small to know it.
        match index {
            SUN => {
                let radius = real.max(10.0);
                shine(radius, radius * 7.0, 0.7);
                if real < radius || !lay(real, 1.0) {
                    self.painter.circle_filled(at, radius, BODY_LIGHT[SUN]);
                }
            }
            MOON => {
                let radius = real.max(11.0);
                let night = ((self.sky.darkness - 8.0) / 8.0).clamp(0.0, 1.0) as f32;
                let far = radius + (radius * 3.5).min(90.0);
                shine(radius, far, 0.4 * one.body.lit * night);
                lay(radius, 1.0);
            }
            _ => {
                let over = one.body.over_faintest;
                if over <= 0.0 {
                    return;
                }
                let radius = 1.4 + 0.32 * over.min(9.0);
                // The disc comes as it grows, the light about it goes.
                let grown = ((real - 1.2) / 2.6).clamp(0.0, 1.0);
                let colour = BODY_LIGHT[index];
                let about = light(rgb(colour), 0.16 * (1.0 - grown));
                self.painter.circle_filled(at, radius * 2.2, about);
                if grown < 1.0 || !lay(real, 1.0) {
                    let radius = radius * (1.0 - grown) + real * grown;
                    self.painter.circle_filled(at, radius, colour);
                    if grown > 0.0 {
                        lay(real, grown);
                    }
                }
                if index >= 5 && per_degree / 60.0 * MOONS_REACH_ARCMIN > 6.0 {
                    // Worked out before the disc itself shows, for its moons.
                    if grown <= 0.0 {
                        lay(real, 0.0);
                    }
                    self.moons(on, reckoner, one, at, real, north);
                }
            }
        }
        let what = InSky::Body(index);
        if real > 14.0 {
            on.areas.push(Drawn {
                what: what.clone(),
                at,
                weight: real,
            });
        }
        on.note(what, at, 10.0);
    }

    /// A planet's moons, once they stand apart from it.
    fn moons(
        &self,
        on: &mut SkyPainter,
        reckoner: &Reckoner,
        planet: &DrawnBody,
        at: Pos2,
        real: f32,
        north: f32,
    ) {
        let Some(disc) = reckoner.known_disc(planet.index) else {
            return;
        };
        let per_arcsec = self.view.points_per_degree() / 3_600.0;
        let faintest = f64::from(planet.body.over_faintest + planet.body.magnitude);
        let up = towards(north);
        // East is to the left of north.
        let east = vec2(up.y, -up.x);
        let wide = (disc.half_arcsec * per_arcsec) as f32;
        for moon in &disc.moons {
            let over = (faintest - moon.magnitude) as f32;
            let hidden = matches!(moon.stands, MoonStands::Behind | MoonStands::InShadow);
            if hidden || over < -0.4 {
                continue;
            }
            let from = east * (moon.east_arcsec * per_arcsec) as f32
                + up * (moon.north_arcsec * per_arcsec) as f32;
            let size = (moon.radius_arcsec * per_arcsec) as f32;
            let before = moon.stands == MoonStands::InFront;
            // Before the disc only what is large enough stands out.
            if before && size < 1.2 || !before && from.length() < real.max(2.0) + 1.0 {
                continue;
            }
            let radius = if before {
                size
            } else {
                size.max(0.8 + 0.28 * over.clamp(0.0, 6.0))
            };
            let colour = MOON_LIGHT.get(moon.index).unwrap_or(&PALE);
            let shows = ((over + 0.4) / 1.6).clamp(0.0, 1.0);
            self.painter
                .circle_filled(at + from, radius, colour.gamma_multiply(shows));
            let what = InSky::Moon(moon.index);
            let apart = from.length() > wide + 9.0;
            if apart || before || self.is_picked(&what) {
                on.moons.push((moon.index, at + from, radius));
            }
            // Beside its planet's bright dot it cannot be clicked for itself.
            if apart || before {
                on.note(what, at + from, 8.0);
            }
        }
    }

    /// Asteroids are stars of their own colour; a comet is a glow with a tail away from the
    /// Sun, the longer the brighter it is.
    fn wanderers(&self, on: &mut SkyPainter) {
        for one in &self.sky.wanderers {
            let Some(at) = self.then.see(one.at, 60.0) else {
                continue;
            };
            if one.comet {
                let shows = ((one.over + 0.4) / 2.5).clamp(0.0, 1.0);
                let per_degree = self.view.points_per_degree() as f32;
                let head = (per_degree * 0.08).clamp(3.5, 26.0);
                let bright = (8.0 - one.magnitude as f32).max(0.3);
                let long = (per_degree * 0.35 * bright).clamp(head * 2.0, 420.0);
                let round = [(0.0, 1.0), (0.3, 0.45), (0.65, 0.12), (1.0, 0.0)];
                let light = (COMET_LIGHT, shows * 0.9);
                glow(self.painter, at, (head, head), 0.0, light, &round);
                if let Some([from, to]) = self.then.way(one.at, one.away, 400.0, 0.0) {
                    let way = (to - from).normalized();
                    let aside = vec2(-way.y, way.x);
                    let mut tail = egui::epaint::Mesh::default();
                    let strong = super::draw::light(COMET_LIGHT, shows * 0.4);
                    tail.colored_vertex(at, strong);
                    for side in [-1.0, 1.0] {
                        let end = at + way * long + aside * side * long * 0.16;
                        tail.colored_vertex(end, Color32::TRANSPARENT);
                    }
                    tail.add_triangle(0, 1, 2);
                    self.painter.add(Shape::mesh(tail));
                }
            }
            star(self.painter, at, one.over, WANDERER, self.larger);
            on.note(InSky::Small(one.designation.clone()), at, one.over + 2.0);
        }
    }

    /// The satellites: stars that move, their last seconds behind them; and the pass of
    /// the one picked, strong where it shows.
    fn craft(&self, on: &mut SkyPainter, reckoner: &Reckoner) {
        for one in &reckoner.craft {
            let what = InSky::Craft(one.picked_as().to_owned());
            let shows = one.shows();
            if !shows && !(self.is_picked(&what) && one.seen.at.up > 0.0) {
                continue;
            }
            let Some(at) = self.view.see(vector(one.seen.at), 60.0) else {
                continue;
            };
            let radius = 1.0 + 0.32 * (one.seen.over_faintest as f32).max(0.0);
            let share = if shows { 1.0 } else { 0.35 };
            let trail = (self.view).way(vector(one.was), vector(one.seen.at), 60.0, 0.0);
            if let Some([was, at]) = trail {
                const STEPS: u8 = 8;
                for step in 0..STEPS {
                    let on = |step: u8| was + (at - was) * (f32::from(step) / f32::from(STEPS));
                    let fades = share * 0.8 * f32::from(step + 1) / f32::from(STEPS);
                    let stroke = Stroke::new(radius * 1.2, CRAFT.gamma_multiply(fades));
                    self.painter.line_segment([on(step), on(step + 1)], stroke);
                }
            }
            self.painter
                .circle_filled(at, radius, CRAFT.gamma_multiply(share));
            on.note(what, at, 6.0);
        }
        let Some(InSky::Craft(norad)) = self.picked else {
            return;
        };
        let Some(Some(pass)) = reckoner.pass_of(norad) else {
            return;
        };
        for ends in pass.way.windows(2) {
            let [(from, from_shows), (to, to_shows)] = ends else {
                continue;
            };
            if let Some(way) = self.view.way(vector(*from), vector(*to), 20.0, 0.0) {
                let bright = *from_shows && *to_shows;
                let (wide, share) = if bright { (2.0, 0.85) } else { (1.5, 0.3) };
                let stroke = Stroke::new(wide, PICKED.gamma_multiply(share));
                self.painter.line_segment(way, stroke);
            }
        }
    }

    /// The land from its edge against the sky down to one's feet: what stands behind it
    /// does not show.
    fn land(&self, land: &Land) {
        let tone = |share: f32| {
            let [red, green, blue] = rgb(self.sky.low);
            let part = |base: f32, channel: u8| (base + f32::from(channel) * share) as u8;
            Color32::from_rgb(part(5.0, red), part(8.0, green), part(11.0, blue))
        };
        let (edge, low) = (tone(0.2), tone(0.13));
        let bearing = |step: usize| 360.0 * step as f32 / LAND_STEPS as f32;
        let height = |step: usize| land.up(bearing(step));
        // A foot wide steps apart would cut into the land's fine ones, so they overlap.
        let cells = (NET_ACROSS + 1, 4);
        let foot = |column: usize, row: usize| {
            let at = Direction {
                bearing: 360.0 * column as f32 / NET_ACROSS as f32,
                up: LAND_FOOT_DEG + 0.4 + (-90.0 - LAND_FOOT_DEG) * row as f32 / 3.0,
            };
            (at, Pos2::ZERO, low)
        };
        self.painter.add(net(self.view, cells, foot, None));
        let fine = |step: usize, row: usize| {
            let (up, colour) = if row == 0 {
                (height(step), edge)
            } else {
                (LAND_FOOT_DEG.min(height(step) - 0.5), low)
            };
            let bearing = bearing(step);
            (Direction { bearing, up }, Pos2::ZERO, colour)
        };
        let cells = (LAND_STEPS + 1, 2);
        self.painter.add(net(self.view, cells, fine, None));
        let mut rim: Vec<Pos2> = Vec::new();
        let edge_at = |step: usize| {
            vector(Direction {
                bearing: bearing(step),
                up: height(step),
            })
        };
        for step in 0..LAND_STEPS {
            let way = (self.view).way(edge_at(step), edge_at(step + 1), 200.0, 0.0);
            let Some([from, to]) = way else {
                continue;
            };
            if rim.last().is_none_or(|last| last.distance(from) > 0.1) {
                self.rim(std::mem::replace(&mut rim, vec![from]));
            }
            rim.push(to);
        }
        self.rim(rim);
    }

    fn rim(&self, points: Vec<Pos2>) {
        if points.len() > 1 {
            let stroke = Stroke::new(1.0, NAME.gamma_multiply(0.28));
            self.painter.add(Shape::line(points, stroke));
        }
    }
}
