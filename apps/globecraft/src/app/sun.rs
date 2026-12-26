//! The Sun (desktop plan, step 5): its newest pictures, its spots, flares and the magnetic
//! storms it brings, and the eclipses to come, whose shadow is drawn on the globe as it
//! goes.
mod pane;
mod shadow;

use super::App;
use super::articles::Job;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use globecraft_core::body::Body;
use globecraft_core::commands::SunCommand;
use globecraft_core::eclipses::{self, Eclipse, Path};
use globecraft_core::time::{DAY_SECS, parse_iso};
use globecraft_data::settings::workspace::PaneTab;
use globecraft_data::solar::{self, Light, Weather};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PICTURE_AGAIN: Duration = Duration::from_secs(15 * 60);
const WEATHER_AGAIN: Duration = Duration::from_secs(10 * 60);
const RETRY: Duration = Duration::from_secs(2 * 60);
/// Eclipses listed.
const LISTED: usize = 8;
/// The list is made anew when the time shown has gone past its first one, or before it by
/// this much.
const LIST_FOR_SECS: f64 = 30.0 * DAY_SECS;
/// An eclipse of the Sun is looked at from this high.
const SHADOW_ALTITUDE_KM: f64 = 7_500.0;
/// From here the line up to which the Moon is seen is mostly in view.
const MOON_UP_ALTITUDE_KM: f64 = 14_000.0;

type Pictured = (Light, Result<image::RgbImage, globecraft_data::Error>);

/// The eclipse on the globe.
pub(super) struct Shown {
    pub(super) eclipse: Eclipse,
    path: Option<Path>,
}

#[derive(Default)]
pub(super) struct SunState {
    light: Light,
    /// The newest picture: in which light, when it came, and itself.
    picture: Option<(Light, Instant, TextureHandle)>,
    /// The surface with its spots, for the Sun of the solar system, and when it came.
    pub(super) surface: Option<(f64, Arc<image::RgbImage>)>,
    picture_job: Job<Pictured>,
    weather: Option<(Instant, Weather)>,
    weather_job: Job<Result<Weather, globecraft_data::Error>>,
    failed: Option<Instant>,
    /// The eclipses after a time.
    eclipses: Option<(f64, Vec<Eclipse>)>,
    eclipse_job: Job<(f64, Vec<Eclipse>)>,
    pub(super) shown: Option<Shown>,
    /// The path of the eclipse that is greatest at a time.
    path_job: Job<(f64, Option<Path>)>,
    shade: shadow::Shade,
}

impl SunState {
    /// Asks for what is missing or old, and takes what came. `surface`: the picture with
    /// the spots is wanted, whatever light is chosen.
    fn update(
        &mut self,
        ctx: &egui::Context,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        (tab, surface): (bool, bool),
        unix: f64,
    ) {
        if let Some((light, picture)) = self.picture_job.take() {
            match picture {
                Ok(picture) => {
                    let size = [picture.width() as usize, picture.height() as usize];
                    let colours = ColorImage::from_rgb(size, picture.as_raw());
                    let options = TextureOptions::LINEAR;
                    let texture = ctx.load_texture("the-sun", colours, options);
                    if light == Light::Surface {
                        let now = globecraft_core::math::now_unix();
                        self.surface = Some((now, Arc::new(picture)));
                    }
                    self.picture = Some((light, Instant::now(), texture));
                }
                Err(error) => {
                    globecraft_data::log_line!("the Sun's picture: {error}");
                    self.failed = Some(Instant::now());
                }
            }
        }
        if let Some(weather) = self.weather_job.take() {
            match weather {
                Ok(weather) => self.weather = Some((Instant::now(), weather)),
                Err(error) => {
                    globecraft_data::log_line!("the Sun's weather: {error}");
                    self.failed = Some(Instant::now());
                }
            }
        }
        if let Some((of, path)) = self.path_job.take()
            && let Some(shown) = self.shown.as_mut().filter(|shown| shown.eclipse.unix == of)
        {
            shown.path = path;
        }
        if let Some(list) = self.eclipse_job.take() {
            self.eclipses = Some(list);
        }
        let rests = self.failed.is_some_and(|failed| failed.elapsed() < RETRY);
        let wanted = if tab { self.light } else { Light::Surface };
        let old =
            |of: &(Light, Instant, TextureHandle)| of.0 != wanted || of.1.elapsed() > PICTURE_AGAIN;
        let needed = if tab {
            self.picture.as_ref().is_none_or(old)
        } else {
            surface && self.surface.is_none()
        };
        if needed && !rests && self.picture_job.idle() {
            let done = self.picture_job.begin(ctx);
            runtime.spawn(async move { done((wanted, solar::picture(wanted).await)) });
        }
        if !tab {
            return;
        }
        let old = |of: &(Instant, Weather)| of.0.elapsed() > WEATHER_AGAIN;
        if self.weather.as_ref().is_none_or(old) && !rests && self.weather_job.idle() {
            let done = self.weather_job.begin(ctx);
            runtime.spawn(async move { done(solar::weather().await) });
        }
        let passed = |(from, list): &(f64, Vec<Eclipse>)| {
            let first = list.first().map_or(*from, |eclipse| eclipse.lasts.1);
            unix > first + DAY_SECS || unix < from - LIST_FOR_SECS
        };
        // While an eclipse is on the globe the list stays: it is chosen from there.
        let stays = self.shown.is_some() && self.eclipses.is_some();
        if self.eclipses.as_ref().is_none_or(passed) && !stays && self.eclipse_job.idle() {
            let done = self.eclipse_job.begin(ctx);
            (runtime.handle()).spawn_blocking(move || done((unix, eclipses::next(unix, LISTED))));
        }
    }
}

impl App {
    /// Keeps the Sun's news coming while its tab is open, or the solar system is.
    pub(super) fn update_sun(&mut self, ctx: &egui::Context) {
        let tab = self.settings.workspace.right_is_open(PaneTab::Sun);
        if tab || self.space.open {
            let unix = self.scene_unix();
            (self.sun).update(ctx, &self.runtime, (tab, self.space.open), unix);
        }
    }

    /// Runs `world.sun` and the `sun.*` commands.
    pub(super) fn run_sun(&mut self, command: SunCommand) -> Result<Value, String> {
        Ok(match command {
            SunCommand::Open(p) => {
                let open = self.settings.workspace.right_is_open(PaneTab::Sun);
                let on = p.on.unwrap_or(!open);
                if on {
                    self.settings.workspace.open_right(PaneTab::Sun);
                } else {
                    self.settings.workspace.close_right(PaneTab::Sun);
                    self.sun.shown = None;
                }
                json!({ "on": on })
            }
            SunCommand::Picture(p) => {
                self.sun.light = Light::from_code(&p.light).ok_or("no such light")?;
                self.settings.workspace.open_right(PaneTab::Sun);
                json!({"light": self.sun.light.code()})
            }
            SunCommand::Eclipse(p) => {
                let Some(date) = p.date else {
                    self.sun.shown = None;
                    self.touch();
                    return Ok(json!({}));
                };
                let from = if date.eq_ignore_ascii_case("next") {
                    self.scene_unix()
                } else {
                    parse_iso(&date).ok_or("date must be next or an ISO 8601 date")? - DAY_SECS
                };
                let of_moon = match p.of.as_deref() {
                    None => None,
                    Some("sun") => Some(false),
                    Some("moon") => Some(true),
                    _ => return Err("of must be sun or moon".into()),
                };
                let next = eclipses::next(from, LISTED);
                let eclipse = (next.into_iter())
                    .find(|eclipse| of_moon.is_none_or(|moon| eclipse.lunar == moon))
                    .ok_or("no eclipse found")?;
                self.show_eclipse(eclipse);
                json!({
                    "of": if eclipse.lunar { "moon" } else { "sun" },
                    "kind": format!("{:?}", eclipse.kind).to_lowercase(),
                    "greatest_unix": eclipse.unix,
                    "magnitude": eclipse.magnitude,
                    "lat": eclipse.at.0,
                    "lon": eclipse.at.1,
                })
            }
        })
    }

    /// Puts an eclipse on the globe at its greatest, and flies there.
    fn show_eclipse(&mut self, eclipse: Eclipse) {
        self.go_to_world(Body::Earth);
        let wall = globecraft_core::math::now_unix();
        self.time.set(eclipse.unix, wall);
        self.sun.shown = Some(Shown {
            path: None,
            eclipse,
        });
        // A third of a second's work.
        let done = self.sun.path_job.begin(&self.ctx);
        (self.runtime.handle())
            .spawn_blocking(move || done((eclipse.unix, eclipses::path(&eclipse))));
        self.settings.workspace.open_right(PaneTab::Sun);
        if eclipse.lunar {
            // Half the Earth sees it: whether here too is what one wants to know.
            self.fly_to(self.cam.lat, self.cam.lon, MOON_UP_ALTITUDE_KM);
        } else {
            self.fly_to(eclipse.at.0, eclipse.at.1, SHADOW_ALTITUDE_KM);
        }
        self.touch_by_user();
    }
}
