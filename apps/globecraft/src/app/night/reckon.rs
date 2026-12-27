//! What the view of the night sky shows, reckoned beside the interface: the sky itself,
//! the stars only a glass shows, discs, pictures, the land's outline, satellites, and what
//! an encyclopedia tells.
use super::names::{BODIES, InSky, body_index};
use crate::app::articles::Job;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use glam::DVec3;
use globecraft_data::deep_sky::{IMAGES, OBJECTS};
use globecraft_data::night_sky::STARS;
use globecraft_data::runtime::ServiceRuntime;
use globecraft_data::satellites::Satellite;
use globecraft_data::small_bodies::{self, SmallBody};
use globecraft_data::tiles::TileCache;
use globecraft_render::close_up::{CloseUp, MoonSeen, close_up};
use globecraft_render::horizon::{self, Skyline};
use globecraft_render::night_sky::{
    Body, CraftSky, Direction, PICTURE_COLUMNS, Watcher, faint_stars_about, night_sky, star_colour,
};
use globecraft_render::sky_craft::{Craft, CraftPass, craft_over, next_pass};
use globecraft_render::sky_view::{Look, SkyView, angles, vector};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The sky's picture: half a degree a row.
const PICTURE_ROWS: usize = 184;
/// The sky is reckoned again when the time has moved by so much: until then it is turned.
const SKY_KEPT_SECS: f64 = 5.0;
/// Meanwhile faint stars rise and set.
const FAINT_KEPT_SECS: f64 = 120.0;
/// They are asked for further round than the view shows.
const FAINT_FURTHER: f64 = 1.6;
const CRAFT_KEPT_SECS: f64 = 0.1;
/// A pass is looked for again after the time has moved by so much.
const PASS_KEPT_SECS: f64 = 1_800.0;
const PICTURES_KEPT: usize = 16;
/// The sides discs are drawn with, pixels.
const DISC_SIDES: [usize; 7] = [64, 128, 256, 400, 640, 1_024, 1_536];
/// Without an answer (no network) the map of light pollution is asked again after this.
const CITY_AGAIN: Duration = Duration::from_secs(20);
/// The land's outline is worked out again this often while elevation comes in.
const LAND_AGAIN: Duration = Duration::from_millis(700);
const EYE_OVER_GROUND_M: f64 = 2.0;
/// The land's edge against the sky: a height every quarter degree from north.
pub(super) const LAND_STEPS: usize = 1_440;

/// A star as it is drawn: where it stood, how many magnitudes it is over the faintest
/// seen, its colour, and its place in the table (none for those only a glass shows).
pub(super) struct DrawnStar {
    pub at: DVec3,
    pub over: f32,
    pub colour: Color32,
    pub index: Option<usize>,
}

pub(super) struct DrawnObject {
    pub index: usize,
    pub at: DVec3,
    pub north: DVec3,
    pub over: f32,
    pub bright: f32,
    /// Lost in the light of the sky, whatever the glass.
    pub lost: bool,
}

pub(super) struct DrawnBody {
    /// In [`BODIES`].
    pub index: usize,
    pub at: DVec3,
    pub north: DVec3,
    pub body: Body,
}

/// An asteroid or a comet.
pub(super) struct DrawnWanderer {
    pub designation: String,
    pub name: String,
    pub comet: bool,
    pub at: DVec3,
    pub away: DVec3,
    pub over: f32,
    pub magnitude: f64,
}

/// Asteroids and comets are looked at down to this magnitude, however large the glass:
/// their names and their list are for those that can be found.
const WANDERERS_TO: f64 = 12.0;

/// The asteroids and comets `watcher` sees, the brightest first.
fn wanderers(watcher: &Watcher) -> Vec<DrawnWanderer> {
    let Ok(sky) = CraftSky::over(watcher) else {
        return Vec::new();
    };
    let last = small_bodies::last_comets();
    let anew = |body: &&SmallBody| last.iter().all(|one| one.designation != body.designation);
    let own = small_bodies::bodies().iter().filter(anew);
    let mut seen: Vec<_> = (last.iter().chain(own))
        .filter_map(|body| {
            let seen = sky.wanderer(body)?;
            let over = (seen.over_faintest + watcher.gain) as f32;
            let up = seen.at.up >= 0.0 || watcher.through_ground;
            (up && over > -0.4 && seen.magnitude < WANDERERS_TO).then(|| DrawnWanderer {
                designation: body.designation.clone(),
                name: body.title().to_owned(),
                comet: body.comet,
                at: vector(seen.at),
                away: vector(seen.away),
                over,
                magnitude: seen.magnitude,
            })
        })
        .collect();
    seen.sort_by(|a, b| a.magnitude.total_cmp(&b.magnitude));
    seen
}

/// The sky as it stood at one moment.
pub(super) struct Sky {
    pub of: Watcher,
    pub stars: Vec<DrawnStar>,
    pub objects: Vec<DrawnObject>,
    pub bodies: Vec<DrawnBody>,
    pub wanderers: Vec<DrawnWanderer>,
    pub lines: Vec<(usize, [DVec3; 2])>,
    pub names: Vec<DVec3>,
    pub darkness: f64,
    pub darkest: f64,
    pub faintest: f64,
    /// How many stars the eye sees, without a glass.
    pub seen: usize,
    pub air: Arc<ColorImage>,
    /// The colour low over the horizon, all round.
    pub low: Color32,
}

fn colour_of(index: Option<f32>) -> Color32 {
    let [red, green, blue] = (star_colour(index) * 255.0)
        .to_array()
        .map(|channel| channel as u8);
    Color32::from_rgb(red, green, blue)
}

impl Sky {
    fn over(watcher: Watcher) -> Option<Self> {
        let sky = night_sky(&watcher).ok()?;
        let picture = sky.picture(PICTURE_ROWS);
        let mut air = ColorImage::filled([PICTURE_COLUMNS, PICTURE_ROWS], Color32::BLACK);
        for (pixel, [red, green, blue]) in air.pixels.iter_mut().zip(&picture) {
            *pixel = Color32::from_rgb(*red, *green, *blue);
        }
        let low = &picture[(PICTURE_ROWS - 8) * PICTURE_COLUMNS..][..PICTURE_COLUMNS];
        let mean = |channel: usize| {
            let sum: usize = low.iter().map(|pixel| usize::from(pixel[channel])).sum();
            (sum / low.len()) as u8
        };
        let gain = watcher.gain as f32;
        Some(Self {
            of: watcher,
            wanderers: wanderers(&watcher),
            low: Color32::from_rgb(mean(0), mean(1), mean(2)),
            air: Arc::new(air),
            seen: (sky.stars.iter())
                .filter(|star| star.over_faintest > gain && star.at.up > 0.0)
                .count(),
            stars: (sky.stars.iter())
                .map(|star| DrawnStar {
                    at: vector(star.at),
                    over: star.over_faintest,
                    colour: colour_of(STARS[star.index].colour_index),
                    index: Some(star.index),
                })
                .collect(),
            objects: (sky.objects.iter())
                .map(|one| DrawnObject {
                    index: one.index,
                    at: vector(one.at),
                    north: vector(one.north),
                    over: one.over_faintest(),
                    bright: one.bright,
                    lost: one.stands_out <= 0.0,
                })
                .collect(),
            lines: (sky.lines.iter())
                .map(|(figure, ends)| (*figure, ends.map(vector)))
                .collect(),
            names: sky.names.iter().map(|name| vector(*name)).collect(),
            darkness: sky.darkness,
            darkest: sky.darkest,
            faintest: sky.faintest,
            bodies: (sky.bodies.into_iter())
                .map(|body| DrawnBody {
                    index: body_index(body.kind),
                    at: vector(body.at),
                    north: vector(body.north),
                    body,
                })
                .collect(),
        })
    }

    pub fn body(&self, index: usize) -> Option<&DrawnBody> {
        self.bodies.iter().find(|body| body.index == index)
    }

    /// The colour of the sky at a direction.
    pub fn colour_at(&self, at: DVec3) -> Color32 {
        let (bearing, up) = angles(at);
        let row = ((90.0 - up) * 2.0).clamp(0.0, (PICTURE_ROWS - 1) as f64) as usize;
        self.air.pixels[row * PICTURE_COLUMNS + bearing as usize % PICTURE_COLUMNS]
    }
}

/// The stars only a glass shows, about where one looks.
pub(super) struct Faint {
    pub of: Watcher,
    about: DVec3,
    radius_deg: f64,
    pub stars: Vec<DrawnStar>,
}

/// A body's disc: what it hides, and its light.
pub(super) struct Disc {
    pub at: f64,
    pub half_arcsec: f64,
    side: usize,
    pub hides: TextureHandle,
    pub light: TextureHandle,
    pub moons: Vec<MoonSeen>,
}

/// The pass of the satellite picked.
struct Pass {
    norad: String,
    asked: f64,
    found: Option<CraftPass>,
}

/// What the interface lends for the work.
pub(super) struct Tools<'a> {
    pub ctx: &'a egui::Context,
    pub runtime: &'a ServiceRuntime,
    pub tiles: &'a Arc<TileCache>,
    pub satellites: &'a [Satellite],
}

#[derive(Default)]
pub(super) struct Reckoner {
    pub sky: Option<Sky>,
    sky_job: Job<Option<Sky>>,
    pub air: Option<TextureHandle>,
    pub faint: Option<Faint>,
    faint_job: Job<Faint>,
    /// What cities add to the sky straight up, once it is known.
    pub city_mcd: Option<f64>,
    city_asked: Option<Instant>,
    city_job: Job<Option<f64>>,
    pub ground_m: Option<f64>,
    /// The land's edge from north round, degrees up.
    pub land: Vec<f32>,
    land_asked: Option<Instant>,
    land_whole: bool,
    land_job: Job<(Skyline, bool)>,
    discs: [Option<Disc>; 9],
    disc_job: Job<(usize, usize, f64, Option<CloseUp>)>,
    /// The disc the painter missed, and how large.
    pub disc_wanted: Option<(usize, usize)>,
    pictures: HashMap<usize, Option<TextureHandle>>,
    picture_job: Job<(usize, Option<ColorImage>)>,
    pub picture_wanted: Option<usize>,
    pub craft: Vec<Craft>,
    craft_at: f64,
    pass: Option<Pass>,
    pass_job: Job<Pass>,
    /// The comets of these weeks were asked for.
    comets_asked: bool,
    comets_job: Job<bool>,
}

impl Reckoner {
    /// Takes what is ready, and has done what is missing for the view.
    pub(super) fn update(
        &mut self,
        tools: &Tools<'_>,
        watcher: &Watcher,
        look: Look,
        view: &SkyView,
        picked: Option<&InSky>,
    ) {
        self.update_place(tools, watcher);
        self.update_comets(tools, watcher);
        self.update_sky(tools, watcher);
        self.update_faint(tools, watcher, look, view);
        self.update_pictures(tools, watcher);
        if (watcher.unix - self.craft_at).abs() > CRAFT_KEPT_SECS {
            self.craft_at = watcher.unix;
            self.craft = craft_over(tools.satellites, watcher);
        }
        self.update_pass(tools, watcher, picked);
    }

    /// The light of its cities and the land round it.
    fn update_place(&mut self, tools: &Tools<'_>, watcher: &Watcher) {
        let (lat, lon) = (watcher.lat, watcher.lon);
        if let Some(answer) = self.city_job.take() {
            self.city_mcd = answer;
        }
        let due = self.city_asked.is_none_or(|at| at.elapsed() > CITY_AGAIN);
        if self.city_mcd.is_none() && self.city_job.idle() && due {
            self.city_asked = Some(Instant::now());
            let done = self.city_job.begin(tools.ctx);
            tools.runtime.spawn(async move {
                let answer = globecraft_data::light_pollution::over(lat, lon).await;
                if let Err(error) = &answer {
                    globecraft_data::log_line!("light pollution: {error}");
                }
                done(answer.ok());
            });
        }
        if let Some((skyline, whole)) = self.land_job.take() {
            self.ground_m = skyline.ground_m;
            self.land = land_edge(&skyline);
            self.land_whole = whole;
        }
        let due = self.land_asked.is_none_or(|at| at.elapsed() > LAND_AGAIN);
        if !self.land_whole && self.land_job.idle() {
            tools.ctx.request_repaint_after(LAND_AGAIN);
            if due {
                self.land_asked = Some(Instant::now());
                horizon::request(tools.tiles, lat, lon);
                let whole = tools.tiles.inflight() == 0;
                let done = self.land_job.begin(tools.ctx);
                horizon::skyline_in_background(
                    tools.tiles.clone(),
                    (lat, lon),
                    EYE_OVER_GROUND_M,
                    Vec::new(),
                    move |skyline| done((skyline, whole)),
                );
            }
        }
    }

    /// Asks JPL once for the comets near the Sun, and shows them in the sky when they come.
    fn update_comets(&mut self, tools: &Tools<'_>, watcher: &Watcher) {
        if self.comets_job.take() == Some(true) {
            // Reckoned anew with them.
            if let Some(sky) = &mut self.sky {
                sky.of.unix = f64::NEG_INFINITY;
            }
        }
        if !self.comets_asked && small_bodies::last_comets().is_empty() {
            self.comets_asked = true;
            let done = self.comets_job.begin(tools.ctx);
            let unix = watcher.unix;
            tools.runtime.spawn(async move {
                let answer = small_bodies::comets(unix).await;
                if let Err(error) = &answer {
                    globecraft_data::log_line!("comets in the sky: {error}");
                }
                done(answer.is_ok());
            });
        }
    }

    fn update_sky(&mut self, tools: &Tools<'_>, watcher: &Watcher) {
        if let Some(sky) = self.sky_job.take().flatten() {
            let air = egui::ImageData::Color(sky.air.clone());
            let options = TextureOptions {
                wrap_mode: egui::TextureWrapMode::Repeat,
                ..TextureOptions::LINEAR
            };
            match &mut self.air {
                Some(texture) => texture.set(air, options),
                None => self.air = Some(tools.ctx.load_texture("sky-air", air, options)),
            }
            self.sky = Some(sky);
        }
        let known = self.sky.as_ref().is_some_and(|sky| {
            same_light(&sky.of, watcher) && (sky.of.unix - watcher.unix).abs() < SKY_KEPT_SECS
        });
        if !known && self.sky_job.idle() {
            let done = self.sky_job.begin(tools.ctx);
            let watcher = *watcher;
            tools
                .runtime
                .handle()
                .spawn_blocking(move || done(Sky::over(watcher)));
        }
    }

    fn update_faint(&mut self, tools: &Tools<'_>, watcher: &Watcher, look: Look, view: &SkyView) {
        if let Some(faint) = self.faint_job.take() {
            self.faint = Some(faint);
        }
        if watcher.gain <= 0.0 {
            self.faint = None;
            return;
        }
        let half_deg = (f64::from(view.reach) / view.focal).atan().to_degrees();
        let about = look.vector();
        let known = self.faint.as_ref().is_some_and(|faint| {
            let aside = faint.about.angle_between(about).to_degrees();
            same_light(&faint.of, watcher)
                && (faint.of.unix - watcher.unix).abs() < FAINT_KEPT_SECS
                && aside + half_deg < faint.radius_deg
                // Not many times more than are needed.
                && faint.radius_deg < half_deg * FAINT_FURTHER * 4.0
        });
        if !known && self.faint_job.idle() {
            let done = self.faint_job.begin(tools.ctx);
            let (watcher, radius_deg) = (*watcher, half_deg * FAINT_FURTHER);
            tools.runtime.handle().spawn_blocking(move || {
                let at = Direction {
                    bearing: look.bearing as f32,
                    up: look.up as f32,
                };
                let stars = faint_stars_about(&watcher, at, radius_deg).unwrap_or_default();
                let stars = (stars.iter())
                    .map(|star| DrawnStar {
                        at: vector(star.at),
                        over: star.over_faintest,
                        colour: colour_of(Some(star.colour_index)),
                        index: None,
                    })
                    .collect();
                done(Faint {
                    of: watcher,
                    about,
                    radius_deg,
                    stars,
                });
            });
        }
    }

    /// The discs and the objects' pictures the painter asked for.
    fn update_pictures(&mut self, tools: &Tools<'_>, watcher: &Watcher) {
        if let Some((body, side, at, Some(seen))) = self.disc_job.take() {
            self.discs[body] = Some(Disc::new(tools.ctx, body, side, at, seen));
        }
        if let Some((body, side)) = self.disc_wanted.take()
            && self.disc_job.idle()
        {
            let done = self.disc_job.begin(tools.ctx);
            let (lat, lon, unix) = (watcher.lat, watcher.lon, watcher.unix);
            tools.runtime.handle().spawn_blocking(move || {
                let seen = close_up(lat, lon, unix, BODIES[body].1, side);
                done((body, side, unix, seen));
            });
        }
        if let Some((index, image)) = self.picture_job.take() {
            let name = format!("sky-object-{index}");
            let load = |image| tools.ctx.load_texture(name, image, TextureOptions::LINEAR);
            self.pictures.insert(index, image.map(load));
        }
        if let Some(index) = self.picture_wanted.take()
            && self.picture_job.idle()
            && !self.pictures.contains_key(&index)
        {
            if self.pictures.len() >= PICTURES_KEPT {
                self.pictures.clear();
            }
            let done = self.picture_job.begin(tools.ctx);
            tools.runtime.handle().spawn_blocking(move || {
                let bytes = IMAGES.get(OBJECTS[index].key);
                let read = bytes.and_then(|bytes| image::load_from_memory(bytes).ok());
                done((index, read.map(|image| light_alone(&image.to_rgb8()))));
            });
        }
    }

    fn update_pass(&mut self, tools: &Tools<'_>, watcher: &Watcher, picked: Option<&InSky>) {
        if let Some(pass) = self.pass_job.take() {
            self.pass = Some(pass);
        }
        let Some(InSky::Craft(norad)) = picked else {
            self.pass = None;
            return;
        };
        let known = self.pass.as_ref().is_some_and(|pass| {
            let over = (pass.found.as_ref()).is_some_and(|pass| watcher.unix > pass.set);
            pass.norad == *norad && !over && (watcher.unix - pass.asked).abs() < PASS_KEPT_SECS
        });
        let satellite = tools.satellites.iter().find(|one| one.norad == *norad);
        if let (false, true, Some(satellite)) = (known, self.pass_job.idle(), satellite) {
            let done = self.pass_job.begin(tools.ctx);
            let (satellite, watcher) = (satellite.clone(), *watcher);
            tools.runtime.handle().spawn_blocking(move || {
                done(Pass {
                    norad: satellite.norad.clone(),
                    asked: watcher.unix,
                    found: next_pass(&satellite, &watcher),
                });
            });
        }
    }

    /// The next pass of the satellite picked: `None` while it is worked out.
    pub(super) fn pass_of(&self, norad: &str) -> Option<Option<&CraftPass>> {
        let pass = self.pass.as_ref().filter(|pass| pass.norad == norad)?;
        Some(pass.found.as_ref())
    }

    pub(super) fn craft_shows(&self) -> bool {
        self.craft.iter().any(Craft::shows)
    }

    /// The disc of a body in a picture `wide` pixels wide, as it is at `unix`; `None`
    /// while the first is worked out.
    pub(super) fn disc(&mut self, body: usize, wide: f32, unix: f64) -> Option<&Disc> {
        let fits = |side: &&usize| **side as f32 >= wide * 0.9;
        let side = *DISC_SIDES.iter().find(fits).unwrap_or(&DISC_SIDES[6]);
        // It turns, and its moons move on: anew once that shows.
        let lasts = if body <= super::names::MOON {
            600.0
        } else {
            f64::from(8_000.0 / wide.max(1.0)).clamp(8.0, 120.0)
        };
        let known = self.discs[body].as_ref();
        let good = known.is_some_and(|disc| {
            disc.side >= side && disc.side <= side * 4 && (disc.at - unix).abs() < lasts
        });
        if !good {
            self.disc_wanted = Some((body, side));
        }
        known
    }

    pub(super) fn known_disc(&self, body: usize) -> Option<&Disc> {
        self.discs[body].as_ref()
    }

    /// The picture of an object; asks for it when it is not there.
    pub(super) fn picture(&mut self, index: usize) -> Option<egui::TextureId> {
        match self.pictures.get(&index) {
            Some(known) => known.as_ref().map(TextureHandle::id),
            None => {
                self.picture_wanted = Some(index);
                None
            }
        }
    }
}

/// Whether two watchers see the sky in the same light from the same place.
fn same_light(a: &Watcher, b: &Watcher) -> bool {
    (a.lat, a.lon, a.city_mcd, a.gain) == (b.lat, b.lon, b.city_mcd, b.gain)
        && a.through_ground == b.through_ground
        && (a.height_m - b.height_m).abs() < 1.0
}

/// A picture that only adds its light to what is under it.
fn light_alone(image: &image::RgbImage) -> ColorImage {
    let size = [image.width() as usize, image.height() as usize];
    let mut light = ColorImage::filled(size, Color32::TRANSPARENT);
    for (to, from) in light.pixels.iter_mut().zip(image.pixels()) {
        *to = Color32::from_rgba_premultiplied(from[0], from[1], from[2], 0);
    }
    light
}

impl Disc {
    fn new(ctx: &egui::Context, body: usize, side: usize, at: f64, seen: CloseUp) -> Self {
        let size = [seen.side, seen.side];
        let mut light = ColorImage::filled(size, Color32::TRANSPARENT);
        for (to, [red, green, blue]) in light.pixels.iter_mut().zip(&seen.light) {
            *to = Color32::from_rgba_premultiplied(*red, *green, *blue, 0);
        }
        let mut hides = ColorImage::filled(size, Color32::TRANSPARENT);
        for (to, covers) in hides.pixels.iter_mut().zip(&seen.covers) {
            *to = Color32::from_white_alpha(*covers);
        }
        let options = TextureOptions::LINEAR;
        Self {
            at,
            half_arcsec: seen.half_arcsec,
            side,
            hides: ctx.load_texture(format!("sky-disc-hides-{body}"), hides, options),
            light: ctx.load_texture(format!("sky-disc-{body}"), light, options),
            moons: seen.moons,
        }
    }
}

/// How high the land stands every quarter of a degree from north round.
fn land_edge(skyline: &Skyline) -> Vec<f32> {
    let mut edge = vec![f32::NEG_INFINITY; LAND_STEPS];
    for point in skyline.lines.iter().flatten() {
        let step = (point.bearing_deg * LAND_STEPS as f32 / 360.0).round() as usize;
        let highest = &mut edge[step % LAND_STEPS];
        *highest = highest.max(point.height_deg);
    }
    // Where nothing is known the land is flat.
    for height in &mut edge {
        if !height.is_finite() {
            *height = 0.0;
        }
    }
    edge
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_render::horizon::EdgePoint;

    #[test]
    fn the_land_stands_as_high_as_its_highest_edge() {
        let at = |bearing_deg: f32, height_deg: f32| EdgePoint {
            bearing_deg,
            height_deg,
            distance_km: 1.0,
        };
        let skyline = Skyline {
            ground_m: Some(10.0),
            lines: vec![vec![at(90.0, 2.0), at(359.95, -1.0)], vec![at(90.1, 5.0)]],
            summits: Vec::new(),
        };
        let edge = land_edge(&skyline);
        assert_eq!((edge[360], edge[0], edge[100]), (5.0, -1.0, 0.0));
    }

    #[test]
    fn the_sky_is_told_with_its_colours() {
        let sky = Sky::over(Watcher {
            lat: 50.927,
            lon: 11.589,
            height_m: 150.0,
            unix: 1_796_936_400.0,
            city_mcd: 0.0,
            gain: 0.0,
            through_ground: false,
        })
        .unwrap();
        assert!(sky.seen > 1_500, "{}", sky.seen);
        assert_eq!(sky.bodies.len(), BODIES.len());
        let up = sky.colour_at(DVec3::Z);
        assert!(up.r() < 60 && up.b() >= up.r(), "{up:?}");
    }
}
