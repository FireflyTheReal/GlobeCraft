//! The command catalog. Every user action in GlobeCraft is a command with a stable id and JSON
//! parameters: ribbon buttons, menus, keyboard shortcuts, the command palette and the AI
//! assistant all run the same commands. This module only describes them; frontends execute.
//!
//! A frontend runs a command by id: [`Command::parse`] reads the id and its parameters
//! into a typed [`Command`] (see `command` and `params`).

mod command;
pub mod params;

pub use command::*;

/// What a command touches beyond the globe view, which decides whether the assistant must ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Changes only the view, layers or in-memory documents.
    View,
    /// Reads or writes files on this computer.
    Files,
    /// Discards work or closes the application.
    Destructive,
    /// May download from web addresses given in its parameters (not built-in sources): the
    /// assistant asks first when the parameters name one.
    Network,
    /// Opens interface surfaces; meaningless without a person at the window.
    Interface,
}

/// Where a command lives in the interface: one of the five ribbon tabs, or the File or
/// Help menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Explore,
    Map,
    Live,
    Space,
    View,
    File,
    Help,
}

impl Tab {
    pub const ALL: [Self; 7] = [
        Self::Explore,
        Self::Map,
        Self::Live,
        Self::Space,
        Self::View,
        Self::File,
        Self::Help,
    ];
    /// The ribbon's tabs, in order.
    pub const RIBBON: [Self; 5] = [
        Self::Explore,
        Self::Map,
        Self::Live,
        Self::Space,
        Self::View,
    ];
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Explore => "ribbon-tab-explore",
            Self::Map => "ribbon-tab-map",
            Self::Live => "ribbon-tab-live",
            Self::Space => "ribbon-tab-space",
            Self::View => "ribbon-tab-view",
            Self::File => "ribbon-file",
            Self::Help => "ribbon-tab-help",
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Self::Explore => "explore",
            Self::Map => "map",
            Self::Live => "live",
            Self::Space => "space",
            Self::View => "view",
            Self::File => "file",
            Self::Help => "help",
        }
    }
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.code() == code)
    }
    /// The ribbon tab saved as `code`, including the codes of the tabs before 2026-11
    /// (Home, Layers, Places, Settings and Help went into the four tabs).
    pub fn ribbon_from_code(code: &str) -> Option<Self> {
        match code {
            "home" | "places" | "help" => Some(Self::Explore),
            "layers" => Some(Self::Map),
            "settings" => Some(Self::View),
            _ => Self::from_code(code).filter(|tab| Self::RIBBON.contains(tab)),
        }
    }
}

/// One command: its id, Fluent label and help keys, icon, parameters (a JSON Schema object,
/// as text) and reach.
#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub icon: &'static str,
    pub tab: Tab,
    pub params: &'static str,
    pub reach: Reach,
}

impl CommandSpec {
    /// Whether the assistant may run this command (after the user's approval for [`Reach::Files`],
    /// [`Reach::Destructive`] and [`Reach::Network`]).
    pub fn assistant_may_run(&self) -> bool {
        self.reach != Reach::Interface
    }
    /// Why the assistant must ask before running this command, in English for the model.
    pub fn approval_reason(&self) -> Option<&'static str> {
        match self.reach {
            Reach::Files => Some("it reads or writes files on this computer"),
            Reach::Destructive => Some("it discards work or closes GlobeCraft"),
            Reach::Network => Some("it downloads from a web address you have not added yourself"),
            Reach::View | Reach::Interface => None,
        }
    }
}

const NO_PARAMS: &str = r#"{"type":"object","properties":{}}"#;
const TOGGLE: &str =
    r#"{"type":"object","properties":{"on":{"type":"boolean","description":"Omit to toggle"}}}"#;

macro_rules! command {
    ($id:literal, $key:literal, $icon:literal, $tab:ident, $reach:ident, $params:expr) => {
        CommandSpec {
            id: $id,
            label: concat!("cmd-", $key),
            help: concat!("cmd-", $key, "-help"),
            icon: $icon,
            tab: Tab::$tab,
            params: $params,
            reach: Reach::$reach,
        }
    };
}

/// Every command, in ribbon order within each tab.
pub const COMMANDS: &[CommandSpec] = &[
    // Camera and navigation.
    command!(
        "camera.flyTo",
        "camera-fly-to",
        "fly",
        Explore,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number","description":"Latitude in degrees, -90..90"},"lon":{"type":"number","description":"Longitude in degrees, -180..180"},"altitude_km":{"type":"number","description":"Camera altitude above the surface in km (0.03..40000); default keeps the current altitude"},"heading_deg":{"type":"number","description":"View heading clockwise from north"},"tilt_deg":{"type":"number","description":"View tilt from straight down, 0..85; default keeps the current tilt"}},"required":["lat","lon"]}"#
    ),
    command!(
        "camera.set",
        "camera-set",
        "goto_xy",
        Explore,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number"},"lon":{"type":"number"},"altitude_km":{"type":"number"},"heading_deg":{"type":"number"},"tilt_deg":{"type":"number","description":"0 (straight down) .. 85"}}}"#
    ),
    command!(
        "search.place",
        "search-place",
        "search",
        Explore,
        View,
        r#"{"type":"object","properties":{"query":{"type":"string","description":"A place name, an address, or coordinates such as 48.85, 2.35"},"fly":{"type":"boolean","description":"Fly to the best result when it arrives (default true)"}},"required":["query"]}"#
    ),
    command!(
        "search.clear",
        "search-clear",
        "close",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "camera.zoomIn",
        "camera-zoom-in",
        "zoom_in",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "camera.zoomOut",
        "camera-zoom-out",
        "zoom_out",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "camera.resetNorth",
        "camera-reset-north",
        "north",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "camera.tilt",
        "camera-tilt",
        "terrain",
        Explore,
        View,
        r#"{"type":"object","properties":{"tilt_deg":{"type":"number","description":"Tilt from straight down, 0..85 (less close to the ground and far out)"},"step":{"type":"number","description":"Degrees to add to the current tilt"}}}"#
    ),
    command!(
        "camera.fieldOfView",
        "camera-field-of-view",
        "scale_range",
        View,
        View,
        r#"{"type":"object","properties":{"degrees":{"type":"number","description":"The view's vertical field of view, 20..100 degrees (45 as it comes): wide shows more around the point looked at, narrow brings it closer like a telephoto lens"}},"required":["degrees"]}"#
    ),
    command!(
        "camera.lookAround",
        "camera-look-around",
        "eye",
        Explore,
        View,
        r#"{"type":"object","properties":{"turn_deg":{"type":"number","description":"Degrees to turn the view to the right (negative: left), about the camera. Without either angle the command switches look-around dragging on or off"},"raise_deg":{"type":"number","description":"Degrees to raise the view (negative: lower it), about the camera: past the horizon toward the sky"}}}"#
    ),
    command!(
        "camera.walk",
        "camera-walk",
        "walk",
        Explore,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number","description":"Where to start (with lon); omit for the view's middle, or to go on from where one walks"},"lon":{"type":"number"},"heading_deg":{"type":"number","description":"Which way to look, clockwise from north"},"ahead_m":{"type":"number","description":"Metres to walk ahead (negative: back), at most 80; houses stop"},"right_m":{"type":"number","description":"Metres to walk to the right (negative: left)"},"turn_deg":{"type":"number","description":"Degrees to turn to the right before walking"},"on":{"type":"boolean","description":"false leaves. Without any parameter the command starts, and while one walks leaves"}}}"#
    ),
    command!(
        "camera.fly",
        "camera-fly",
        "plane",
        Explore,
        View,
        r#"{"type":"object","properties":{"aircraft":{"type":"string","enum":["light","jet"],"description":"A light aeroplane or a fast jet; given, a flight begins"},"start":{"type":"string","enum":["air","runway"],"description":"In the air (default), or on the nearest runway drawn on the map"},"lat":{"type":"number","description":"Where to start (with lon); omit for the view's middle"},"lon":{"type":"number"},"heading_deg":{"type":"number"},"height_m":{"type":"number","description":"Height over the ground to start at"},"throttle":{"type":"number","description":"0 to 1"},"back":{"type":"number","description":"Stick back (1: nose up) or forward (-1), held until told otherwise"},"right":{"type":"number","description":"Stick to the right (1) or left (-1), held until told otherwise"},"on":{"type":"boolean","description":"false leaves. Without any parameter the command starts, and while one flies leaves"}}}"#
    ),
    command!(
        "camera.follow",
        "camera-follow",
        "fly",
        Explore,
        View,
        r#"{"type":"object","properties":{"target":{"type":"string","enum":["flight","vessel","satellite"],"description":"Omit for the selected plane, else ship, else satellite"},"view":{"type":"string","enum":["behind","cockpit"],"description":"Behind the craft (default) or from a plane's cockpit or a ship's bridge"}}}"#
    ),
    command!(
        "camera.topDown",
        "camera-top-down",
        "top_down",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "camera.globalView",
        "camera-global-view",
        "zoom_world",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "camera.autoRotate",
        "camera-auto-rotate",
        "rotate",
        Explore,
        View,
        TOGGLE
    ),
    // Places.
    command!(
        "places.addAtCenter",
        "places-add-center",
        "pin_add",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string"},"description":{"type":"string"}}}"#
    ),
    command!(
        "places.add",
        "places-add",
        "pin_add",
        Explore,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number"},"lon":{"type":"number"},"name":{"type":"string"},"description":{"type":"string"},"folder":{"type":"string","description":"Name of an existing folder to put it in"}},"required":["lat","lon"]}"#
    ),
    command!(
        "places.addFolder",
        "places-add-folder",
        "add_folder",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string"}}}"#
    ),
    command!(
        "places.flyTo",
        "places-fly-to",
        "fly",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Placemark name (case-insensitive)"}},"required":["name"]}"#
    ),
    command!(
        "places.remove",
        "places-remove",
        "delete",
        Explore,
        // Edit › Undo brings it back, but the assistant still asks first.
        Destructive,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Placemark or folder name; omit for the selected place"}}}"#
    ),
    command!("places.open", "places-open", "open", File, Files, NO_PARAMS),
    command!(
        "places.googleEarth",
        "places-google-earth",
        "open",
        File,
        Files,
        NO_PARAMS
    ),
    command!("places.save", "places-save", "save", File, Files, NO_PARAMS),
    command!(
        "places.saveAs",
        "places-save-as",
        "save_as",
        File,
        Files,
        NO_PARAMS
    ),
    command!(
        "places.export",
        "places-export",
        "export",
        File,
        Files,
        r#"{"type":"object","properties":{"path":{"type":"string","description":"File to write, ending in .geojson or .gpx; a bare name goes into the places folder. Omit to let the user choose in a dialog"},"format":{"type":"string","enum":["geojson","gpx"],"description":"When the path has no such ending"}}}"#
    ),
    command!(
        "places.clear",
        "places-clear",
        "clear_all",
        Explore,
        Destructive,
        NO_PARAMS
    ),
    command!(
        "places.addPath",
        "places-add-path",
        "measure",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Name for the new path; with several ruler paths, numbered"}}}"#
    ),
    command!(
        "places.addPolygon",
        "places-add-polygon",
        "shape",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Name for the new polygon; with several ruler paths, numbered"}}}"#
    ),
    command!(
        "places.addOverlay",
        "places-add-overlay",
        "raster_layer",
        Explore,
        Files,
        r#"{"type":"object","properties":{"path":{"type":"string","description":"PNG, JPEG or WebP file, or its web address; omit to choose a file"},"name":{"type":"string","description":"Name for the picture; omit for the file's"}}}"#
    ),
    command!(
        "places.transformOverlay",
        "places-transform-overlay",
        "raster_layer",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Picture on the ground name (case-insensitive); omit for the selected one"},"lat":{"type":"number","description":"Latitude to move its centre to"},"lon":{"type":"number","description":"Longitude to move its centre to"},"scale":{"type":"number","description":"Size factor, e.g. 2 for twice as large"},"rotate_deg":{"type":"number","description":"Degrees to turn it counter-clockwise"}}}"#
    ),
    command!(
        "places.addModel",
        "places-add-model",
        "building",
        Explore,
        Files,
        r#"{"type":"object","properties":{"path":{"type":"string","description":"COLLADA (.dae), binary glTF (.glb) or KMZ file with a 3D model, or the web address of one of the first two; omit to choose a file"},"name":{"type":"string","description":"Name for the model; omit for the file's"}}}"#
    ),
    command!(
        "places.transformModel",
        "places-transform-model",
        "building",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"3D model's name in Places (case-insensitive); omit for the selected one"},"lat":{"type":"number"},"lon":{"type":"number"},"heading_deg":{"type":"number","description":"Clockwise from north"},"tilt_deg":{"type":"number"},"roll_deg":{"type":"number"},"scale":{"type":"number","description":"Size: 1 as in its file"},"height_m":{"type":"number","description":"Height of its zero point in metres; from the ground unless height_from says otherwise"},"height_from":{"type":"string","enum":["on_ground","ground","sea"],"description":"on_ground: standing on the ground, whatever the height"}}}"#
    ),
    command!(
        "places.photo",
        "places-photo",
        "camera",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Name in Places of a photo standing in the landscape; omit for the selected one"}}}"#
    ),
    command!(
        "places.addAddresses",
        "places-add-addresses",
        "field",
        Explore,
        Network,
        r#"{"type":"object","properties":{"path":{"type":"string","description":"CSV file with a header line and a column (or several) with addresses; omit to choose a file"},"columns":{"type":"string","description":"The columns that make the address, in its order, comma-separated; omit to find them by their names"},"name_column":{"type":"string","description":"The column with each place's name"},"start":{"type":"boolean","description":"Begin at once instead of showing the window first; one address a second is looked up"}}}"#
    ),
    command!(
        "places.addLink",
        "places-add-link",
        "web_data",
        Explore,
        Network,
        r#"{"type":"object","properties":{"url":{"type":"string","description":"KML or KMZ web address or file; omit to open the Network Link dialog"},"name":{"type":"string"},"refresh_secs":{"type":"number","description":"Seconds between loads; omit to load once"}}}"#
    ),
    command!(
        "places.refreshLink",
        "places-refresh-link",
        "loop",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Network link name (case-insensitive); omit for the selected one"}}}"#
    ),
    command!(
        "places.viewshed",
        "places-viewshed",
        "eye",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Placemark name (case-insensitive); omit for the selected one"},"eye_m":{"type":"number","description":"Eye height over the ground in metres (default 2)"},"radius_km":{"type":"number","description":"How far to look, 0.5 to 100 km (default 20)"}}}"#
    ),
    command!(
        "places.editPoints",
        "places-edit-points",
        "vertices",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Path, polygon or picture on the ground name (case-insensitive); omit for the selected place"}}}"#
    ),
    command!(
        "places.style",
        "places-style",
        "symbology",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Placemark, path, polygon or picture on the ground name (case-insensitive); omit for the selected place"},"line":{"type":"string","description":"Line colour, #rrggbb or #rrggbbaa"},"width":{"type":"number","description":"Line width in points, 0..32"},"fill":{"type":"string","description":"A polygon's fill colour, #rrggbb or #rrggbbaa"},"opacity":{"type":"number","description":"A picture on the ground's opacity, 0..1"},"color":{"type":"string","description":"A placemark's colour, #rrggbb or #rrggbbaa"},"scale":{"type":"number","description":"A placemark's size, 0..8 (1 as usual)"},"icon":{"type":"string","description":"A placemark's icon: a picture file or web address; empty for a dot"},"label":{"type":"string","description":"The colour of a placemark's name, #rrggbb or #rrggbbaa"},"label_scale":{"type":"number","description":"The size of a placemark's name, 0..8 (0 hides it)"}}}"#
    ),
    command!(
        "places.move",
        "places-move",
        "pin",
        Explore,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number"},"lon":{"type":"number"},"name":{"type":"string","description":"Placemark name (case-insensitive); omit for the selected placemark"}},"required":["lat","lon"]}"#
    ),
    // Tours (E2).
    command!(
        "tour.record",
        "tour-record",
        "camera",
        Explore,
        View,
        TOGGLE
    ),
    command!(
        "tour.play",
        "tour-play",
        "run",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"},"from":{"type":"integer","minimum":1,"description":"Stop number to play from; omit for the first"},"live":{"type":"boolean","description":"Draw it live even when it is pre-rendered"}}}"#
    ),
    command!(
        "tour.resume",
        "tour-resume",
        "run",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"}}}"#
    ),
    command!(
        "tour.new",
        "tour-new",
        "tour",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"The new tour's name; omit for a numbered one"}}}"#
    ),
    command!(
        "tour.stop",
        "tour-stop",
        "time_pause",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "tour.prerender",
        "tour-prerender",
        "export",
        Explore,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"},"fps":{"type":"number","minimum":10,"maximum":60,"description":"Frames a second, 30 when omitted"}}}"#
    ),
    command!(
        "tour.exportMovie",
        "tour-export-movie",
        "save_as",
        File,
        Files,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"},"path":{"type":"string","description":"Movie file to write (.mp4 is added); a bare name goes into the screenshots folder. Omit for a new name there"},"fps":{"type":"number","minimum":10,"maximum":60,"description":"Frames a second, 30 when omitted"}}}"#
    ),
    command!(
        "tour.goToStop",
        "tour-go-to-stop",
        "fly",
        Explore,
        View,
        r#"{"type":"object","properties":{"stop":{"type":"integer","minimum":1,"description":"Stop number, from 1"},"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"}},"required":["stop"]}"#
    ),
    command!(
        "tour.addStop",
        "tour-add-stop",
        "pin_add",
        Explore,
        View,
        r#"{"type":"object","properties":{"after":{"type":"integer","minimum":0,"description":"Stop number to add it after (0: first); omit for last"},"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"}}}"#
    ),
    command!(
        "tour.updateStop",
        "tour-update-stop",
        "camera",
        Explore,
        View,
        r#"{"type":"object","properties":{"stop":{"type":"integer","minimum":1,"description":"Stop number, from 1"},"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"}},"required":["stop"]}"#
    ),
    command!(
        "tour.removeStop",
        "tour-remove-stop",
        "delete",
        Explore,
        View,
        r#"{"type":"object","properties":{"stop":{"type":"integer","minimum":1,"description":"Stop number, from 1"},"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"}},"required":["stop"]}"#
    ),
    command!(
        "tour.moveStop",
        "tour-move-stop",
        "up",
        Explore,
        View,
        r#"{"type":"object","properties":{"stop":{"type":"integer","minimum":1,"description":"Stop number, from 1"},"to":{"type":"integer","minimum":1,"description":"Its new number"},"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"}},"required":["stop","to"]}"#
    ),
    command!(
        "tour.timeStop",
        "tour-time-stop",
        "time_slider",
        Explore,
        View,
        r#"{"type":"object","properties":{"stop":{"type":"integer","minimum":1,"description":"Stop number, from 1"},"fly_secs":{"type":"number","minimum":0.5,"maximum":30,"description":"Seconds of flight to the stop"},"wait_secs":{"type":"number","minimum":0,"maximum":10,"description":"Seconds of pause there"},"name":{"type":"string","description":"Tour name (case-insensitive); omit for the selected tour"}},"required":["stop"]}"#
    ),
    // Measuring.
    command!(
        "ruler.enable",
        "ruler-enable",
        "measure",
        Explore,
        View,
        TOGGLE
    ),
    command!(
        "ruler.addPoint",
        "ruler-add-point",
        "measure",
        Explore,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number"},"lon":{"type":"number"},"new_path":{"type":"boolean","description":"Start a separate path"}},"required":["lat","lon"]}"#
    ),
    command!(
        "ruler.clear",
        "ruler-clear",
        "clear_sel",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "ruler.closeShape",
        "ruler-close-shape",
        "shape",
        Explore,
        View,
        TOGGLE
    ),
    command!(
        "ruler.lineOfSight",
        "ruler-line-of-sight",
        "eye",
        Explore,
        View,
        r#"{"type":"object","properties":{"eye_m":{"type":"number","description":"Eye height over the ruler's first point in metres (default 2); omit to switch off"}}}"#
    ),
    command!(
        "ruler.profile",
        "ruler-profile",
        "measure",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "ruler.volume",
        "ruler-volume",
        "measure",
        Explore,
        View,
        r#"{"type":"object","properties":{"base":{"type":"string","enum":["edge","level"],"description":"Measured against the plane through the shape's edge (a heap or pit), or a level"},"level_m":{"type":"number","description":"The level, metres over the sea"}}}"#
    ),
    command!(
        "ruler.unit",
        "ruler-unit",
        "measure",
        Explore,
        View,
        r#"{"type":"object","properties":{"unit":{"type":"string","enum":["automatic","centimeters","meters","kilometers","inches","feet","yards","miles","nautical_miles","smoots","degrees","arcseconds","football_fields"]}},"required":["unit"]}"#
    ),
    command!(
        "ruler.editPoints",
        "ruler-edit-points",
        "vertices",
        Explore,
        Interface,
        NO_PARAMS
    ),
    command!("edit.undo", "edit-undo", "undo", Explore, View, NO_PARAMS),
    command!("edit.redo", "edit-redo", "redo", Explore, View, NO_PARAMS),
    command!(
        "view.copyLink",
        "view-copy-link",
        "copy",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "view.googleMaps",
        "view-google-maps",
        "eye",
        Explore,
        Interface,
        r#"{"type":"object","properties":{"lat":{"type":"number","description":"Left out, the street-level photo shown, else the view's centre"},"lon":{"type":"number"},"heading_deg":{"type":"number","description":"The way to look, degrees clockwise from north"}}}"#
    ),
    command!(
        "view.openLink",
        "view-open-link",
        "goto_xy",
        Explore,
        Network,
        r#"{"type":"object","properties":{"link":{"type":"string","description":"A globecraft://view?lat=…&lon=… link (optional alt, heading, tilt, basemap, layers, data)"}},"required":["link"]}"#
    ),
    command!(
        "file.screenshot",
        "file-screenshot",
        "camera",
        Explore,
        Files,
        r#"{"type":"object","properties":{"quality":{"type":"string","enum":["normal","plus","pro","pro_max"],"description":"normal: screen size once every tile has loaded; plus: twice the size, one zoom level deeper; pro: four times the size, two levels deeper; pro_max: eight times the size, three levels deeper. Default: the chosen quality"}}}"#
    ),
    command!(
        "file.poster",
        "file-poster",
        "export",
        Explore,
        Files,
        r#"{"type":"object","properties":{"title":{"type":"string","description":"The poster's title; omit to open the Poster dialog"},"format":{"type":"string","enum":["png","pdf"],"description":"Default png"},"quality":{"type":"string","enum":["normal","plus","pro"],"description":"Normal takes the screen; Plus and Pro render at two and four times its size. Default normal"}}}"#
    ),
    command!(
        "file.screenshotQuality",
        "file-screenshot-quality",
        "camera",
        Explore,
        Files,
        r#"{"type":"object","properties":{"quality":{"type":"string","enum":["normal","plus","pro","pro_max"]}},"required":["quality"]}"#
    ),
    command!(
        "file.cancelScreenshot",
        "file-cancel-screenshot",
        "close",
        Explore,
        Files,
        NO_PARAMS
    ),
    // Offline regions.
    command!(
        "ui.offline",
        "ui-offline",
        "save",
        File,
        Interface,
        NO_PARAMS
    ),
    command!(
        "offline.save",
        "offline-save",
        "save",
        File,
        Files,
        r#"{"type":"object","properties":{"name":{"type":"string"},"radius_km":{"type":"number","description":"From the middle to the sides, 1 to 1000; left out, what the view shows"},"buildings":{"type":"boolean","description":"With the 3D buildings and trees, up to about 30 km; left out, yes"},"models":{"type":"boolean","description":"With the buildings, the national 3D models of them (the Netherlands, Germany, Switzerland, Estonia, Japanese cities), up to 2 GB from the middle outwards; left out, yes"},"lat":{"type":"number","description":"Left out, the view's centre"},"lon":{"type":"number"}}}"#
    ),
    command!(
        "offline.list",
        "offline-list",
        "save",
        File,
        View,
        NO_PARAMS
    ),
    command!(
        "offline.show",
        "offline-show",
        "save",
        File,
        View,
        r#"{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}"#
    ),
    command!(
        "offline.stop",
        "offline-stop",
        "save",
        File,
        View,
        r#"{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}"#
    ),
    command!(
        "offline.resume",
        "offline-resume",
        "save",
        File,
        Files,
        r#"{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}"#
    ),
    command!(
        "offline.remove",
        "offline-remove",
        "save",
        File,
        Destructive,
        r#"{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}"#
    ),
    // Data the user adds.
    command!(
        "ui.addData",
        "ui-add-data",
        "add_data",
        File,
        Interface,
        NO_PARAMS
    ),
    command!(
        "data.add",
        "data-add",
        "web_data",
        Map,
        Network,
        r#"{"type":"object","properties":{"preset":{"type":"string","enum":["gebco","emodnet_bathymetry","gibs_true_colour","forest_loss","light_pollution","earthquakes"],"description":"A library source: GEBCO seafloor, EMODnet European bathymetry, NASA GIBS yesterday's true colour, Global Forest Watch tree cover loss, USGS earthquakes of the past week"},"url":{"type":"string","description":"Instead of a preset: a web address. For tiles a template with {z}, {x} and {y}; for a WMS its service address; for arcgis a MapServer or ImageServer (data.atlas finds them); for features a GeoJSON, GPX or CSV file"},"kind":{"type":"string","enum":["tiles","wms","arcgis","features"]},"layers":{"type":"string","description":"WMS layer names, comma-separated"},"format":{"type":"string","enum":["geojson","gpx","csv","shapefile","geopackage"]},"refresh_minutes":{"type":"integer","description":"Reload a feature URL this often; 0 loads it once"},"size_by":{"type":"string","description":"For features: the property points are sized and ranked by (for example mag or population); left out, the usual ones are found"},"max_zoom":{"type":"integer"},"name":{"type":"string"},"attribution":{"type":"string"}}}"#
    ),
    command!(
        "data.source",
        "data-source",
        "web_data",
        Map,
        View,
        r#"{"type":"object","properties":{"preset":{"type":"string","enum":["gebco","emodnet_bathymetry","eez_boundaries","iho_sea_areas","territorial_seas","contiguous_zones","continental_shelves","marine_ecosystems","fishing_areas","marine_heritage","sea_ice","gibs_true_colour","ozone","aerosols","forest_loss","light_pollution","active_fires","gdacs_alerts","power_plants","earthquakes"],"description":"A library source (data.search lists them)"},"visible":{"type":"boolean","description":"Omit to toggle"}},"required":["preset"]}"#
    ),
    command!(
        "data.buildings",
        "data-buildings",
        "building",
        Map,
        View,
        r#"{"type":"object","properties":{"source":{"type":"string","enum":["models_3dbag","models_basemap_de","models_swisstopo","models_plateau","models_estonia"],"description":"A national 3D building model (roofs as built) drawn by the Buildings layer in place of Overture's blocks where it has buildings: Netherlands 3D BAG, Germany basemap.de LoD2, Switzerland swissBUILDINGS3D, Japan PLATEAU, Estonia Maa- ja Ruumiamet"},"on":{"type":"boolean","description":"Omit to toggle"}},"required":["source"]}"#
    ),
    command!(
        "data.buildingPhotos",
        "data-building-photos",
        "building",
        Map,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"Omit to toggle"}}}"#
    ),
    command!(
        "data.terrain",
        "data-terrain",
        "terrain",
        Map,
        View,
        r#"{"type":"object","properties":{"source":{"type":"string","enum":["regional_ahn","regional_gugik","regional_cuzk","regional_south_tyrol","regional_emilia_romagna","regional_queensland","regional_usgs_3dep","regional_ign_france","regional_arcticdem","regional_rema","regional_hrdem","regional_emilia_romagna_2022","regional_emilia_romagna_2026","regional_bologna"],"description":"A regional terrain model laid over the base relief where it has heights: Netherlands AHN 0.5 m, Poland GUGiK 1 m, Czechia ČÚZK 2 m, South Tyrol 0.5 m, Emilia-Romagna 0.5 m (flights of 2022, 2023–24 and 2025–26, and Bologna 2023), Queensland 1 m, USA 3DEP up to 1 m, France IGN 1 m, ArcticDEM 2 m, Antarctica REMA 2 m"},"on":{"type":"boolean","description":"Omit to toggle"}},"required":["source"]}"#
    ),
    command!(
        "data.search",
        "data-search",
        "search",
        Map,
        View,
        r#"{"type":"object","properties":{"query":{"type":"string","description":"Words to look for in the library's names, descriptions and categories (ocean, earth, hazards); empty lists the whole library"}}}"#
    ),
    command!(
        "data.atlas",
        "data-atlas",
        "search",
        Map,
        Network,
        r#"{"type":"object","properties":{"query":{"type":"string","description":"Words to look for among ArcGIS Living Atlas's map and image services (land cover, drought, soil); English finds the most. Left out, the page opens empty"}}}"#
    ),
    command!(
        "data.services",
        "data-services",
        "web_data",
        Map,
        Network,
        r#"{"type":"object","properties":{"address":{"type":"string","description":"The https address of a WMS, WMTS, ArcGIS server, OGC API, STAC or CKAN portal; or a name of those listed (Humanitarian Data Exchange, GovData, data.gov.uk, Open Canada, NASA GIBS, swisstopo, Weather Canada, Earth Search, basemap.at). Left out, the page opens empty"},"query":{"type":"string","description":"Words its layers or data sets should be about"}}}"#
    ),
    command!(
        "data.show",
        "data-show",
        "eye",
        Map,
        View,
        r#"{"type":"object","properties":{"id":{"type":"integer","description":"A user layer's id (info.view lists them)"},"visible":{"type":"boolean","description":"Omit to toggle"}},"required":["id"]}"#
    ),
    command!(
        "data.opacity",
        "data-opacity",
        "transparency",
        Map,
        View,
        r#"{"type":"object","properties":{"id":{"type":"integer"},"opacity":{"type":"number","description":"0 (invisible) to 1 (opaque)"}},"required":["id","opacity"]}"#
    ),
    command!(
        "data.move",
        "data-move",
        "up",
        Map,
        View,
        r#"{"type":"object","properties":{"id":{"type":"integer"},"direction":{"type":"string","enum":["up","down"],"description":"Up draws it over the next layer"}},"required":["id"]}"#
    ),
    command!(
        "data.zoomTo",
        "data-zoom-to",
        "zoom_full",
        Map,
        View,
        r#"{"type":"object","properties":{"id":{"type":"integer","description":"A feature layer's id"}},"required":["id"]}"#
    ),
    command!(
        "data.remove",
        "data-remove",
        "delete",
        Map,
        // No undo: the layer's address, style and settings are gone.
        Destructive,
        r#"{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}"#
    ),
    // Layers.
    command!(
        "layer.basemap",
        "layer-basemap",
        "basemap",
        Map,
        View,
        r#"{"type":"object","properties":{"basemap":{"type":"string","enum":["satellite","sentinel2","wayback","streets","topo","plain"],"description":"sentinel2: open imagery of 2016 at 10 m, the one offline regions hold; plain: no imagery, the relief and buildings in one colour under the sun"}},"required":["basemap"]}"#
    ),
    command!(
        "layer.waybackRelease",
        "layer-wayback-release",
        "history",
        Map,
        View,
        r#"{"type":"object","properties":{"date":{"type":"string","description":"Release date as listed, e.g. 2021-06-30"},"step":{"type":"integer","description":"+1 for an older, -1 for a newer release"}}}"#
    ),
    command!(
        "layer.waybackCompare",
        "layer-wayback-compare",
        "history",
        Map,
        View,
        r#"{"type":"object","properties":{"enabled":{"type":"boolean","description":"Omit to toggle"},"date":{"type":"string","description":"Release shown right of the split, as listed"},"left_date":{"type":"string","description":"Release shown left of the split, as listed"},"swap":{"type":"boolean","description":"Exchange the two sides' releases"},"step":{"type":"integer","description":"+1 for an older, -1 for a newer comparison release"},"split":{"type":"number","description":"Where the split runs, 0 (left edge) .. 1 (right edge)"}}}"#
    ),
    command!(
        "layer.lidarView",
        "layer-lidar-view",
        "terrain",
        Map,
        View,
        r#"{"type":"object","properties":{"enabled":{"type":"boolean","description":"Omit to toggle; any other setting turns it on (and 3D Terrain with it)"},"colours":{"type":"string","enum":["height","relief"],"description":"height: blue low to red high round what is looked at, lit by a steep hillshade; relief: grey, the hillshade alone"},"ground_only":{"type":"boolean","description":"Of the Point clouds layer, only the points classed as ground: the bare earth"},"split":{"type":"number","description":"Where the split runs, 0 (left edge) .. 1 (right edge)"},"full":{"type":"boolean","description":"Over the whole view instead of beside the split"},"swap":{"type":"boolean","description":"Move the LiDAR view to the split's other side"}}}"#
    ),
    command!(
        "layer.show",
        "layer-show",
        "eye",
        Map,
        View,
        r#"{"type":"object","properties":{"layer":{"type":"string","enum":["country_borders","state_borders","place_labels","municipal_borders","coastlines","terrain","point_clouds","grid","grid_labels","time_zones","atmosphere","sunlight","stars","milky_way","radar","clouds","aurora","cyclones","lightning","air_quality","flights","vessels","satellites","webcams","roads","buildings","traffic","night_lights","railways","ferries","airports","points_of_interest","peaks","waters","sea_names","parks","street_photos","commons_photos","wind","temperature","pressure","precipitation"]},"visible":{"type":"boolean","description":"Omit to toggle"}},"required":["layer"]}"#
    ),
    command!(
        "layer.windHeight",
        "layer-wind-height",
        "wind",
        Live,
        View,
        r#"{"type":"object","properties":{"height":{"type":"string","enum":["10m","100m","850hpa","700hpa","500hpa","250hpa"],"description":"The height of the wind the Wind layer shows: 10 m or 100 m over the ground, or about 1.5 km (850hpa), 3 km (700hpa), 5.5 km (500hpa) or 10.5 km up (250hpa, the jet stream)"}},"required":["height"]}"#
    ),
    command!(
        "layer.cloudResolution",
        "layer-cloud-resolution",
        "cloud",
        Live,
        View,
        r#"{"type":"object","properties":{"pixels":{"type":"integer","enum":[2048,4096,8192],"description":"The cloud map's width: finer shows more detail close in, coarser loads and plays faster on the timeline"}},"required":["pixels"]}"#
    ),
    command!(
        "layer.opacity",
        "layer-opacity",
        "transparency",
        Map,
        View,
        r#"{"type":"object","properties":{"layer":{"type":"string","enum":["clouds","radar","aurora","time_zones","traffic"]},"opacity":{"type":"number","minimum":0,"maximum":1}},"required":["layer","opacity"]}"#
    ),
    command!(
        "layer.solo",
        "layer-solo",
        "eye",
        Map,
        View,
        r#"{"type":"object","properties":{"layer":{"type":"string","description":"A layer code as in layer.show; omit to show again what was visible before"}}}"#
    ),
    command!(
        "layer.terrainExaggeration",
        "layer-terrain-exaggeration",
        "terrain",
        Map,
        View,
        r#"{"type":"object","properties":{"value":{"type":"number","description":"Vertical exaggeration, 0.5..3"}},"required":["value"]}"#
    ),
    command!(
        "layer.flatLiveObjects",
        "layer-flat-live-objects",
        "satellite",
        Map,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: aircraft and satellites drawn on the ground; false: at their height. Omit to toggle"}}}"#
    ),
    command!(
        "layer.surface",
        "layer-surface",
        "terrain",
        Map,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: the regional terrain models' surface (roofs, trees and bridges as measured: Netherlands, Czechia, France, the Arctic) instead of their bare ground, with the 3D buildings off; false: bare ground. Omit to toggle"}}}"#
    ),
    command!(
        "layer.seafloor",
        "layer-seafloor",
        "terrain",
        Map,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: the sea's depths (Open Waters bathymetry) and land below sea level drawn as relief under the water's colour; false: the sea's surface. Omit to toggle"}}}"#
    ),
    command!(
        "layer.stateAltitude",
        "layer-state-altitude",
        "scale_range",
        Map,
        View,
        r#"{"type":"object","properties":{"km":{"type":"number","description":"States and provinces are drawn below this camera altitude, 0..8000 km (default 1609)"}},"required":["km"]}"#
    ),
    command!(
        "world.earthModel",
        "world-earth-model",
        "globe_view",
        Map,
        View,
        r#"{"type":"object","properties":{"model":{"type":"string","enum":["wgs84_g2296","perfect_sphere"]}},"required":["model"]}"#
    ),
    // Worlds and the explorer.
    command!(
        "world.body",
        "world-body",
        "planet",
        Space,
        View,
        r#"{"type":"object","properties":{"body":{"type":"string","enum":["earth","moon","mercury","venus","mars","vesta","ceres","jupiter","io","europa","ganymede","callisto","saturn","mimas","enceladus","tethys","dione","rhea","titan","iapetus","uranus","miranda","ariel","umbriel","titania","oberon","neptune","triton","pluto","charon","custom"]}},"required":["body"]}"#
    ),
    command!(
        "world.find",
        "world-find",
        "search",
        Space,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"A crater, sea, mountain, valley or landing site of another world: Tycho, Mare Imbrium, Olympus Mons, Apollo 11, Curiosity"},"body":{"type":"string","description":"The world to look on (moon, mars, …); left out, the one shown, then every other"}},"required":["name"]}"#
    ),
    command!(
        "world.select",
        "world-select",
        "identify",
        Space,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"A place of the world shown, without flying there. Leave out to let go of what is picked"}}}"#
    ),
    command!(
        "ui.explorer",
        "ui-explorer",
        "explore",
        View,
        Interface,
        NO_PARAMS
    ),
    // The solar system.
    command!(
        "world.show",
        "world-show",
        "label",
        Space,
        View,
        r#"{"type":"object","properties":{"what":{"type":"string","enum":["names","landings"],"description":"The names of the places of other worlds than the Earth, or where spacecraft landed"},"on":{"type":"boolean","description":"Omit to toggle"}},"required":["what"]}"#
    ),
    command!(
        "world.sunset",
        "world-sunset",
        "sunset",
        Space,
        View,
        NO_PARAMS
    ),
    command!(
        "world.solarSystem",
        "world-solar-system",
        "orbit",
        Space,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: the solar system in the globe's place; false: back to the globe. Omit to toggle"}}}"#
    ),
    command!(
        "space.find",
        "space-find",
        "search",
        Space,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"The Sun, a planet, a moon, an asteroid or a comet: Jupiter, Titan, Pluto, Apophis, Halley. Opens the solar system if it is not open"}},"required":["name"]}"#
    ),
    command!(
        "space.select",
        "space-select",
        "identify",
        Space,
        View,
        r#"{"type":"object","properties":{"id":{"type":"string","description":"The id space.find gives: sun, jupiter, titan, small:99942 (an asteroid's or comet's designation). Leave out to let go of what is picked"}}}"#
    ),
    command!(
        "space.look",
        "space-look",
        "compass",
        Space,
        View,
        r#"{"type":"object","properties":{"center":{"type":"string","description":"The id of what the view turns round"},"along":{"type":"number","description":"Degrees round the ecliptic the eye stands at"},"over":{"type":"number","minimum":-89,"maximum":89,"description":"Degrees over the ecliptic: 89 looks down on the orbits"},"distance_au":{"type":"number","minimum":0,"description":"From how far, astronomical units: 5 shows the inner planets round the Sun, 80 all"}}}"#
    ),
    command!(
        "space.show",
        "space-show",
        "contents",
        Space,
        View,
        r#"{"type":"object","properties":{"what":{"type":"string","enum":["orbits","names","asteroids","comets"]},"on":{"type":"boolean","description":"Omit to toggle"}},"required":["what"]}"#
    ),
    // The Sun and eclipses.
    command!(
        "world.sun",
        "world-sun",
        "sun",
        Space,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: the Sun's tab with its newest picture, sunspots, the aurora forecast and the eclipses to come. Omit to toggle"}}}"#
    ),
    command!(
        "sun.picture",
        "sun-picture",
        "sun",
        Space,
        View,
        r#"{"type":"object","properties":{"light":{"type":"string","enum":["surface","magnetic","loops","corona","lower_air","flares"]}},"required":["light"]}"#
    ),
    command!(
        "sun.eclipse",
        "sun-eclipse",
        "dark",
        Space,
        View,
        r#"{"type":"object","properties":{"date":{"type":"string","description":"next, or the day of the eclipse, or a day to look from (ISO 8601). Shows its path on the globe at its greatest. Leave out to take the eclipse off"},"of":{"type":"string","enum":["sun","moon"],"description":"Leave out for either"}}}"#
    ),
    command!(
        "sun.eclipses",
        "sun-eclipses",
        "dark",
        Space,
        View,
        r#"{"type":"object","properties":{"year":{"type":"integer","minimum":1900,"maximum":2100,"description":"The list of eclipses goes to this year"},"sun":{"type":"boolean","description":"List eclipses of the Sun"},"moon":{"type":"boolean","description":"List eclipses of the Moon"},"whole":{"type":"boolean","description":"Only those that hide the Sun or the Moon wholly, or but for a ring"},"here":{"type":"boolean","description":"Only those seen from the middle of the view"}}}"#
    ),
    command!(
        "sun.large",
        "sun-large",
        "sun",
        Space,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: the Sun's newest picture large, to be zoomed. Omit to toggle"}}}"#
    ),
    // The night sky.
    command!(
        "world.sky",
        "world-sky",
        "stars",
        Space,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: look up at the night sky; false: back to the globe. Omit to toggle"},"lat":{"type":"number","minimum":-90,"maximum":90,"description":"Where one stands; left out with lon, the middle of the view"},"lon":{"type":"number","minimum":-180,"maximum":180}}}"#
    ),
    command!(
        "sky.find",
        "sky-find",
        "search",
        Space,
        View,
        r#"{"type":"object","properties":{"name":{"type":"string","description":"A star, planet, moon, constellation, galaxy, nebula, cluster or bright satellite: Vega, Jupiter, Europa, Orion, M31, NGC 7000, ISS. Opens the night sky if it is not open"}},"required":["name"]}"#
    ),
    command!(
        "sky.select",
        "sky-select",
        "identify",
        Space,
        View,
        r#"{"type":"object","properties":{"id":{"type":"string","description":"The id sky.find gives, e.g. star:91262, body:jupiter, object:NGC0224. Leave out to let go of what is picked"}}}"#
    ),
    command!(
        "sky.look",
        "sky-look",
        "compass",
        Space,
        View,
        r#"{"type":"object","properties":{"bearing":{"type":"number","minimum":0,"maximum":360,"description":"The direction in degrees: 0 north, 90 east"},"up":{"type":"number","minimum":-89,"maximum":89,"description":"Degrees over the horizon"},"field":{"type":"number","minimum":0.02,"maximum":110,"description":"From the top of the view to its bottom in degrees: 60 at first, 1 shows the Moon large, 0.05 a planet's disc"}}}"#
    ),
    command!(
        "sky.lightPollution",
        "sky-light-pollution",
        "dark",
        Space,
        View,
        r#"{"type":"object","properties":{"bortle":{"type":"integer","minimum":0,"maximum":9,"description":"The class of the Bortle scale the sky is shown as: 1 perfectly dark, 9 inside a great city; 0 as it is at the place"}},"required":["bortle"]}"#
    ),
    command!(
        "sky.constellations",
        "sky-constellations",
        "poi",
        Space,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: figures and names drawn; false: only the sky. Omit to toggle"}}}"#
    ),
    command!(
        "sky.ground",
        "sky-ground",
        "earth",
        Space,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"true: look through the ground at the stars under the horizon; false: the land hides them. Omit to toggle"}}}"#
    ),
    // Panes and interface.
    command!(
        "ui.pane.layers",
        "ui-pane-layers",
        "contents",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.pane.places",
        "ui-pane-places",
        "places",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.pane.assistant",
        "ui-pane-assistant",
        "assistant",
        View,
        Interface,
        r#"{"type":"object","properties":{"ask":{"type":"string"}}}"#
    ),
    // Closed to the assistant itself: stopping is the user's way out of a run.
    command!(
        "assistant.stop",
        "assistant-stop",
        "close",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "assistant.resume",
        "assistant-resume",
        "history",
        View,
        Interface,
        r#"{"type":"object","properties":{"id":{"type":"integer","description":"The conversation kept"}},"required":["id"]}"#
    ),
    command!(
        "assistant.forget",
        "assistant-forget",
        "delete",
        View,
        Interface,
        r#"{"type":"object","properties":{"id":{"type":"integer","description":"The conversation to delete; omit for all of them"}}}"#
    ),
    command!(
        "ui.pane.tour",
        "ui-pane-tour",
        "tour",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.pane.measure",
        "ui-pane-measure",
        "measure",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.leftPane",
        "ui-left-pane",
        "pane",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.pane.side",
        "ui-pane-side",
        "pane",
        View,
        Interface,
        r#"{"type":"object","properties":{"side":{"type":"string","enum":["left","right"],"description":"The side of the globe the side pane is on; omit to switch sides"}}}"#
    ),
    command!(
        "ui.pane.moveTab",
        "ui-pane-move-tab",
        "pane",
        View,
        Interface,
        r#"{"type":"object","properties":{"tab":{"type":"string","enum":["assistant","measure","legend","explorer","layers","places","flight","satellite","here","tour"]},"to":{"type":"integer","minimum":0,"description":"The tab's new position, 0 first"}},"required":["tab","to"]}"#
    ),
    command!(
        "ui.navigationControls",
        "ui-navigation-controls",
        "nav_controls",
        View,
        View,
        TOGGLE
    ),
    command!(
        "ui.legend",
        "ui-legend",
        "symbology",
        View,
        Interface,
        TOGGLE
    ),
    command!(
        "ui.timeline",
        "ui-timeline",
        "time_slider",
        View,
        Interface,
        TOGGLE
    ),
    command!(
        "ui.here",
        "ui-here",
        "identify",
        Explore,
        Interface,
        r#"{"type":"object","properties":{"lat":{"type":"number"},"lon":{"type":"number"}},"required":["lat","lon"]}"#
    ),
    command!(
        "flight.select",
        "flight-select",
        "plane",
        Live,
        View,
        r#"{"type":"object","properties":{"hex":{"type":"string","description":"The plane's transponder (ICAO 24-bit) address, 6 hex digits"},"callsign":{"type":"string","description":"Its callsign, for its route; left out, the one it reports"}},"required":["hex"]}"#
    ),
    command!(
        "satellite.select",
        "satellite-select",
        "satellite",
        Live,
        View,
        r#"{"type":"object","properties":{"norad":{"type":"string","description":"The satellite's NORAD catalogue number, e.g. 25544 for the ISS"}},"required":["norad"]}"#
    ),
    command!(
        "satellite.clear",
        "satellite-clear",
        "close",
        Live,
        View,
        NO_PARAMS
    ),
    command!(
        "vessel.select",
        "vessel-select",
        "ship",
        Live,
        View,
        r#"{"type":"object","properties":{"mmsi":{"type":"string","description":"The ship's MMSI, 9 digits"}},"required":["mmsi"]}"#
    ),
    command!(
        "vessel.clear",
        "vessel-clear",
        "close",
        Live,
        View,
        NO_PARAMS
    ),
    command!(
        "airport.board",
        "airport-board",
        "airport",
        Live,
        View,
        r#"{"type":"object","properties":{"code":{"type":"string","description":"The airport's IATA or ICAO code, such as FRA or EDDF"}},"required":["code"]}"#
    ),
    command!(
        "airport.clear",
        "airport-clear",
        "close",
        Live,
        View,
        NO_PARAMS
    ),
    command!(
        "flight.clear",
        "flight-clear",
        "close",
        Live,
        View,
        NO_PARAMS
    ),
    command!(
        "photo.select",
        "photo-select",
        "camera",
        Map,
        View,
        r#"{"type":"object","properties":{"source":{"type":"string","enum":["panoramax","mapillary","commons","own"],"description":"The service holding the photo; own: one's own on this computer"},"id":{"type":"string","description":"The photo's id at that service"}},"required":["source","id"]}"#
    ),
    command!(
        "photo.near",
        "photo-near",
        "camera",
        Map,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number"},"lon":{"type":"number"}},"required":["lat","lon"]}"#
    ),
    command!(
        "photo.step",
        "photo-step",
        "camera",
        Map,
        View,
        r#"{"type":"object","properties":{"direction":{"type":"string","enum":["next","previous"],"description":"next: the photo taken after the one shown on the same drive or walk; previous: the one before"}},"required":["direction"]}"#
    ),
    command!(
        "photo.walk",
        "photo-walk",
        "camera",
        Map,
        View,
        r#"{"type":"object","properties":{"bearing_deg":{"type":"number","description":"The direction to go, degrees clockwise from north"},"metres":{"type":"number","description":"How far; left out, the next photo in that direction"}},"required":["bearing_deg"]}"#
    ),
    command!(
        "photo.date",
        "photo-date",
        "history",
        Map,
        View,
        r#"{"type":"object","properties":{"date":{"type":"string","description":"YYYY-MM-DD, one of the days there are photos of this spot; left out, the days are listed"}}}"#
    ),
    command!("photo.clear", "photo-clear", "close", Map, View, NO_PARAMS),
    command!(
        "photo.large",
        "photo-large",
        "camera",
        Map,
        Interface,
        TOGGLE
    ),
    command!(
        "photo.lookAt",
        "photo-look-at",
        "eye",
        Map,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number"},"lon":{"type":"number"},"name":{"type":"string","description":"What stands there, written over it in the photo"}},"required":["lat","lon"]}"#
    ),
    command!(
        "photo.drive",
        "photo-drive",
        "run",
        Map,
        View,
        r#"{"type":"object","properties":{"on":{"type":"boolean","description":"Omit to toggle"},"line":{"type":"boolean","description":"Along the line drawn with the ruler, from its beginning, instead of straight on along the street"},"speed":{"type":"integer","description":"1 slow, 2 usual, 3 fast"}}}"#
    ),
    command!(
        "photo.compare",
        "photo-compare",
        "history",
        Map,
        View,
        r#"{"type":"object","properties":{"date":{"type":"string","description":"YYYY-MM-DD, one of the days there are photos of this spot (photo.date lists them), shown beside the photo with a slider between; left out, the comparison ends"}}}"#
    ),
    command!(
        "photo.filter",
        "photo-filter",
        "camera",
        Map,
        View,
        r#"{"type":"object","properties":{"round_only":{"type":"boolean","description":"Only 360° photos"},"since_year":{"type":"integer","description":"Only photos taken in this year or later; 0: of any year"}}}"#
    ),
    command!(
        "photo.copyLink",
        "photo-copy-link",
        "copy",
        Map,
        View,
        NO_PARAMS
    ),
    command!("photo.keep", "photo-keep", "bookmark", Map, View, NO_PARAMS),
    command!(
        "photo.save",
        "photo-save",
        "save",
        Map,
        View,
        r#"{"type":"object","properties":{"whole":{"type":"boolean","description":"The whole photo instead of what one looks at"}}}"#
    ),
    command!("photo.names", "photo-names", "label", Map, View, TOGGLE),
    command!(
        "photo.evenLight",
        "photo-even-light",
        "sun",
        Map,
        View,
        TOGGLE
    ),
    command!(
        "photo.measure",
        "photo-measure",
        "measure",
        Map,
        View,
        TOGGLE
    ),
    command!(
        "photo.headset",
        "photo-headset",
        "headset",
        Map,
        View,
        TOGGLE
    ),
    command!("photo.own", "photo-own", "camera", Map, Interface, TOGGLE),
    command!(
        "photo.addOwn",
        "photo-add-own",
        "add_data",
        Map,
        View,
        r#"{"type":"object","properties":{"path":{"type":"string","description":"A picture's file on this computer; left out, a dialog asks for one or more"}}}"#
    ),
    command!(
        "photo.placeOwn",
        "photo-place-own",
        "pin",
        Map,
        View,
        r#"{"type":"object","properties":{"id":{"type":"string","description":"The photo's id"},"lat":{"type":"number"},"lon":{"type":"number"},"heading_deg":{"type":"number","description":"Which way the camera looked, degrees clockwise from north"}},"required":["id","lat","lon"]}"#
    ),
    command!(
        "photo.removeOwn",
        "photo-remove-own",
        "delete",
        Map,
        View,
        r#"{"type":"object","properties":{"id":{"type":"string","description":"The photo's id; its file stays"}},"required":["id"]}"#
    ),
    command!(
        "webcam.select",
        "webcam-select",
        "camera",
        Live,
        View,
        r#"{"type":"object","properties":{"source":{"type":"string","enum":["panomax","foto_webcam","digitraffic","dgt","nzta","tfl","usgs_ashcam","geonet","usgs_rivers","caltrans","vdot","deldot","lithuania","opendatahub","roundshot","maryland","nycdot","toronto","calgary","drivebc","hongkong","singapore","arso","metnorway","wsdot","ohgo","tripcheck","nsw","qld","korea_its","ibi-ontario","ibi-alberta","ibi-yukon","ibi-newbrunswick","ibi-newfoundland","ibi-georgia","ibi-arizona","ibi-nevada","ibi-utah","ibi-wisconsin","ibi-idaho","ibi-louisiana","ibi-pennsylvania","ibi-florida","ibi-connecticut","ibi-newengland","ibi-alaska","ibi-manitoba","ibi-saskatchewan","ibi-novascotia","ibi-southafrica","ibi-northcarolina","cars-colorado","cars-minnesota","cars-newyork","iteris-southdakota","iteris-montana","iteris-southcarolina","txdot","aviationwx","vegagerdin","trafikverket","faa","vegvesen","iowa_dot","illinois","nddot","modot","austin","seattle","vancouver","ottawa","nps","ndbc","jma_volcano","noaa_gml","montenegro","kentucky","nmroads","onthesnow","usap","bas","aad","amrdc","windy"],"description":"The service publishing the camera"},"id":{"type":"string","description":"The camera's id at that service"},"view":{"type":"integer","description":"Which of the camera's views (from 0; some stations turn to several). Omit for the first"}},"required":["source","id"]}"#
    ),
    command!(
        "webcam.clear",
        "webcam-clear",
        "close",
        Live,
        View,
        NO_PARAMS
    ),
    command!(
        "webcam.source",
        "webcam-source",
        "camera",
        Live,
        View,
        r#"{"type":"object","properties":{"source":{"type":"string","enum":["panomax","foto_webcam","digitraffic","dgt","nzta","tfl","usgs_ashcam","geonet","usgs_rivers","caltrans","vdot","deldot","lithuania","opendatahub","roundshot","maryland","nycdot","toronto","calgary","drivebc","hongkong","singapore","arso","metnorway","wsdot","ohgo","tripcheck","nsw","qld","korea_its","ibi-ontario","ibi-alberta","ibi-yukon","ibi-newbrunswick","ibi-newfoundland","ibi-georgia","ibi-arizona","ibi-nevada","ibi-utah","ibi-wisconsin","ibi-idaho","ibi-louisiana","ibi-pennsylvania","ibi-florida","ibi-connecticut","ibi-newengland","ibi-alaska","ibi-manitoba","ibi-saskatchewan","ibi-novascotia","ibi-southafrica","ibi-northcarolina","cars-colorado","cars-minnesota","cars-newyork","iteris-southdakota","iteris-montana","iteris-southcarolina","txdot","aviationwx","vegagerdin","trafikverket","faa","vegvesen","iowa_dot","illinois","nddot","modot","austin","seattle","vancouver","ottawa","nps","ndbc","jma_volcano","noaa_gml","montenegro","kentucky","nmroads","onthesnow","usap","bas","aad","amrdc","windy"],"description":"The webcam service"},"on":{"type":"boolean","description":"Omit to toggle"}},"required":["source"]}"#
    ),
    command!(
        "webcam.large",
        "webcam-large",
        "camera",
        Live,
        Interface,
        TOGGLE
    ),
    command!("webcam.video", "webcam-video", "run", Live, View, TOGGLE),
    command!(
        "time.set",
        "time-set",
        "history",
        View,
        View,
        r#"{"type":"object","properties":{"time":{"type":["string","number"],"description":"now (back to the real time), an ISO 8601 date or date and time (UTC unless a zone is given), or seconds since 1970"}},"required":["time"]}"#
    ),
    command!(
        "time.step",
        "time-step",
        "history",
        View,
        View,
        r#"{"type":"object","properties":{"hours":{"type":"number","description":"Hours to move the app's time, negative to go back"}},"required":["hours"]}"#
    ),
    command!(
        "time.play",
        "time-play",
        "run",
        View,
        View,
        r#"{"type":"object","properties":{"hours_per_second":{"type":"number","description":"How fast the time runs; left out, the timeline's speed"}}}"#
    ),
    command!(
        "time.pause",
        "time-pause",
        "time_pause",
        View,
        View,
        NO_PARAMS
    ),
    command!(
        "time.speed",
        "time-speed",
        "history",
        View,
        View,
        r#"{"type":"object","properties":{"hours_per_second":{"type":"number","description":"How fast the time runs when it plays; a playing time takes it at once"}},"required":["hours_per_second"]}"#
    ),
    command!(
        "time.window",
        "time-window",
        "history",
        View,
        View,
        r#"{"type":"object","properties":{"hours":{"type":"number","description":"Timed points (earthquakes…) show when they happened within this many hours before the app's time; 0 shows all"}},"required":["hours"]}"#
    ),
    command!(
        "time.range",
        "time-range",
        "history",
        View,
        View,
        r#"{"type":"object","properties":{"days":{"type":"number","description":"How many days the timeline's track spans, 1 to 3650"}},"required":["days"]}"#
    ),
    command!(
        "time.loop",
        "time-loop",
        "loop",
        Live,
        View,
        r#"{"type":"object","properties":{"from":{"description":"The loop's start: an ISO 8601 date or seconds since 1970"},"to":{"description":"The loop's end"}},"description":"While playing, the time goes round from 'from' to 'to'; without both, the loop ends"}"#
    ),
    command!(
        "time.exportMovie",
        "time-export-movie",
        "save_as",
        File,
        Files,
        r#"{"type":"object","properties":{"path":{"type":"string","description":"Movie file to write (.mp4 is added); a bare name goes into the screenshots folder. Omit for a new name there"},"fps":{"type":"number","minimum":10,"maximum":60,"description":"Frames a second, 30 when omitted"}},"description":"The timeline's loop at the view now, as long as it takes to play at the timeline's speed (at most 10 minutes)"}"#
    ),
    command!(
        "ui.tileDiagnostics",
        "ui-tile-diagnostics",
        "stats",
        View,
        View,
        TOGGLE
    ),
    command!(
        "ui.navigatorStyle",
        "ui-navigator-style",
        "nav_controls",
        View,
        View,
        r#"{"type":"object","properties":{"style":{"type":"string","enum":["globe","classic"],"description":"globe: mini globe in the rotation ring; classic: ring, move pad and zoom slider"}},"required":["style"]}"#
    ),
    command!("ui.ribbon", "ui-ribbon", "up", View, Interface, NO_PARAMS),
    command!(
        "ui.ribbonCompact",
        "ui-ribbon-compact",
        "minimize",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.focusNext",
        "ui-focus-next",
        "tools",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.focusPrevious",
        "ui-focus-previous",
        "tools",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.ribbon.pin",
        "ui-ribbon-pin",
        "pin",
        View,
        Interface,
        r#"{"type":"object","properties":{"group":{"type":"string","description":"Ribbon group id, such as home.navigate"},"tool":{"type":"string","description":"Command id, then a space and its parameters as JSON when it has any"},"on":{"type":"boolean","description":"Omit to toggle"}},"required":["group","tool"]}"#
    ),
    command!(
        "ui.quickTools.pin",
        "ui-quick-tools-pin",
        "bookmark",
        View,
        Interface,
        r#"{"type":"object","properties":{"tool":{"type":"string","description":"Command id, then a space and its parameters as JSON when it has any"},"on":{"type":"boolean","description":"Omit to toggle"}},"required":["tool"]}"#
    ),
    command!(
        "ui.shortcut.edit",
        "ui-shortcut-edit",
        "keyboard",
        View,
        Interface,
        r#"{"type":"object","properties":{"tool":{"type":"string","description":"Command id, then a space and its parameters as JSON when it has any"}},"required":["tool"]}"#
    ),
    command!(
        "ui.shortcut.set",
        "ui-shortcut-set",
        "keyboard",
        View,
        Interface,
        r#"{"type":"object","properties":{"tool":{"type":"string","description":"Command id, then a space and its parameters as JSON when it has any"},"keys":{"type":"string","description":"Keys such as command+shift+E; empty for no shortcut; omit for the default"}},"required":["tool"]}"#
    ),
    command!(
        "ui.ribbon.resetTools",
        "ui-ribbon-reset-tools",
        "clear_all",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.theme",
        "ui-theme",
        "dark",
        View,
        View,
        r#"{"type":"object","properties":{"theme":{"type":"string","enum":["system","dark","light"]}},"required":["theme"]}"#
    ),
    command!(
        "ui.fullscreen",
        "ui-fullscreen",
        "fullscreen",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.minimize",
        "ui-minimize",
        "minimize",
        View,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.commandSearch",
        "ui-command-search",
        "command",
        View,
        Interface,
        NO_PARAMS
    ),
    // Settings.
    command!(
        "ui.settings",
        "ui-settings",
        "settings",
        File,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.key",
        "ui-key",
        "settings",
        File,
        Interface,
        r#"{"type":"object","properties":{"service":{"type":"string","description":"The service whose key to ask the user for, e.g. tomtom, mapillary, openaq, windy, eumetsat"}},"required":["service"]}"#
    ),
    command!(
        "settings.units",
        "settings-units",
        "ruler_units",
        View,
        View,
        r#"{"type":"object","properties":{"units":{"type":"string","enum":["system","metric","imperial"]}},"required":["units"]}"#
    ),
    command!(
        "settings.experience",
        "settings-experience",
        "settings",
        View,
        View,
        r#"{"type":"object","properties":{"level":{"type":"string","enum":["basic","advanced"]}},"required":["level"]}"#
    ),
    command!(
        "settings.coordinateFormat",
        "settings-coordinate-format",
        "goto_xy",
        View,
        View,
        r#"{"type":"object","properties":{"format":{"type":"string","enum":["dd","dms","ddm","utm_ups","mgrs"]}},"required":["format"]}"#
    ),
    command!(
        "settings.language",
        "settings-language",
        "globe_lang",
        View,
        View,
        r#"{"type":"object","properties":{"language":{"type":"string","enum":["system","en","pt-BR","de","es","fr","ja"]}},"required":["language"]}"#
    ),
    command!(
        "style.line",
        "style-line",
        "symbology",
        View,
        View,
        r##"{"type":"object","properties":{"line":{"type":"string","enum":["country","state","municipal","disputed","major_road","minor_road","roadworks","railway","service_rail","subway","tram","ferry","runway","taxiway","river","canal","park","time_zone"],"description":"Borders (country, state/province, municipal, disputed), roads (motorway to secondary, smaller roads, roadworks), transport (railways, yards and sidings, subways, trams, ferries, runways, taxiways), rivers, canals, park outlines or time zone lines"},"color":{"type":"string","description":"Hex colour #rrggbb or #rrggbbaa (aa is opacity)"},"width":{"type":"number","description":"Line width in points, 0.5..6"},"dash":{"type":"string","enum":["solid","dashed","dotted"]}},"required":["line"]}"##
    ),
    command!(
        "style.labelSize",
        "style-label-size",
        "label_properties",
        View,
        View,
        r#"{"type":"object","properties":{"label":{"type":"string","enum":["country","state","city","road","time_zone"]},"size":{"type":"number","description":"Font size in points before the map text scale, 6..24"}},"required":["label","size"]}"#
    ),
    command!(
        "style.reset",
        "style-reset",
        "symbology",
        View,
        // No undo: every style choice returns to its default.
        Destructive,
        NO_PARAMS
    ),
    // Help.
    command!(
        "ui.shortcuts",
        "ui-shortcuts",
        "keyboard",
        Help,
        Interface,
        NO_PARAMS
    ),
    command!(
        "help.documentation",
        "help-documentation",
        "help",
        Help,
        Interface,
        NO_PARAMS
    ),
    command!(
        "help.reportIssue",
        "help-report-issue",
        "bug",
        Help,
        Interface,
        NO_PARAMS
    ),
    command!(
        "help.copyDiagnostics",
        "help-copy-diagnostics",
        "copy",
        Help,
        Interface,
        NO_PARAMS
    ),
    command!(
        "ui.welcome",
        "ui-welcome",
        "logo",
        Help,
        Interface,
        NO_PARAMS
    ),
    command!("ui.about", "ui-about", "logo", Help, Interface, NO_PARAMS),
    command!(
        "file.exportSettings",
        "file-export-settings",
        "export",
        File,
        Interface,
        NO_PARAMS
    ),
    command!(
        "file.importSettings",
        "file-import-settings",
        "open",
        File,
        Interface,
        NO_PARAMS
    ),
    // Interface: the assistant itself needs the network, so only a person turns it off.
    command!(
        "app.workOffline",
        "app-work-offline",
        "web_data",
        File,
        Interface,
        TOGGLE
    ),
    command!(
        "app.quit",
        "app-quit",
        "close",
        File,
        Destructive,
        r#"{"type":"object","properties":{"places":{"type":"string","enum":["save","discard"],"description":"When places have unsaved changes: save them to their file first, or quit without them. Omit to ask the user"}}}"#
    ),
    // Read-only views for the assistant.
    command!(
        "info.view",
        "info-view",
        "identify",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "info.places",
        "info-places",
        "places",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "info.ruler",
        "info-ruler",
        "measure",
        Explore,
        View,
        NO_PARAMS
    ),
    command!(
        "info.data",
        "info-data",
        "identify",
        Explore,
        View,
        r#"{"type":"object","properties":{"layer":{"type":"string","description":"aircraft, vessels, satellites, cyclones or a data layer's name; omit for all shown"},"limit":{"type":"integer","description":"At most this many entries a layer"}}}"#
    ),
    command!(
        "info.here",
        "info-here",
        "identify",
        Explore,
        View,
        r#"{"type":"object","properties":{"lat":{"type":"number"},"lon":{"type":"number"}},"required":["lat","lon"],"description":"What is known about a point: coordinates in every format, ground height, country, state and municipality (null with a reason when their border tiles are not loaded), nearest named place, local times and the sun's height"}"#
    ),
];

/// The command with this id.
pub fn find(id: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|spec| spec.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_params_are_json_schema_objects() {
        let mut ids: Vec<_> = COMMANDS.iter().map(|c| c.id).collect();
        ids.sort_unstable();
        let total = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), total, "duplicate command id");
        for spec in COMMANDS {
            let schema: serde_json::Value =
                serde_json::from_str(spec.params).unwrap_or_else(|e| panic!("{}: {e}", spec.id));
            assert_eq!(schema["type"], "object", "{}", spec.id);
            assert!(schema["properties"].is_object(), "{}", spec.id);
        }
    }

    #[test]
    fn labels_and_help_exist_in_every_language() {
        for spec in COMMANDS {
            for lang in crate::language::Lang::ALL {
                assert_ne!(lang.text(spec.label), spec.label, "{}", spec.label);
                assert_ne!(lang.text(spec.help), spec.help, "{}", spec.help);
            }
        }
        for tab in Tab::ALL {
            assert_eq!(Tab::from_code(tab.code()), Some(tab));
            assert_ne!(
                crate::language::Lang::En.text(tab.label_key()),
                tab.label_key()
            );
        }
    }

    #[test]
    fn layer_enum_matches_layer_codes() {
        let spec = find("layer.show").unwrap();
        let schema: serde_json::Value = serde_json::from_str(spec.params).unwrap();
        let listed: Vec<&str> = schema["properties"]["layer"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let codes: Vec<&str> = crate::layers::MapLayer::ALL
            .iter()
            .map(|l| l.code())
            .collect();
        assert_eq!(listed, codes);
    }

    #[test]
    fn interface_commands_are_closed_to_the_assistant() {
        for spec in COMMANDS {
            if spec.reach == Reach::Interface {
                assert!(!spec.assistant_may_run(), "{}", spec.id);
            }
        }
        assert!(find("file.screenshot").unwrap().approval_reason().is_some());
        assert!(find("camera.flyTo").unwrap().approval_reason().is_none());
    }
}
