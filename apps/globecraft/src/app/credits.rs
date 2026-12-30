//! The credits at the bottom right of the globe (roadmap 6.4): one for each source
//! drawn now (the base map, the layers that are on and have data, the user's own
//! layers), in that order. When they do not fit on one line they wrap, a whole
//! credit to a line part, never cut inside one.
use super::App;
use super::globe::{BUILDINGS_CREDIT, OSM_TILES_CREDIT};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect};
use globecraft_core::{camera::Basis, language::Lang, layers::MapLayer};
use globecraft_data::tiles::Provider;

const SEPARATOR: &str = " · ";
const FONT_POINTS: f32 = 11.0;
const MARGIN_POINTS: f32 = 8.0;
const BOTTOM_POINTS: f32 = 6.0;
/// The credits take at most this share of the globe's width, leaving the scale bar
/// at the bottom left free.
const WIDTH_SHARE: f32 = 0.7;
const COLOUR: Color32 = Color32::from_rgba_premultiplied(200, 200, 200, 200);
const SHADOW: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 170);

/// Packs the credits into lines no wider than `max`, joined by " · " within a line.
/// A credit wider than `max` on its own gets a line to itself.
fn pack(credits: &[String], width: impl Fn(&str) -> f32, max: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for credit in credits {
        match lines.last_mut() {
            Some(line) if width(&format!("{line}{SEPARATOR}{credit}")) <= max => {
                line.push_str(SEPARATOR);
                line.push_str(credit);
            }
            _ => lines.push(credit.clone()),
        }
    }
    lines
}

/// The height of one line of credits.
fn row_height(painter: &egui::Painter, font: &FontId) -> f32 {
    painter
        .layout_no_wrap("Ag".to_owned(), font.clone(), COLOUR)
        .size()
        .y
}

/// Below this altitude the regional terrain models under the view centre are credited:
/// their tiles start at zoom `REGIONAL_TERRAIN_CREDIT_ZOOM`, about 5 km across.
const REGIONAL_TERRAIN_CREDIT_ALTITUDE_KM: f64 = 60.0;
const REGIONAL_TERRAIN_CREDIT_ZOOM: u8 = 13;
/// The Seafloor's source (Open Waters Seascape, CC BY 4.0).
const SEAFLOOR_CREDIT: &str = "© Open Waters";

impl App {
    /// The regional terrain models in use under the view centre: none from high up, where
    /// their tiles are not asked for.
    fn regional_terrain_in_view(&self) -> impl Iterator<Item = Provider> {
        let near = self.terrain_active() && self.cam.alt <= REGIONAL_TERRAIN_CREDIT_ALTITUDE_KM;
        let n = f64::from(1u32 << REGIONAL_TERRAIN_CREDIT_ZOOM);
        let x = ((self.cam.lon + 180.0) / 360.0 * n).clamp(0.0, n - 1.0) as u32;
        let y = ((1.0 - self.cam.lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n)
            .clamp(0.0, n - 1.0) as u32;
        globecraft_data::tiles::regional::sources().filter(move |source| {
            near && self.settings.layers.regional_terrain_off.on(*source)
                && source.source().covers(REGIONAL_TERRAIN_CREDIT_ZOOM, x, y)
        })
    }

    /// The names of the terrain and building models the view shows (the legend's list).
    pub(super) fn models_in_view(&self, lg: Lang) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = self
            .regional_terrain_in_view()
            .map(|source| source.name(lg))
            .collect();
        if self.explorer.on_earth()
            && self.layer(MapLayer::Buildings)
            && let Some(models) = &self.map_data.buildings.models_current
        {
            names.extend(models.sources().map(|source| lg.text(source.name_key)));
            if models.tiles.iter().any(|tile| tile.facade.is_some()) {
                names.push(lg.text("buildings-model-photos"));
            }
        }
        names
    }

    fn regional_terrain_credits(&self, lg: Lang) -> Vec<String> {
        self.regional_terrain_in_view()
            .map(|source| source.attribution(lg).to_owned())
            .fold(Vec::new(), |mut credits, credit| {
                // A region's flights share one credit.
                if !credits.contains(&credit) {
                    credits.push(credit);
                }
                credits
            })
    }

    /// Every source drawn now, each credited once, the base map first.
    pub(super) fn map_credits(&self, lg: Lang, basis: &Basis, rect: Rect) -> Vec<String> {
        if let Some(world) = self.world() {
            let maps = globecraft_data::tiles::worlds::credit(world).unwrap_or_default();
            return vec![
                maps.to_owned(),
                globecraft_data::world_names::CREDIT.to_owned(),
            ];
        }
        let mut credits: Vec<String> = Vec::new();
        let mut base = self.settings.layers.basemap.attribution(lg).to_string();
        if self.settings.layers.basemap == Provider::Wayback
            && let Some(release) = self.wayback.releases.get(self.wayback.index)
        {
            base = lg.format(
                "wayback-snapshot-attribution",
                &[
                    ("attribution", base.into()),
                    ("date", release.date.as_str().into()),
                ],
            );
        }
        // The plain basemap shows no one's work.
        if !base.is_empty() {
            credits.push(base);
        }
        let earth = self.explorer.on_earth();
        if self.terrain_active() {
            credits.push(Provider::TerrainDem.attribution(lg).to_owned());
        }
        credits.extend(self.regional_terrain_credits(lg));
        if self.terrain_active() && self.settings.layers.seafloor {
            credits.push(SEAFLOOR_CREDIT.to_owned());
        }
        if self.layer(MapLayer::NightLights) {
            credits.push(self.night_lights_credit(lg));
        }
        // The sun's glint comes from Matt Eason's water map (EUMETSAT data).
        if earth && self.layer(MapLayer::Sunlight) && self.live.maps.water_map().is_some() {
            credits.push(lg.text("glint-credit").to_owned());
        }
        // The polar caps show NASA's imagery past the Mercator limit (Earth
        // Yesterday's day there is credited with it).
        if earth
            && self.polar_day().is_none()
            && globecraft_render::polar::under(self.effective_provider())
            && globecraft_render::polar::shows_polar_cap(
                basis,
                rect.width() as usize,
                rect.height() as usize,
            )
        {
            credits.push(lg.text("polar-imagery-attribution").to_owned());
        }
        let transport_drawn = (self.map_data_shown()
            && self.cam.alt <= globecraft_data::transport::MAX_ALTITUDE_KM)
            || (self.layer(MapLayer::Roads)
                && self.cam.alt <= globecraft_data::roads::MAX_ALTITUDE_KM);
        if (self.uses_border_tiles() && self.borders.loader.has_osm_tiles()) || transport_drawn {
            // The tiles are cut from OpenFreeMap's planet build (OpenMapTiles schema).
            credits.push(OSM_TILES_CREDIT.to_owned());
        }
        if earth
            && self.layer(MapLayer::Buildings)
            && self.cam.alt <= globecraft_data::buildings::MAX_ALTITUDE_KM
            && self.map_data.buildings.current.is_some()
        {
            credits.push(BUILDINGS_CREDIT.to_owned());
        }
        // The national models whose buildings show.
        if earth
            && self.layer(MapLayer::Buildings)
            && let Some(models) = &self.map_data.buildings.models_current
        {
            credits.extend(models.sources().map(|source| source.credit.to_owned()));
        }
        if earth
            && self.layer(MapLayer::StreetPhotos)
            && self.cam.alt <= globecraft_data::street_photos::coverage::MAX_ALTITUDE_KM
            && !self.map_data.photos.current.is_empty()
        {
            credits.push(lg.text("street-photos-credit").to_owned());
        }
        if earth
            && self.layer(MapLayer::CommonsPhotos)
            && self.map_data.photos.tiles.commons().is_some()
        {
            credits.push(lg.text("commons-photos-credit").to_owned());
        }
        if earth && self.layer(MapLayer::SeaNames) && self.live.marine_names.names().is_some() {
            credits.push(lg.text("sea-names-credit").to_owned());
        }
        if self.layer(MapLayer::TimeZones) && self.live.time_zones.zones().is_some() {
            credits.push(lg.text("timezones-credit").to_owned());
        }
        // The clouds' and the radar's source (and its time) with their credits.
        let (clouds, radar) = (self.layer(MapLayer::Clouds), self.layer(MapLayer::Radar));
        if earth && (clouds || radar) {
            credits.extend(
                self.live
                    .maps
                    .status(clouds, radar, lg)
                    .lines()
                    .map(str::to_owned),
            );
            if clouds {
                credits.push(lg.text("live-cloud-credit").to_owned());
            }
            if radar {
                credits.push(lg.text("live-radar-credit").to_owned());
            }
        }
        if self.layer(MapLayer::Cyclones)
            && self
                .live
                .cyclones
                .storms()
                .is_some_and(|storms| !storms.storms.is_empty())
        {
            credits.push(lg.text("cyclones-credit").to_owned());
        }
        if self.layer(MapLayer::AirQuality)
            && self
                .live
                .air_quality
                .readings()
                .is_some_and(|readings| !readings.readings.is_empty())
        {
            credits.push(lg.text("air-quality-credit").to_owned());
        }
        if self.layer(MapLayer::PointClouds)
            && self
                .live
                .point_clouds
                .cloud()
                .is_some_and(|cloud| !cloud.points.is_empty())
        {
            credits.push(lg.text("point-clouds-credit").to_owned());
        }
        if self.layer(MapLayer::Lightning)
            && self
                .live
                .lightning
                .flashes()
                .is_some_and(|flashes| !flashes.flashes.is_empty())
        {
            credits.push(lg.text("lightning-credit").to_owned());
        }
        if self.layer(MapLayer::Aurora) && self.live.aurora.grid().is_some() {
            credits.push(lg.text("aurora-credit").to_owned());
        }
        if earth
            && ((self.layer(MapLayer::Wind) && self.live.wind.has_field())
                || (self.layer(MapLayer::Temperature) && self.live.temperature.has_field())
                || (self.layer(MapLayer::Pressure) && self.live.pressure.has_field())
                || (self.layer(MapLayer::Precipitation) && self.live.precipitation.has_field()))
        {
            credits.push(lg.text("gfs-credit").to_owned());
        }
        // The live objects, while there are some to show.
        if earth
            && self.layer(MapLayer::Flights)
            && !self.live.aircraft.snapshot().aircraft.is_empty()
        {
            credits.push(lg.text("aircraft-credit").to_owned());
        }
        if earth && self.layer(MapLayer::Vessels) {
            credits.extend(self.live.vessels.credits(lg));
        }
        if earth && self.layer(MapLayer::Webcams) {
            credits.extend(self.webcam_credits());
        }
        if earth && self.layer(MapLayer::Satellites) && !self.live.satellites.snapshot().is_empty()
        {
            credits.push(lg.text("satellites-credit").to_owned());
        }
        if earth
            && self.layer(MapLayer::Traffic)
            && !self
                .keys
                .get(globecraft_data::keys::TOMTOM)
                .trim()
                .is_empty()
        {
            credits.push(lg.text("traffic-credit").to_owned());
        }
        // Credits of the layers the user added, as their licences ask.
        if earth {
            credits.extend(
                self.settings
                    .user_layers
                    .iter()
                    .filter(|layer| layer.visible && !layer.attribution.is_empty())
                    .map(|layer| layer.attribution.clone()),
            );
        }
        if self.frame.renderer.displayed_sky {
            credits.push(lg.text("sky-short-credit").to_owned());
        }
        credits.dedup();
        credits
    }

    /// The credits, right-aligned at the bottom right, wrapped upward. Where they stand.
    pub(super) fn paint_credits(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        credits: &[String],
    ) -> Rect {
        let font = FontId::proportional(FONT_POINTS * self.settings.map_scale);
        let width = |text: &str| {
            painter
                .layout_no_wrap(text.to_owned(), font.clone(), COLOUR)
                .size()
                .x
        };
        let lines = pack(credits, width, rect.width() * WIDTH_SHARE);
        let line_height = row_height(painter, &font);
        let right = rect.right() - MARGIN_POINTS;
        let mut bottom = rect.bottom() - BOTTOM_POINTS;
        let mut taken = Rect::NOTHING;
        let shadow = egui::vec2(1.0, 1.0) * self.settings.map_scale;
        for line in lines.iter().rev() {
            // A dark copy below keeps them readable over ice and cloud.
            painter.text(
                Pos2::new(right, bottom) + shadow,
                Align2::RIGHT_BOTTOM,
                line,
                font.clone(),
                SHADOW,
            );
            taken |= painter.text(
                Pos2::new(right, bottom),
                Align2::RIGHT_BOTTOM,
                line,
                font.clone(),
                COLOUR,
            );
            bottom -= line_height;
        }
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn credits(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn credits_share_a_line_while_they_fit() {
        let width = |text: &str| text.chars().count() as f32;
        let lines = pack(&credits(&["Esri", "NASA", "CelesTrak"]), width, 40.0);
        assert_eq!(lines, ["Esri · NASA · CelesTrak"]);
    }

    #[test]
    fn credits_wrap_whole_and_a_long_one_keeps_its_own_line() {
        let width = |text: &str| text.chars().count() as f32;
        let lines = pack(
            &credits(&["Esri", "NASA", "a credit far too long", "OpenSky"]),
            width,
            12.0,
        );
        assert_eq!(lines, ["Esri · NASA", "a credit far too long", "OpenSky"]);
    }
}
