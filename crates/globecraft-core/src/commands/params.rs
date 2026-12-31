//! Typed command parameters. A command's parameters arrive as JSON (from the assistant,
//! a widget, a menu or a view link); each command reads them into its own struct once,
//! before it runs, so a handler names its parameters as fields the compiler checks.
//!
//! Reading is lenient where a person or a model is likely to be loose: a number may
//! come as text (`"12.5"`), text is trimmed, and a switch or a whole number of the
//! wrong type counts as not given. A missing required parameter, or a number that is
//! not one, is an error naming the parameter.
//!
//! The catalog's JSON Schema text (what the assistant reads) stays hand-written; a test
//! checks that each struct has exactly the schema's parameters, required where the
//! schema requires them.
use serde_json::Value;

/// A command's parameters, read from JSON.
pub trait Params: Sized {
    /// Each parameter's name and whether it must be given, in declaration order.
    const FIELDS: &'static [(&'static str, bool)];
    fn read(params: &Value) -> Result<Self, String>;
}

/// One parameter: a value of type `T` that must be given, or an `Option<T>` that may not.
pub trait Field: Sized {
    const REQUIRED: bool;
    fn read(value: Option<&Value>, key: &str) -> Result<Self, String>;
}

/// A value a parameter can hold: `None` when it is absent or null (or, for the types
/// that say so, of another type).
pub trait Param: Sized {
    fn read(value: &Value, key: &str) -> Result<Option<Self>, String>;
}

impl<T: Param> Field for Option<T> {
    const REQUIRED: bool = false;
    fn read(value: Option<&Value>, key: &str) -> Result<Self, String> {
        match value {
            None | Some(Value::Null) => Ok(None),
            Some(value) => T::read(value, key),
        }
    }
}

macro_rules! required_fields {
    ($($ty:ty),*) => {$(
        impl Field for $ty {
            const REQUIRED: bool = true;
            fn read(value: Option<&Value>, key: &str) -> Result<Self, String> {
                <Option<$ty> as Field>::read(value, key)?
                    .ok_or_else(|| format!("{key} is required"))
            }
        }
    )*};
}
required_fields!(f64, bool, String, u64, i64, TimeValue, Identifier);

/// A finite number, also written as text.
impl Param for f64 {
    fn read(value: &Value, key: &str) -> Result<Option<Self>, String> {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
            .filter(|number| number.is_finite())
            .map(Some)
            .ok_or_else(|| format!("{key} must be a number"))
    }
}

/// `true` or `false`; anything else counts as not given.
impl Param for bool {
    fn read(value: &Value, _key: &str) -> Result<Option<Self>, String> {
        Ok(value.as_bool())
    }
}

/// Text, trimmed; anything else counts as not given.
impl Param for String {
    fn read(value: &Value, _key: &str) -> Result<Option<Self>, String> {
        Ok(value.as_str().map(|text| text.trim().to_owned()))
    }
}

/// A whole number from 0; anything else counts as not given.
impl Param for u64 {
    fn read(value: &Value, _key: &str) -> Result<Option<Self>, String> {
        Ok(value.as_u64())
    }
}

/// A whole number; anything else counts as not given.
impl Param for i64 {
    fn read(value: &Value, _key: &str) -> Result<Option<Self>, String> {
        Ok(value.as_i64())
    }
}

/// An identifier such as a catalogue number: text, or a whole number from 0 (kept as
/// its digits); anything else counts as not given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identifier(pub String);

impl Param for Identifier {
    fn read(value: &Value, _key: &str) -> Result<Option<Self>, String> {
        Ok(value
            .as_str()
            .map(|text| text.trim().to_owned())
            .or_else(|| value.as_u64().map(|number| number.to_string()))
            .map(Self))
    }
}

/// A moment as given: text (`now` or a date) or a number (seconds since 1970).
#[derive(Clone, Debug, PartialEq)]
pub enum TimeValue {
    Text(String),
    Number(f64),
}

impl Param for TimeValue {
    fn read(value: &Value, key: &str) -> Result<Option<Self>, String> {
        match value {
            Value::String(text) => Ok(Some(Self::Text(text.trim().to_owned()))),
            Value::Number(number) => number
                .as_f64()
                .map(|n| Some(Self::Number(n)))
                .ok_or_else(|| format!("{key} must be a number")),
            _ => Err(format!(
                "give a {key}: now, an ISO 8601 date or seconds since 1970"
            )),
        }
    }
}

/// Declares a parameter struct: each field is read from the JSON key of its name.
macro_rules! params {
    ($(
        $(#[$meta:meta])*
        pub struct $name:ident { $( $(#[$field_meta:meta])* pub $field:ident : $ty:ty ),* $(,)? }
    )*) => {$(
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $( $(#[$field_meta])* pub $field: $ty ),* }

        impl Params for $name {
            const FIELDS: &'static [(&'static str, bool)] =
                &[$( (stringify!($field), <$ty as Field>::REQUIRED) ),*];
            fn read(params: &Value) -> Result<Self, String> {
                Ok(Self {
                    $( $field: Field::read(params.get(stringify!($field)), stringify!($field))? ),*
                })
            }
        }
    )*};
}

params! {
    /// A switch: `on` when given, else the opposite of what it is.
    pub struct Switch {
        pub on: Option<bool>,
    }

    /// A point on the globe, in degrees.
    pub struct Position {
        pub lat: f64,
        pub lon: f64,
    }

    /// `camera.flyTo`
    pub struct FlyTo {
        pub lat: f64,
        pub lon: f64,
        pub altitude_km: Option<f64>,
        pub heading_deg: Option<f64>,
        pub tilt_deg: Option<f64>,
    }

    /// `camera.set`
    pub struct CameraSet {
        pub lat: Option<f64>,
        pub lon: Option<f64>,
        pub altitude_km: Option<f64>,
        pub heading_deg: Option<f64>,
        pub tilt_deg: Option<f64>,
    }

    /// `camera.tilt`
    pub struct Tilt {
        pub tilt_deg: Option<f64>,
        pub step: Option<f64>,
    }

    /// `camera.fieldOfView`
    pub struct FieldOfView {
        pub degrees: f64,
    }

    /// `camera.lookAround`
    pub struct LookAround {
        pub turn_deg: Option<f64>,
        pub raise_deg: Option<f64>,
    }

    /// `search.place`
    pub struct SearchPlace {
        /// Without one (the ribbon's button), the search box takes the focus.
        pub query: Option<String>,
        pub fly: Option<bool>,
    }

    /// `places.addAtCenter`
    pub struct PlaceText {
        pub name: Option<String>,
        pub description: Option<String>,
    }

    /// `places.add`
    pub struct AddPlace {
        pub lat: f64,
        pub lon: f64,
        pub name: Option<String>,
        pub description: Option<String>,
        pub folder: Option<String>,
    }

    /// `places.addFolder`, `places.addPath`, `places.addPolygon` and `places.editPoints`:
    /// a name, optional.
    pub struct AddFolder {
        pub name: Option<String>,
    }

    /// `tour.goToStop`, `tour.updateStop`, `tour.removeStop`: a stop (from 1) of the
    /// named or selected tour.
    pub struct TourStopRef {
        pub stop: u64,
        pub name: Option<String>,
    }

    /// `tour.play`: the named or selected tour, from its first stop or stop `from`;
    /// from the start its pre-render plays when it has one, unless `live`.
    pub struct PlayTour {
        pub name: Option<String>,
        pub from: Option<u64>,
        pub live: Option<bool>,
    }

    /// `tour.prerender`: the named or selected tour at `fps` frames a second.
    pub struct PrerenderTour {
        pub name: Option<String>,
        pub fps: Option<f64>,
    }

    /// `tour.exportMovie`: the named or selected tour as a movie file.
    pub struct ExportTourMovie {
        pub name: Option<String>,
        pub path: Option<String>,
        pub fps: Option<f64>,
    }

    /// `tour.addStop`: the view now, after stop `after` (0: first; none: last).
    pub struct AddTourStop {
        pub after: Option<u64>,
        pub name: Option<String>,
    }

    /// `tour.moveStop`
    pub struct MoveTourStop {
        pub stop: u64,
        pub to: u64,
        pub name: Option<String>,
    }

    /// `tour.timeStop`: the flight to a stop and the pause there (seconds).
    pub struct TimeTourStop {
        pub stop: u64,
        pub fly_secs: Option<f64>,
        pub wait_secs: Option<f64>,
        pub name: Option<String>,
    }

    /// `places.remove`: a place or folder; the selected one without a name.
    pub struct RemovePlace {
        pub name: Option<String>,
    }

    /// `places.move`: a placemark to a new place; the selected one without a name.
    pub struct MovePlace {
        pub lat: f64,
        pub lon: f64,
        pub name: Option<String>,
    }

    /// `places.style`: a path's look; colours as `#rrggbb` or `#rrggbbaa`; a picture
    /// on the ground's opacity (0 … 1); a placemark's `color`, `scale`, `icon` (a file
    /// or an address, empty for a dot), `label` colour and `label_scale`.
    pub struct PlaceStyle {
        pub name: Option<String>,
        pub line: Option<String>,
        pub width: Option<f64>,
        pub fill: Option<String>,
        pub opacity: Option<f64>,
        pub color: Option<String>,
        pub scale: Option<f64>,
        pub icon: Option<String>,
        pub label: Option<String>,
        pub label_scale: Option<f64>,
    }

    /// `places.transformOverlay`: a picture on the ground moved (its centre to `lat`,
    /// `lon`), made `scale` times as large and turned `rotate_deg` counter-clockwise.
    pub struct TransformOverlay {
        pub name: Option<String>,
        pub lat: Option<f64>,
        pub lon: Option<f64>,
        pub scale: Option<f64>,
        pub rotate_deg: Option<f64>,
    }

    /// `ruler.volume`: earth over and under the plane of the ruler's shape's edge
    /// (`edge`), or a `level`.
    pub struct RulerVolume {
        pub base: Option<String>,
        pub level_m: Option<f64>,
    }

    /// `places.addAddresses`: a table's file, the columns of its addresses and names, and
    /// whether to begin at once.
    pub struct AddAddresses {
        pub path: Option<String>,
        pub columns: Option<String>,
        pub name_column: Option<String>,
        pub start: Option<bool>,
    }

    /// `places.addModel`: a 3D model's file or web address (a file chosen in a dialog
    /// without one) and its name.
    pub struct AddModel {
        pub path: Option<String>,
        pub name: Option<String>,
    }

    /// `places.transformModel`: a 3D model moved, turned, scaled or raised; `height_from`
    /// is `on_ground`, `ground` or `sea`.
    pub struct TransformModel {
        pub name: Option<String>,
        pub lat: Option<f64>,
        pub lon: Option<f64>,
        pub heading_deg: Option<f64>,
        pub tilt_deg: Option<f64>,
        pub roll_deg: Option<f64>,
        pub scale: Option<f64>,
        pub height_m: Option<f64>,
        pub height_from: Option<String>,
    }

    /// `file.poster`: a poster's title (the Poster dialog without one), file type
    /// (`png` or `pdf`) and size (`normal`, `plus` or `pro`).
    pub struct Poster {
        pub title: Option<String>,
        pub format: Option<String>,
        pub quality: Option<String>,
    }

    /// `camera.walk`: where from, or how far on.
    pub struct Walk {
        pub lat: Option<f64>,
        pub lon: Option<f64>,
        pub heading_deg: Option<f64>,
        pub ahead_m: Option<f64>,
        pub right_m: Option<f64>,
        pub turn_deg: Option<f64>,
        pub on: Option<bool>,
    }

    /// `camera.fly`: which aircraft, where from, and what its pilot does.
    pub struct Fly {
        pub aircraft: Option<String>,
        pub start: Option<String>,
        pub lat: Option<f64>,
        pub lon: Option<f64>,
        pub heading_deg: Option<f64>,
        pub height_m: Option<f64>,
        pub throttle: Option<f64>,
        pub back: Option<f64>,
        pub right: Option<f64>,
        pub on: Option<bool>,
    }

    /// `camera.follow`: the craft (`flight` or `satellite`; the selected plane first)
    /// and the view (`behind`, or `cockpit` for a plane).
    pub struct Follow {
        pub target: Option<String>,
        pub view: Option<String>,
    }

    /// `ruler.lineOfSight`: an eye this high over the ruler's first point (metres).
    pub struct LineOfSight {
        pub eye_m: Option<f64>,
    }

    /// `places.viewshed`: what an eye this high over the named or selected placemark
    /// sees, out to a radius.
    pub struct ViewshedParams {
        pub name: Option<String>,
        pub eye_m: Option<f64>,
        pub radius_km: Option<f64>,
    }

    /// `places.addLink`: a network link's address (the Network Link dialog without
    /// one), name and seconds between loads.
    pub struct AddLink {
        pub url: Option<String>,
        pub name: Option<String>,
        pub refresh_secs: Option<f64>,
    }

    /// `places.refreshLink`: the named network link, or the selected one.
    pub struct RefreshLink {
        pub name: Option<String>,
    }

    /// `places.addOverlay`: a picture's file or web address (a file chosen in a
    /// dialog without one), and a name.
    pub struct AddOverlay {
        pub path: Option<String>,
        pub name: Option<String>,
    }

    /// `places.flyTo`
    pub struct PlaceName {
        pub name: String,
    }

    /// `places.export`
    pub struct ExportPlaces {
        pub path: Option<String>,
        pub format: Option<String>,
    }

    /// `ruler.addPoint`
    pub struct AddPoint {
        pub lat: f64,
        pub lon: f64,
        pub new_path: Option<bool>,
    }

    /// `ruler.unit`
    pub struct SetRulerUnit {
        pub unit: String,
    }

    /// `view.openLink`
    pub struct OpenLink {
        pub link: String,
    }

    /// `file.screenshot`
    pub struct Screenshot {
        pub quality: Option<String>,
    }

    /// `file.screenshotQuality`
    pub struct SetScreenshotQuality {
        pub quality: String,
    }

    /// `data.add`
    pub struct AddData {
        pub preset: Option<String>,
        pub url: Option<String>,
        pub kind: Option<String>,
        pub layers: Option<String>,
        pub format: Option<String>,
        pub refresh_minutes: Option<u64>,
        pub size_by: Option<String>,
        pub max_zoom: Option<u64>,
        pub name: Option<String>,
        pub attribution: Option<String>,
    }

    /// `data.search`
    pub struct DataSearch {
        pub query: Option<String>,
    }

    /// `data.services`
    pub struct LookAtService {
        pub address: Option<String>,
        pub query: Option<String>,
    }

    /// `data.source`
    pub struct ShowSource {
        pub preset: String,
        pub visible: Option<bool>,
    }

    /// `data.terrain`: a regional terrain model used or not.
    pub struct SwitchTerrainSource {
        pub source: String,
        pub on: Option<bool>,
    }

    /// `data.buildings`: a national 3D building model used or not.
    pub struct SwitchBuildingModel {
        pub source: String,
        pub on: Option<bool>,
    }

    /// `data.show`
    pub struct ShowData {
        pub id: u64,
        pub visible: Option<bool>,
    }

    /// `data.opacity`
    pub struct DataOpacity {
        pub id: u64,
        pub opacity: f64,
    }

    /// `data.move`
    pub struct MoveData {
        pub id: u64,
        pub direction: Option<String>,
    }

    /// `offline.save`
    pub struct SaveRegion {
        pub name: Option<String>,
        pub radius_km: Option<f64>,
        pub buildings: Option<bool>,
        pub models: Option<bool>,
        pub lat: Option<f64>,
        pub lon: Option<f64>,
    }

    /// `data.zoomTo`, `data.remove` and the `offline.*` commands on one region
    pub struct DataId {
        pub id: u64,
    }

    /// `layer.basemap`
    pub struct SetBasemap {
        pub basemap: String,
    }

    /// `layer.waybackRelease`
    pub struct WaybackRelease {
        pub date: Option<String>,
        pub step: Option<i64>,
    }

    /// `layer.waybackCompare`
    pub struct WaybackCompare {
        pub enabled: Option<bool>,
        pub date: Option<String>,
        pub left_date: Option<String>,
        pub swap: Option<bool>,
        pub step: Option<i64>,
        pub split: Option<f64>,
    }

    /// `layer.lidarView`
    pub struct LidarView {
        pub enabled: Option<bool>,
        pub colours: Option<String>,
        pub ground_only: Option<bool>,
        pub split: Option<f64>,
        pub full: Option<bool>,
        pub swap: Option<bool>,
    }

    /// `layer.show`
    pub struct ShowLayer {
        pub layer: String,
        pub visible: Option<bool>,
    }

    /// `layer.windHeight`
    pub struct SetWindHeight {
        pub height: String,
    }

    /// `layer.cloudResolution`
    pub struct CloudResolution {
        pub pixels: u64,
    }

    /// `layer.opacity`
    pub struct LayerOpacity {
        pub layer: String,
        pub opacity: f64,
    }

    /// `layer.solo`
    pub struct SoloLayer {
        pub layer: Option<String>,
    }

    /// `layer.terrainExaggeration`
    pub struct Amount {
        pub value: f64,
    }

    /// `layer.stateAltitude`
    pub struct StateAltitude {
        pub km: f64,
    }

    /// `world.earthModel`
    pub struct SetEarthModel {
        pub model: String,
    }

    /// `world.body`
    pub struct SetBody {
        pub body: String,
    }

    /// `world.find`
    pub struct FindOnWorld {
        pub name: String,
        pub body: Option<String>,
    }

    /// `world.select`
    pub struct SelectOnWorld {
        pub name: Option<String>,
    }

    /// `world.show`
    pub struct ShowOnWorld {
        pub what: String,
        pub on: Option<bool>,
    }

    /// `space.find`
    pub struct FindInSpace {
        pub name: String,
    }

    /// `space.select`
    pub struct SelectInSpace {
        pub id: Option<String>,
    }

    /// `space.look`
    pub struct LookInSpace {
        pub center: Option<String>,
        pub along: Option<f64>,
        pub over: Option<f64>,
        pub distance_au: Option<f64>,
    }

    /// `space.show`
    pub struct ShowInSpace {
        pub what: String,
        pub on: Option<bool>,
    }

    /// `sun.picture`
    pub struct SunPicture {
        pub light: String,
    }

    /// `sun.eclipse`
    pub struct ShowEclipse {
        pub date: Option<String>,
        pub of: Option<String>,
    }

    /// `sun.eclipses`
    pub struct ListEclipses {
        pub year: Option<i64>,
        pub sun: Option<bool>,
        pub moon: Option<bool>,
        pub whole: Option<bool>,
        pub here: Option<bool>,
    }

    /// `world.sky`
    pub struct OpenSky {
        pub on: Option<bool>,
        pub lat: Option<f64>,
        pub lon: Option<f64>,
    }

    /// `sky.find`
    pub struct FindInSky {
        pub name: String,
    }

    /// `sky.select`
    pub struct SelectInSky {
        pub id: Option<String>,
    }

    /// `sky.look`
    pub struct LookInSky {
        pub bearing: Option<f64>,
        pub up: Option<f64>,
        pub field: Option<f64>,
    }

    /// `sky.lightPollution`
    pub struct SkyLight {
        pub bortle: u64,
    }

    /// `info.data`
    pub struct DataInView {
        pub layer: Option<String>,
        pub limit: Option<u64>,
    }

    /// `assistant.resume`
    pub struct ChatId {
        pub id: u64,
    }

    /// `assistant.forget`
    pub struct SomeChat {
        pub id: Option<u64>,
    }

    /// `ui.pane.assistant`
    pub struct AskAssistant {
        pub ask: Option<String>,
    }

    /// `flight.select`
    pub struct SelectFlight {
        pub hex: String,
        pub callsign: Option<String>,
    }

    /// `satellite.select`
    pub struct SelectSatellite {
        pub norad: Identifier,
    }

    /// `vessel.select`: a ship by its MMSI.
    pub struct SelectVessel {
        pub mmsi: Identifier,
    }

    /// `airport.board`: an airport by its IATA or ICAO code.
    pub struct AirportBoard {
        pub code: String,
    }

    /// `photo.select`
    pub struct SelectPhoto {
        pub source: String,
        pub id: String,
    }

    /// `photo.step`
    pub struct StepPhoto {
        pub direction: String,
    }

    /// `photo.near`: the place to look around from.
    pub struct PhotoPlace {
        pub lat: f64,
        pub lon: f64,
    }

    /// `photo.walk`: a direction (degrees clockwise from north), and how far.
    pub struct WalkPhoto {
        pub bearing_deg: f64,
        pub metres: Option<f64>,
    }

    /// `photo.date`: the day whose photo of the same spot to show.
    pub struct PhotoDate {
        pub date: Option<String>,
    }

    /// `photo.lookAt`: the place to see, and its name.
    pub struct PhotoTarget {
        pub lat: f64,
        pub lon: f64,
        pub name: Option<String>,
    }

    /// `photo.drive`: driving along by itself.
    pub struct DrivePhotos {
        pub on: Option<bool>,
        pub line: Option<bool>,
        pub speed: Option<i64>,
    }

    /// `photo.filter`: which photos show.
    pub struct FilterPhotos {
        pub round_only: Option<bool>,
        pub since_year: Option<i64>,
    }

    /// `photo.save`: what of the photo.
    pub struct SavePhoto {
        pub whole: Option<bool>,
    }

    /// `photo.addOwn`: a picture's file; left out, a dialog asks.
    pub struct OwnPhotoFile {
        pub path: Option<String>,
    }

    /// `photo.placeOwn`
    pub struct PlaceOwnPhoto {
        pub id: String,
        pub lat: f64,
        pub lon: f64,
        pub heading_deg: Option<f64>,
    }

    /// `photo.removeOwn`
    pub struct OwnPhotoId {
        pub id: String,
    }

    /// `view.googleMaps`: a place, and which way to look there.
    pub struct GoogleMapsPlace {
        pub lat: Option<f64>,
        pub lon: Option<f64>,
        pub heading_deg: Option<f64>,
    }

    /// `webcam.select`: a camera by its service and id, and which of its views.
    pub struct SelectWebcam {
        pub source: String,
        pub id: String,
        pub view: Option<u64>,
    }

    /// `webcam.source`: a webcam service shown or not.
    pub struct SwitchWebcamSource {
        pub source: String,
        pub on: Option<bool>,
    }

    /// `time.set`
    pub struct SetTime {
        pub time: TimeValue,
    }

    /// `time.loop`
    pub struct TimeLoop {
        pub from: Option<TimeValue>,
        pub to: Option<TimeValue>,
    }

    /// `time.exportMovie`: the timeline's loop as a movie file.
    pub struct ExportTimeMovie {
        pub path: Option<String>,
        pub fps: Option<f64>,
    }

    /// `time.step` and `time.window`
    pub struct Hours {
        pub hours: f64,
    }

    /// `time.range`
    pub struct Days {
        pub days: f64,
    }

    /// `time.play`
    pub struct Play {
        pub hours_per_second: Option<f64>,
    }

    /// `time.speed`
    pub struct SetSpeed {
        pub hours_per_second: f64,
    }

    /// `ui.pane.side`
    pub struct SetPaneSide {
        pub side: Option<String>,
    }

    /// `ui.pane.moveTab`
    pub struct MovePaneTab {
        pub tab: String,
        pub to: u64,
    }

    /// `ui.key`
    pub struct ServiceKey {
        pub service: String,
    }

    /// `ui.navigatorStyle`
    pub struct SetNavigatorStyle {
        pub style: String,
    }

    /// `ui.ribbon.pin`
    pub struct PinRibbonTool {
        pub group: String,
        pub tool: String,
        pub on: Option<bool>,
    }

    /// `ui.quickTools.pin`
    pub struct PinQuickTool {
        pub tool: String,
        pub on: Option<bool>,
    }

    /// `ui.shortcut.edit`
    pub struct ToolName {
        pub tool: String,
    }

    /// `ui.shortcut.set`
    pub struct SetShortcut {
        pub tool: String,
        pub keys: Option<String>,
    }

    /// `app.quit`: what happens to unsaved places; asked when not given.
    pub struct QuitChoice {
        pub places: Option<String>,
    }

    /// `ui.theme`
    pub struct SetTheme {
        pub theme: String,
    }

    /// `settings.units`
    pub struct SetUnits {
        pub units: String,
    }

    /// `settings.experience`
    pub struct SetExperience {
        pub level: String,
    }

    /// `settings.coordinateFormat`
    pub struct SetCoordinateFormat {
        pub format: String,
    }

    /// `settings.language`
    pub struct SetLanguage {
        pub language: String,
    }

    /// `style.line`
    pub struct LineStyle {
        pub line: String,
        pub color: Option<String>,
        pub width: Option<f64>,
        pub dash: Option<String>,
    }

    /// `style.labelSize`
    pub struct LabelSize {
        pub label: String,
        pub size: f64,
    }
}

impl Switch {
    /// `on` when given, else the opposite of `current`.
    pub fn toggled(&self, current: bool) -> bool {
        self.on.unwrap_or(!current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parameters_read_leniently_and_name_what_is_wrong() {
        let fly = FlyTo::read(&json!({"lat": "47.5 ", "lon": 9, "tilt_deg": null})).unwrap();
        assert_eq!((fly.lat, fly.lon, fly.tilt_deg), (47.5, 9.0, None));
        assert_eq!(
            FlyTo::read(&json!({"lat": 1})).unwrap_err(),
            "lon is required"
        );
        assert_eq!(
            FlyTo::read(&json!({"lat": "north", "lon": 1})).unwrap_err(),
            "lat must be a number"
        );
        assert_eq!(
            FlyTo::read(&json!({"lat": 1, "lon": 2, "altitude_km": true})).unwrap_err(),
            "altitude_km must be a number"
        );
        // Text is trimmed; a switch or text of another type counts as not given.
        let search = SearchPlace::read(&json!({"query": " Lindau ", "fly": "yes"})).unwrap();
        assert_eq!(
            (search.query.as_deref(), search.fly),
            (Some("Lindau"), None)
        );
        assert_eq!(SearchPlace::read(&json!({"query": 5})).unwrap().query, None);
        assert_eq!(
            PlaceName::read(&json!({"name": 5})).unwrap_err(),
            "name is required"
        );
        // Whole numbers: a negative id or a fraction is not one.
        assert_eq!(DataId::read(&json!({"id": 3})).unwrap().id, 3);
        assert!(DataId::read(&json!({"id": -3})).is_err());
        assert_eq!(
            WaybackRelease::read(&json!({"step": -2})).unwrap().step,
            Some(-2)
        );
        assert_eq!(
            WaybackRelease::read(&json!({"step": 1.5})).unwrap().step,
            None
        );
        // Unknown keys are passed over; the parameters may also be absent altogether.
        assert_eq!(
            Switch::read(&json!({"on": true, "x": 1})).unwrap().on,
            Some(true)
        );
        assert_eq!(Switch::read(&Value::Null).unwrap().on, None);
        assert!(!Switch { on: None }.toggled(true));
        // A catalogue number may come as text or as a number.
        for norad in [json!("25544"), json!(25544)] {
            let read = SelectSatellite::read(&json!({ "norad": norad })).unwrap();
            assert_eq!(read.norad, Identifier("25544".into()));
        }
        assert!(Switch { on: Some(true) }.toggled(true));
    }

    #[test]
    fn a_time_is_text_or_a_number() {
        assert_eq!(
            SetTime::read(&json!({"time": " now "})).unwrap().time,
            TimeValue::Text("now".into())
        );
        assert_eq!(
            SetTime::read(&json!({"time": 1.8e9})).unwrap().time,
            TimeValue::Number(1.8e9)
        );
        assert!(SetTime::read(&json!({"time": [1]})).is_err());
        assert_eq!(SetTime::read(&json!({})).unwrap_err(), "time is required");
    }
}
