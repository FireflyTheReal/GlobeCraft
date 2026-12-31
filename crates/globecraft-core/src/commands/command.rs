//! Commands as values: [`Command::parse`] turns a command id and its JSON parameters
//! into a [`Command`], which a frontend matches on. Commands are grouped by the part of
//! GlobeCraft they act on; a frontend runs each group in one place, and a `match` on a
//! group must name every command in it, so a command added here without a handler does
//! not compile.
//!
//! The table at the end is the only place that pairs an id with its variant.
use super::params::*;
use serde_json::Value;

/// A command with its parameters, ready to run.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Camera(CameraCommand),
    Places(PlacesCommand),
    Ruler(RulerCommand),
    Files(FileCommand),
    Layers(LayerCommand),
    Worlds(WorldCommand),
    Sky(SkyCommand),
    Space(SpaceCommand),
    Sun(SunCommand),
    Data(DataCommand),
    Offline(OfflineCommand),
    Time(TimeCommand),
    Flights(FlightCommand),
    Satellites(SatelliteCommand),
    Vessels(VesselCommand),
    Airports(AirportCommand),
    Photos(PhotoCommand),
    Webcams(WebcamCommand),
    Legend(LegendCommand),
    Settings(SettingsCommand),
    Info(InfoCommand),
    Interface(InterfaceCommand),
}

/// The camera and place search: `camera.*`, `search.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum CameraCommand {
    FlyTo(FlyTo),
    Set(CameraSet),
    SearchPlace(SearchPlace),
    ClearSearch,
    ZoomIn,
    ZoomOut,
    ResetNorth,
    Tilt(Tilt),
    FieldOfView(FieldOfView),
    LookAround(LookAround),
    TopDown,
    Follow(Follow),
    Walk(Walk),
    Fly(Fly),
    GlobalView,
    AutoRotate(Switch),
}

/// The user's places: `places.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum PlacesCommand {
    AddAtCenter(PlaceText),
    Add(AddPlace),
    AddFolder(AddFolder),
    FlyTo(PlaceName),
    Remove(RemovePlace),
    Open,
    GoogleEarth,
    Save,
    SaveAs,
    Export(ExportPlaces),
    Clear,
    AddPath(AddFolder),
    AddPolygon(AddFolder),
    AddOverlay(AddOverlay),
    AddLink(AddLink),
    Viewshed(ViewshedParams),
    RefreshLink(RefreshLink),
    TransformOverlay(TransformOverlay),
    AddModel(AddModel),
    TransformModel(TransformModel),
    AddAddresses(AddAddresses),
    Photo(AddFolder),
    EditPoints(AddFolder),
    Style(PlaceStyle),
    Move(MovePlace),
    RecordTour(Switch),
    PlayTour(PlayTour),
    StopTour,
    PrerenderTour(PrerenderTour),
    ExportTourMovie(ExportTourMovie),
    ResumeTour(AddFolder),
    NewTour(AddFolder),
    GoToStop(TourStopRef),
    AddStop(AddTourStop),
    UpdateStop(TourStopRef),
    RemoveStop(TourStopRef),
    MoveStop(MoveTourStop),
    TimeStop(TimeTourStop),
}

/// The ruler and its undo history: `ruler.*`, `edit.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum RulerCommand {
    Enable(Switch),
    AddPoint(AddPoint),
    Clear,
    CloseShape(Switch),
    Profile,
    Volume(RulerVolume),
    LineOfSight(LineOfSight),
    Unit(SetRulerUnit),
    EditPoints,
    Undo,
    Redo,
}

/// Screenshots, view links and settings files: `file.*`, `view.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum FileCommand {
    CopyLink,
    GoogleMaps(GoogleMapsPlace),
    OpenLink(OpenLink),
    Screenshot(Screenshot),
    Poster(Poster),
    ScreenshotQuality(SetScreenshotQuality),
    CancelScreenshot,
    ExportSettings,
    ImportSettings,
}

/// The built-in map layers and the basemap: `layer.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum LayerCommand {
    Basemap(SetBasemap),
    WaybackRelease(WaybackRelease),
    WaybackCompare(WaybackCompare),
    LidarView(LidarView),
    Show(ShowLayer),
    Opacity(LayerOpacity),
    CloudResolution(CloudResolution),
    WindHeight(SetWindHeight),
    Solo(SoloLayer),
    TerrainExaggeration(Amount),
    FlatLiveObjects(Switch),
    Surface(Switch),
    Seafloor(Switch),
    StateAltitude(StateAltitude),
}

/// The world shown: `world.*` and the world explorer.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldCommand {
    EarthModel(SetEarthModel),
    Body(SetBody),
    Find(FindOnWorld),
    Select(SelectOnWorld),
    Show(ShowOnWorld),
    Sunset,
    Explorer,
}

/// Layers the user adds: `data.*` and the Add Data window.
#[derive(Clone, Debug, PartialEq)]
pub enum DataCommand {
    OpenAddData,
    Add(AddData),
    Search(DataSearch),
    Atlas(DataSearch),
    Services(LookAtService),
    Source(ShowSource),
    Terrain(SwitchTerrainSource),
    Buildings(SwitchBuildingModel),
    BuildingPhotos(Switch),
    Show(ShowData),
    Opacity(DataOpacity),
    Move(MoveData),
    ZoomTo(DataId),
    Remove(DataId),
}

/// The regions kept for work without a network: `offline.*`, and `ui.offline`.
#[derive(Clone, Debug, PartialEq)]
pub enum OfflineCommand {
    Open,
    Save(SaveRegion),
    List,
    Show(DataId),
    Stop(DataId),
    Resume(DataId),
    Remove(DataId),
}

/// The scene's time: `time.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum TimeCommand {
    Set(SetTime),
    Step(Hours),
    Play(Play),
    Pause,
    Speed(SetSpeed),
    Window(Hours),
    Range(Days),
    Loop(TimeLoop),
    ExportMovie(ExportTimeMovie),
}

/// The selected aircraft: `flight.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum FlightCommand {
    Select(SelectFlight),
    Clear,
}

/// The night sky: `world.sky`, `sky.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum SkyCommand {
    Open(OpenSky),
    Find(FindInSky),
    Select(SelectInSky),
    Look(LookInSky),
    LightPollution(SkyLight),
    Constellations(Switch),
    Ground(Switch),
}

/// The solar system: `world.solarSystem`, `space.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum SpaceCommand {
    Open(Switch),
    Find(FindInSpace),
    Select(SelectInSpace),
    Look(LookInSpace),
    Show(ShowInSpace),
}

/// The Sun and eclipses: `world.sun`, `sun.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum SunCommand {
    Open(Switch),
    Picture(SunPicture),
    Eclipse(ShowEclipse),
    Eclipses(ListEclipses),
    Large(Switch),
}

/// The selected satellite: `satellite.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum SatelliteCommand {
    Select(SelectSatellite),
    Clear,
}

/// The selected ship (F1): `vessel.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum VesselCommand {
    Select(SelectVessel),
    Clear,
}

/// An airport's board (F8): `airport.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum AirportCommand {
    Board(AirportBoard),
    Clear,
}

/// The street-level photo shown: `photo.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum PhotoCommand {
    Select(SelectPhoto),
    Near(PhotoPlace),
    Step(StepPhoto),
    Walk(WalkPhoto),
    Date(PhotoDate),
    Clear,
    Large(Switch),
    LookAt(PhotoTarget),
    Drive(DrivePhotos),
    Compare(PhotoDate),
    Filter(FilterPhotos),
    CopyLink,
    Keep,
    Save(SavePhoto),
    Names(Switch),
    EvenLight(Switch),
    Measure(Switch),
    Headset(Switch),
    Own(Switch),
    AddOwn(OwnPhotoFile),
    PlaceOwn(PlaceOwnPhoto),
    RemoveOwn(OwnPhotoId),
}

/// The live webcam shown: `webcam.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum WebcamCommand {
    Select(SelectWebcam),
    Clear,
    Large(Switch),
    Video(Switch),
    Source(SwitchWebcamSource),
}

/// The map legend.
#[derive(Clone, Debug, PartialEq)]
pub enum LegendCommand {
    Show(Switch),
}

/// Preferences and the map style: `settings.*`, `style.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsCommand {
    Units(SetUnits),
    Experience(SetExperience),
    CoordinateFormat(SetCoordinateFormat),
    Language(SetLanguage),
    Line(LineStyle),
    LabelSize(LabelSize),
    ResetStyle,
}

/// What the assistant can ask about: `info.*` and the place card.
#[derive(Clone, Debug, PartialEq)]
pub enum InfoCommand {
    View,
    Places,
    Ruler,
    Here(Position),
    ShowHere(Position),
    Data(DataInView),
}

/// The window, panes and the application: `ui.*`, `assistant.*`, `help.*`, `app.*`.
#[derive(Clone, Debug, PartialEq)]
pub enum InterfaceCommand {
    LayersPane,
    PlacesPane,
    AssistantPane(AskAssistant),
    StopAssistant,
    ResumeChat(ChatId),
    ForgetChat(SomeChat),
    MeasurePane,
    TourPane,
    LeftPane,
    PaneSide(SetPaneSide),
    MovePaneTab(MovePaneTab),
    NavigationControls(Switch),
    Timeline(Switch),
    TileDiagnostics(Switch),
    NavigatorStyle(SetNavigatorStyle),
    Ribbon,
    RibbonCompact,
    FocusNext,
    FocusPrevious,
    PinRibbonTool(PinRibbonTool),
    PinQuickTool(PinQuickTool),
    EditShortcut(ToolName),
    SetShortcut(SetShortcut),
    ResetRibbonTools,
    Theme(SetTheme),
    Fullscreen,
    Minimize,
    CommandSearch,
    Settings,
    Key(ServiceKey),
    Shortcuts,
    Welcome,
    Documentation,
    ReportIssue,
    CopyDiagnostics,
    About,
    WorkOffline(Switch),
    Quit(QuitChoice),
}

/// Pairs each command id with its variant: `"id" => Group(GroupEnum::Variant)`, with the
/// parameter type in parentheses for a command that takes parameters.
macro_rules! command_table {
    ($( $id:literal => $group:ident ( $kind:ident :: $variant:ident $( ( $params:ty ) )? ), )*) => {
        impl Command {
            /// Every command id the table knows, in its order.
            pub const IDS: &'static [&'static str] = &[$($id),*];

            /// The command `id` with its `params` read, or why they cannot be.
            pub fn parse(id: &str, params: &Value) -> Result<Self, String> {
                Ok(match id {
                    $( $id => Self::$group($kind::$variant $( (<$params as Params>::read(params)?) )?), )*
                    _ => return Err(format!("unknown command '{id}'")),
                })
            }

            /// The command's id.
            pub fn id(&self) -> &'static str {
                match self {
                    $( Self::$group($kind::$variant $( (command_table!(@any $params)) )?) => $id, )*
                }
            }

            /// The parameters command `id` reads, with whether each is required.
            pub fn fields(id: &str) -> Option<&'static [(&'static str, bool)]> {
                match id {
                    $( $id => Some(command_table!(@fields $($params)?)), )*
                    _ => None,
                }
            }
        }
    };
    (@any $params:ty) => { _ };
    (@fields) => { &[] };
    (@fields $params:ty) => { <$params as Params>::FIELDS };
}

command_table! {
    "camera.flyTo" => Camera(CameraCommand::FlyTo(FlyTo)),
    "camera.set" => Camera(CameraCommand::Set(CameraSet)),
    "search.place" => Camera(CameraCommand::SearchPlace(SearchPlace)),
    "search.clear" => Camera(CameraCommand::ClearSearch),
    "camera.zoomIn" => Camera(CameraCommand::ZoomIn),
    "camera.zoomOut" => Camera(CameraCommand::ZoomOut),
    "camera.resetNorth" => Camera(CameraCommand::ResetNorth),
    "camera.tilt" => Camera(CameraCommand::Tilt(Tilt)),
    "camera.fieldOfView" => Camera(CameraCommand::FieldOfView(FieldOfView)),
    "camera.lookAround" => Camera(CameraCommand::LookAround(LookAround)),
    "camera.topDown" => Camera(CameraCommand::TopDown),
    "camera.follow" => Camera(CameraCommand::Follow(Follow)),
    "camera.walk" => Camera(CameraCommand::Walk(Walk)),
    "camera.fly" => Camera(CameraCommand::Fly(Fly)),
    "camera.globalView" => Camera(CameraCommand::GlobalView),
    "camera.autoRotate" => Camera(CameraCommand::AutoRotate(Switch)),
    "places.addAtCenter" => Places(PlacesCommand::AddAtCenter(PlaceText)),
    "places.add" => Places(PlacesCommand::Add(AddPlace)),
    "places.addFolder" => Places(PlacesCommand::AddFolder(AddFolder)),
    "places.flyTo" => Places(PlacesCommand::FlyTo(PlaceName)),
    "places.remove" => Places(PlacesCommand::Remove(RemovePlace)),
    "places.open" => Places(PlacesCommand::Open),
    "places.googleEarth" => Places(PlacesCommand::GoogleEarth),
    "places.save" => Places(PlacesCommand::Save),
    "places.saveAs" => Places(PlacesCommand::SaveAs),
    "places.export" => Places(PlacesCommand::Export(ExportPlaces)),
    "places.clear" => Places(PlacesCommand::Clear),
    "places.addPath" => Places(PlacesCommand::AddPath(AddFolder)),
    "places.addPolygon" => Places(PlacesCommand::AddPolygon(AddFolder)),
    "places.addOverlay" => Places(PlacesCommand::AddOverlay(AddOverlay)),
    "places.addLink" => Places(PlacesCommand::AddLink(AddLink)),
    "places.viewshed" => Places(PlacesCommand::Viewshed(ViewshedParams)),
    "places.refreshLink" => Places(PlacesCommand::RefreshLink(RefreshLink)),
    "places.transformOverlay" => Places(PlacesCommand::TransformOverlay(TransformOverlay)),
    "places.addModel" => Places(PlacesCommand::AddModel(AddModel)),
    "places.transformModel" => Places(PlacesCommand::TransformModel(TransformModel)),
    "places.addAddresses" => Places(PlacesCommand::AddAddresses(AddAddresses)),
    "places.photo" => Places(PlacesCommand::Photo(AddFolder)),
    "places.editPoints" => Places(PlacesCommand::EditPoints(AddFolder)),
    "places.style" => Places(PlacesCommand::Style(PlaceStyle)),
    "places.move" => Places(PlacesCommand::Move(MovePlace)),
    "tour.record" => Places(PlacesCommand::RecordTour(Switch)),
    "tour.play" => Places(PlacesCommand::PlayTour(PlayTour)),
    "tour.resume" => Places(PlacesCommand::ResumeTour(AddFolder)),
    "tour.new" => Places(PlacesCommand::NewTour(AddFolder)),
    "tour.stop" => Places(PlacesCommand::StopTour),
    "tour.prerender" => Places(PlacesCommand::PrerenderTour(PrerenderTour)),
    "tour.exportMovie" => Places(PlacesCommand::ExportTourMovie(ExportTourMovie)),
    "tour.goToStop" => Places(PlacesCommand::GoToStop(TourStopRef)),
    "tour.addStop" => Places(PlacesCommand::AddStop(AddTourStop)),
    "tour.updateStop" => Places(PlacesCommand::UpdateStop(TourStopRef)),
    "tour.removeStop" => Places(PlacesCommand::RemoveStop(TourStopRef)),
    "tour.moveStop" => Places(PlacesCommand::MoveStop(MoveTourStop)),
    "tour.timeStop" => Places(PlacesCommand::TimeStop(TimeTourStop)),
    "ruler.enable" => Ruler(RulerCommand::Enable(Switch)),
    "ruler.addPoint" => Ruler(RulerCommand::AddPoint(AddPoint)),
    "ruler.clear" => Ruler(RulerCommand::Clear),
    "ruler.closeShape" => Ruler(RulerCommand::CloseShape(Switch)),
    "ruler.profile" => Ruler(RulerCommand::Profile),
    "ruler.volume" => Ruler(RulerCommand::Volume(RulerVolume)),
    "ruler.lineOfSight" => Ruler(RulerCommand::LineOfSight(LineOfSight)),
    "ruler.unit" => Ruler(RulerCommand::Unit(SetRulerUnit)),
    "ruler.editPoints" => Ruler(RulerCommand::EditPoints),
    "edit.undo" => Ruler(RulerCommand::Undo),
    "edit.redo" => Ruler(RulerCommand::Redo),
    "view.copyLink" => Files(FileCommand::CopyLink),
    "view.googleMaps" => Files(FileCommand::GoogleMaps(GoogleMapsPlace)),
    "view.openLink" => Files(FileCommand::OpenLink(OpenLink)),
    "file.screenshot" => Files(FileCommand::Screenshot(Screenshot)),
    "file.poster" => Files(FileCommand::Poster(Poster)),
    "file.screenshotQuality" => Files(FileCommand::ScreenshotQuality(SetScreenshotQuality)),
    "file.cancelScreenshot" => Files(FileCommand::CancelScreenshot),
    "file.exportSettings" => Files(FileCommand::ExportSettings),
    "file.importSettings" => Files(FileCommand::ImportSettings),
    "ui.offline" => Offline(OfflineCommand::Open),
    "offline.save" => Offline(OfflineCommand::Save(SaveRegion)),
    "offline.list" => Offline(OfflineCommand::List),
    "offline.show" => Offline(OfflineCommand::Show(DataId)),
    "offline.stop" => Offline(OfflineCommand::Stop(DataId)),
    "offline.resume" => Offline(OfflineCommand::Resume(DataId)),
    "offline.remove" => Offline(OfflineCommand::Remove(DataId)),
    "ui.addData" => Data(DataCommand::OpenAddData),
    "data.add" => Data(DataCommand::Add(AddData)),
    "data.source" => Data(DataCommand::Source(ShowSource)),
    "data.terrain" => Data(DataCommand::Terrain(SwitchTerrainSource)),
    "data.buildings" => Data(DataCommand::Buildings(SwitchBuildingModel)),
    "data.buildingPhotos" => Data(DataCommand::BuildingPhotos(Switch)),
    "data.search" => Data(DataCommand::Search(DataSearch)),
    "data.atlas" => Data(DataCommand::Atlas(DataSearch)),
    "data.services" => Data(DataCommand::Services(LookAtService)),
    "data.show" => Data(DataCommand::Show(ShowData)),
    "data.opacity" => Data(DataCommand::Opacity(DataOpacity)),
    "data.move" => Data(DataCommand::Move(MoveData)),
    "data.zoomTo" => Data(DataCommand::ZoomTo(DataId)),
    "data.remove" => Data(DataCommand::Remove(DataId)),
    "layer.basemap" => Layers(LayerCommand::Basemap(SetBasemap)),
    "layer.waybackRelease" => Layers(LayerCommand::WaybackRelease(WaybackRelease)),
    "layer.waybackCompare" => Layers(LayerCommand::WaybackCompare(WaybackCompare)),
    "layer.lidarView" => Layers(LayerCommand::LidarView(LidarView)),
    "layer.show" => Layers(LayerCommand::Show(ShowLayer)),
    "layer.opacity" => Layers(LayerCommand::Opacity(LayerOpacity)),
    "layer.windHeight" => Layers(LayerCommand::WindHeight(SetWindHeight)),
    "layer.cloudResolution" => Layers(LayerCommand::CloudResolution(CloudResolution)),
    "layer.solo" => Layers(LayerCommand::Solo(SoloLayer)),
    "layer.terrainExaggeration" => Layers(LayerCommand::TerrainExaggeration(Amount)),
    "layer.flatLiveObjects" => Layers(LayerCommand::FlatLiveObjects(Switch)),
    "layer.surface" => Layers(LayerCommand::Surface(Switch)),
    "layer.seafloor" => Layers(LayerCommand::Seafloor(Switch)),
    "layer.stateAltitude" => Layers(LayerCommand::StateAltitude(StateAltitude)),
    "world.earthModel" => Worlds(WorldCommand::EarthModel(SetEarthModel)),
    "world.body" => Worlds(WorldCommand::Body(SetBody)),
    "world.find" => Worlds(WorldCommand::Find(FindOnWorld)),
    "world.select" => Worlds(WorldCommand::Select(SelectOnWorld)),
    "world.show" => Worlds(WorldCommand::Show(ShowOnWorld)),
    "world.sunset" => Worlds(WorldCommand::Sunset),
    "ui.explorer" => Worlds(WorldCommand::Explorer),
    "world.solarSystem" => Space(SpaceCommand::Open(Switch)),
    "space.find" => Space(SpaceCommand::Find(FindInSpace)),
    "space.select" => Space(SpaceCommand::Select(SelectInSpace)),
    "space.look" => Space(SpaceCommand::Look(LookInSpace)),
    "space.show" => Space(SpaceCommand::Show(ShowInSpace)),
    "world.sun" => Sun(SunCommand::Open(Switch)),
    "sun.picture" => Sun(SunCommand::Picture(SunPicture)),
    "sun.eclipse" => Sun(SunCommand::Eclipse(ShowEclipse)),
    "sun.eclipses" => Sun(SunCommand::Eclipses(ListEclipses)),
    "sun.large" => Sun(SunCommand::Large(Switch)),
    "world.sky" => Sky(SkyCommand::Open(OpenSky)),
    "sky.find" => Sky(SkyCommand::Find(FindInSky)),
    "sky.select" => Sky(SkyCommand::Select(SelectInSky)),
    "sky.look" => Sky(SkyCommand::Look(LookInSky)),
    "sky.lightPollution" => Sky(SkyCommand::LightPollution(SkyLight)),
    "sky.constellations" => Sky(SkyCommand::Constellations(Switch)),
    "sky.ground" => Sky(SkyCommand::Ground(Switch)),
    "ui.pane.layers" => Interface(InterfaceCommand::LayersPane),
    "ui.pane.places" => Interface(InterfaceCommand::PlacesPane),
    "ui.pane.assistant" => Interface(InterfaceCommand::AssistantPane(AskAssistant)),
    "assistant.stop" => Interface(InterfaceCommand::StopAssistant),
    "assistant.resume" => Interface(InterfaceCommand::ResumeChat(ChatId)),
    "assistant.forget" => Interface(InterfaceCommand::ForgetChat(SomeChat)),
    "ui.pane.measure" => Interface(InterfaceCommand::MeasurePane),
    "ui.pane.tour" => Interface(InterfaceCommand::TourPane),
    "ui.leftPane" => Interface(InterfaceCommand::LeftPane),
    "ui.pane.side" => Interface(InterfaceCommand::PaneSide(SetPaneSide)),
    "ui.pane.moveTab" => Interface(InterfaceCommand::MovePaneTab(MovePaneTab)),
    "ui.navigationControls" => Interface(InterfaceCommand::NavigationControls(Switch)),
    "ui.legend" => Legend(LegendCommand::Show(Switch)),
    "ui.timeline" => Interface(InterfaceCommand::Timeline(Switch)),
    "ui.here" => Info(InfoCommand::ShowHere(Position)),
    "flight.select" => Flights(FlightCommand::Select(SelectFlight)),
    "satellite.select" => Satellites(SatelliteCommand::Select(SelectSatellite)),
    "satellite.clear" => Satellites(SatelliteCommand::Clear),
    "vessel.select" => Vessels(VesselCommand::Select(SelectVessel)),
    "vessel.clear" => Vessels(VesselCommand::Clear),
    "airport.board" => Airports(AirportCommand::Board(AirportBoard)),
    "airport.clear" => Airports(AirportCommand::Clear),
    "flight.clear" => Flights(FlightCommand::Clear),
    "photo.select" => Photos(PhotoCommand::Select(SelectPhoto)),
    "photo.near" => Photos(PhotoCommand::Near(PhotoPlace)),
    "photo.step" => Photos(PhotoCommand::Step(StepPhoto)),
    "photo.walk" => Photos(PhotoCommand::Walk(WalkPhoto)),
    "photo.date" => Photos(PhotoCommand::Date(PhotoDate)),
    "photo.clear" => Photos(PhotoCommand::Clear),
    "photo.large" => Photos(PhotoCommand::Large(Switch)),
    "photo.lookAt" => Photos(PhotoCommand::LookAt(PhotoTarget)),
    "photo.drive" => Photos(PhotoCommand::Drive(DrivePhotos)),
    "photo.compare" => Photos(PhotoCommand::Compare(PhotoDate)),
    "photo.filter" => Photos(PhotoCommand::Filter(FilterPhotos)),
    "photo.copyLink" => Photos(PhotoCommand::CopyLink),
    "photo.keep" => Photos(PhotoCommand::Keep),
    "photo.save" => Photos(PhotoCommand::Save(SavePhoto)),
    "photo.names" => Photos(PhotoCommand::Names(Switch)),
    "photo.evenLight" => Photos(PhotoCommand::EvenLight(Switch)),
    "photo.measure" => Photos(PhotoCommand::Measure(Switch)),
    "photo.headset" => Photos(PhotoCommand::Headset(Switch)),
    "photo.own" => Photos(PhotoCommand::Own(Switch)),
    "photo.addOwn" => Photos(PhotoCommand::AddOwn(OwnPhotoFile)),
    "photo.placeOwn" => Photos(PhotoCommand::PlaceOwn(PlaceOwnPhoto)),
    "photo.removeOwn" => Photos(PhotoCommand::RemoveOwn(OwnPhotoId)),
    "webcam.select" => Webcams(WebcamCommand::Select(SelectWebcam)),
    "webcam.clear" => Webcams(WebcamCommand::Clear),
    "webcam.large" => Webcams(WebcamCommand::Large(Switch)),
    "webcam.video" => Webcams(WebcamCommand::Video(Switch)),
    "webcam.source" => Webcams(WebcamCommand::Source(SwitchWebcamSource)),
    "time.set" => Time(TimeCommand::Set(SetTime)),
    "time.step" => Time(TimeCommand::Step(Hours)),
    "time.play" => Time(TimeCommand::Play(Play)),
    "time.pause" => Time(TimeCommand::Pause),
    "time.speed" => Time(TimeCommand::Speed(SetSpeed)),
    "time.window" => Time(TimeCommand::Window(Hours)),
    "time.range" => Time(TimeCommand::Range(Days)),
    "time.loop" => Time(TimeCommand::Loop(TimeLoop)),
    "time.exportMovie" => Time(TimeCommand::ExportMovie(ExportTimeMovie)),
    "ui.tileDiagnostics" => Interface(InterfaceCommand::TileDiagnostics(Switch)),
    "ui.navigatorStyle" => Interface(InterfaceCommand::NavigatorStyle(SetNavigatorStyle)),
    "ui.ribbon" => Interface(InterfaceCommand::Ribbon),
    "ui.ribbonCompact" => Interface(InterfaceCommand::RibbonCompact),
    "ui.focusNext" => Interface(InterfaceCommand::FocusNext),
    "ui.focusPrevious" => Interface(InterfaceCommand::FocusPrevious),
    "ui.ribbon.pin" => Interface(InterfaceCommand::PinRibbonTool(PinRibbonTool)),
    "ui.quickTools.pin" => Interface(InterfaceCommand::PinQuickTool(PinQuickTool)),
    "ui.shortcut.edit" => Interface(InterfaceCommand::EditShortcut(ToolName)),
    "ui.shortcut.set" => Interface(InterfaceCommand::SetShortcut(SetShortcut)),
    "ui.ribbon.resetTools" => Interface(InterfaceCommand::ResetRibbonTools),
    "ui.theme" => Interface(InterfaceCommand::Theme(SetTheme)),
    "ui.fullscreen" => Interface(InterfaceCommand::Fullscreen),
    "ui.minimize" => Interface(InterfaceCommand::Minimize),
    "ui.commandSearch" => Interface(InterfaceCommand::CommandSearch),
    "ui.settings" => Interface(InterfaceCommand::Settings),
    "ui.key" => Interface(InterfaceCommand::Key(ServiceKey)),
    "settings.units" => Settings(SettingsCommand::Units(SetUnits)),
    "settings.experience" => Settings(SettingsCommand::Experience(SetExperience)),
    "settings.coordinateFormat" => Settings(SettingsCommand::CoordinateFormat(SetCoordinateFormat)),
    "settings.language" => Settings(SettingsCommand::Language(SetLanguage)),
    "style.line" => Settings(SettingsCommand::Line(LineStyle)),
    "style.labelSize" => Settings(SettingsCommand::LabelSize(LabelSize)),
    "style.reset" => Settings(SettingsCommand::ResetStyle),
    "ui.shortcuts" => Interface(InterfaceCommand::Shortcuts),
    "help.documentation" => Interface(InterfaceCommand::Documentation),
    "help.reportIssue" => Interface(InterfaceCommand::ReportIssue),
    "help.copyDiagnostics" => Interface(InterfaceCommand::CopyDiagnostics),
    "ui.welcome" => Interface(InterfaceCommand::Welcome),
    "ui.about" => Interface(InterfaceCommand::About),
    "app.workOffline" => Interface(InterfaceCommand::WorkOffline(Switch)),
    "app.quit" => Interface(InterfaceCommand::Quit(QuitChoice)),
    "info.view" => Info(InfoCommand::View),
    "info.places" => Info(InfoCommand::Places),
    "info.ruler" => Info(InfoCommand::Ruler),
    "info.here" => Info(InfoCommand::Here(Position)),
    "info.data" => Info(InfoCommand::Data(DataInView)),
}

#[cfg(test)]
mod tests {
    use super::super::COMMANDS;
    use super::*;
    use serde_json::json;

    /// The catalog and the table name the same commands, each once.
    #[test]
    fn the_table_has_every_catalog_command_once() {
        let catalog: Vec<&str> = COMMANDS.iter().map(|spec| spec.id).collect();
        let mut table = Command::IDS.to_vec();
        table.sort_unstable();
        let unique = table.len();
        table.dedup();
        assert_eq!(unique, table.len(), "a command is in the table twice");
        let mut sorted = catalog.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, table);
    }

    /// Each command's parameter struct has exactly the parameters its schema (what the
    /// assistant reads) describes, and requires only parameters the schema requires.
    /// It may accept more than the schema promises: the ribbon's Search button runs
    /// `search.place` without a query, which the assistant must give.
    #[test]
    fn parameter_structs_match_their_schemas() {
        for spec in COMMANDS {
            let schema: Value = serde_json::from_str(spec.params).unwrap();
            let required: Vec<&str> = schema["required"]
                .as_array()
                .map(|names| names.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let mut described: Vec<&str> = schema["properties"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            let fields = Command::fields(spec.id).unwrap();
            let mut read: Vec<&str> = fields.iter().map(|(name, _)| *name).collect();
            described.sort_unstable();
            read.sort_unstable();
            assert_eq!(read, described, "{}: struct and schema differ", spec.id);
            for (name, needed) in fields {
                assert!(
                    !needed || required.contains(name),
                    "{}: {name} is required, but the schema does not say so",
                    spec.id
                );
            }
        }
    }

    /// Every command reads parameters its schema allows: each property set to a value
    /// of the schema's type (an enum's first value), and only the required ones.
    #[test]
    fn every_command_parses_what_its_schema_describes() {
        fn sample(property: &Value) -> Value {
            if let Some(first) = property["enum"]
                .as_array()
                .and_then(|values| values.first())
            {
                return first.clone();
            }
            match &property["type"] {
                Value::String(kind) => match kind.as_str() {
                    "number" => json!(1.5),
                    "integer" => json!(2),
                    "boolean" => json!(true),
                    _ => json!("text"),
                },
                // `time` takes text or a number.
                _ => json!("now"),
            }
        }
        for spec in COMMANDS {
            let schema: Value = serde_json::from_str(spec.params).unwrap();
            let properties = schema["properties"].as_object().unwrap();
            let all: serde_json::Map<String, Value> = properties
                .iter()
                .map(|(name, property)| (name.clone(), sample(property)))
                .collect();
            let command = Command::parse(spec.id, &Value::Object(all))
                .unwrap_or_else(|error| panic!("{}: {error}", spec.id));
            assert_eq!(command.id(), spec.id);
            let required: serde_json::Map<String, Value> = properties
                .iter()
                .filter(|(name, _)| {
                    schema["required"]
                        .as_array()
                        .is_some_and(|names| names.iter().any(|n| n == *name))
                })
                .map(|(name, property)| (name.clone(), sample(property)))
                .collect();
            let missing_optional = Command::parse(spec.id, &Value::Object(required));
            assert!(missing_optional.is_ok(), "{}", spec.id);
        }
        assert_eq!(
            Command::parse("camera.nowhere", &json!({})).unwrap_err(),
            "unknown command 'camera.nowhere'"
        );
        assert_eq!(
            Command::parse("camera.flyTo", &json!({"lat": 1})).unwrap_err(),
            "lon is required"
        );
    }
}
