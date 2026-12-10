import CoreLocation
import CoreMotion
import Foundation
import Network
import SwiftUI
import UIKit

/// A JSON number as points (JSONSerialization gives NSNumber).
private func cg(_ value: Any?) -> CGFloat {
    CGFloat((value as? NSNumber)?.doubleValue ?? 0)
}

/// A name on the frame shown, in points (crates/globecraft-mobile/src/overlays.rs).
struct MapLabel {
    let x: CGFloat
    let y: CGFloat
    /// 0 country, 1 state, 2 city.
    let kind: Int
    let text: String
}

/// A marker on the frame shown: "me" (with an accuracy radius), "pin", "place", "station".
struct Marker {
    let x: CGFloat
    let y: CGFloat
    let kind: String
    let text: String
    let radius: CGFloat
    /// A dot's colour (`#rrggbb`).
    let colour: String
    /// A plane's heading on screen, degrees clockwise from up, and its kind.
    let angle: Double
    let planeKind: String
}

/// A line on the ground in screen points.
struct GroundPath {
    let points: [CGPoint]
    let colour: String
    let width: CGFloat
    let dashed: Bool
}

/// A point of a live feed or the library: what a tap on it shows.
struct InfoCard {
    let title: String
    let lines: [String]
    let url: URL?
    /// What Follow rides with, and the satellite whose passes can be asked for.
    var follow: String? = nil
    var norad: String? = nil
    /// An airport's code: its board of flights can be asked for.
    var board: String? = nil
}

/// One flight on an airport's board.
struct BoardFlight: Identifiable {
    let id: String
    let line: String
    let arriving: Bool
}

/// A regional terrain model and whether it is used.
struct TerrainSource: Identifiable {
    let id: String
    let name: String
    let on: Bool
}

/// A service a key can be given for.
struct KeyService: Identifiable {
    let id: String
    let name: String

    static let all = [
        KeyService(id: "openaq", name: "OpenAQ"),
        KeyService(id: "windy", name: "Windy Webcams"),
        KeyService(id: "mapillary", name: "Mapillary"),
    ]
}

/// One switch of the catalogue (live feeds and the Data Sources library).
struct CatalogueEntry: Identifiable {
    let id: String
    let name: String
    let group: String
    let help: String
    var on: Bool
}

/// A plane's details for the sheet.
struct PlaneInfo {
    let title: String
    let lines: [String]
}

struct Basemap: Identifiable {
    let code: String
    let name: String
    var id: String { code }
}

struct SearchResult: Identifiable {
    let id = UUID()
    let name: String
    let lat: Double
    let lon: Double
    let alt: Double
}

struct Pass: Identifiable {
    let id = UUID()
    let rise: Date
    let set: Date
    let peakDegrees: Int
    let visible: Bool
}

struct PickedPlace {
    let lat: Double
    let lon: Double
    let country: String?
    let elevation: Double?
    let localTime: String?
}

/// What the bottom sheet shows.
enum SheetContent: Identifiable {
    case searching
    case results(query: String, results: [SearchResult], error: String?)
    case layers
    case place(PickedPlace)
    case passesLoading
    case board(code: String, flights: [BoardFlight]?, error: String?)
    case passes(name: String, passes: [Pass])
    case places([SearchResult])
    case plane(PlaneInfo)
    case myPlaces
    case info(InfoCard)
    case catalogue
    case terrain
    case measure
    case viewshed
    case settings

    var id: String {
        switch self {
        case .searching: return "searching"
        case .results: return "results"
        case .layers: return "layers"
        case .place: return "place"
        case .passesLoading, .passes: return "passes"
        case .board: return "board"
        case .places: return "places"
        case .plane: return "plane"
        case .myPlaces: return "my_places"
        case .info: return "info"
        case .catalogue: return "catalogue"
        case .terrain: return "terrain"
        case .measure: return "measure"
        case .viewshed: return "viewshed"
        case .settings: return "settings"
        }
    }
}

/// The app's state around the Rust globe: its calls, what the sheet shows, and the
/// device's position, heading, motion and network.
final class GlobeModel: NSObject, ObservableObject, CLLocationManagerDelegate {
    let globe: OpaquePointer?
    @Published var stats = ""
    @Published var showStats = false
    @Published var lines: [Float] = []
    @Published var labels: [MapLabel] = []
    @Published var markers: [Marker] = []
    @Published var paths: [GroundPath] = []
    @Published var catalogue: [CatalogueEntry] = []
    @Published var waybackDates: [String] = []
    @Published var waybackIndex = 0
    @Published var globeOptions: [String: Any] = [:]
    @Published var terrainSources: [TerrainSource] = []
    /// Measuring: taps on the globe add points.
    @Published var measuring = false
    @Published var measureText = ""
    @Published var heading: Double = 0
    @Published var tilted = false
    @Published var sheet: SheetContent?
    @Published var detent: PresentationDetent = .medium
    @Published var layers: [String: Any] = [:]
    @Published var basemaps: [Basemap] = []
    @Published var downloadText: String?
    @Published var toast: String?
    @Published var timeOffsetHours: Double = 0 {
        didSet { call("time_offset", ["secs": timeOffsetHours * 3600]); wake?() }
    }
    @Published var motionQuality: Double = UserDefaults.standard.object(forKey: "motion") as? Double ?? 0.5 {
        didSet {
            call("motion_quality", ["share": motionQuality])
            UserDefaults.standard.set(motionQuality, forKey: "motion")
        }
    }
    @Published var lookAround = false {
        didSet {
            if lookAround { startMotion() } else { stopMotion() }
        }
    }
    /// The timeline plays: an hour of sun a second, round the day it spans.
    @Published var playing = false {
        didSet {
            playTimer?.invalidate()
            playTimer = nil
            guard playing else { return }
            playTimer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
                guard let self else { return }
                let next = self.timeOffsetHours + 0.25
                self.timeOffsetHours = next > 24 ? -24 : next
            }
        }
    }
    private var playTimer: Timer?
    /// The map turns with the phone (a second tap on My Location).
    @Published var compassFollow = false

    /// Asks the globe view for frames again (set by the view).
    var wake: (() -> Void)?
    private let locations = CLLocationManager()
    private let motion = CMMotionManager()
    private let network = NWPathMonitor()
    private var located = false
    private var locateWhenFound = false
    private var followTilt = 0.0
    private var lastStatus: CFTimeInterval = 0

    override init() {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let dir = support.appendingPathComponent("GlobeCraft", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let language = Locale.preferredLanguages.first ?? "en"
        globe = gc_globe_new(dir.path, ProcessInfo.processInfo.physicalMemory, language)
        super.init()
        locations.delegate = self
        call("motion_quality", ["share": motionQuality])
        // The layers as they were last time.
        if let saved = UserDefaults.standard.string(forKey: "layers"), let globe {
            gc_string_free(gc_call(globe, "set_layers", saved))
        }
        for id in UserDefaults.standard.stringArray(forKey: "extras") ?? [] {
            call("set_extra", ["id": id, "on": true])
        }
        if let index = UserDefaults.standard.object(forKey: "wayback") as? Int {
            call("set_wayback", ["index": index])
        }
        if let saved = UserDefaults.standard.string(forKey: "globe"), let globe {
            gc_string_free(gc_call(globe, "set_globe_options", saved))
        }
        network.pathUpdateHandler = { [weak self] path in
            let metered = path.status != .satisfied || path.isExpensive || path.isConstrained
            DispatchQueue.main.async {
                self?.call("metered", ["on": metered])
                self?.wake?()
            }
        }
        network.start(queue: .global(qos: .utility))
        NotificationCenter.default.addObserver(
            forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main
        ) { [weak self] _ in self?.call("trim_memory") }
        refreshLayers()
        keepLiveMoving()
    }

    deinit {
        network.cancel()
        gc_globe_free(globe)
    }

    // MARK: Calls

    @discardableResult
    func call(_ name: String, _ args: [String: Any] = [:]) -> String? {
        guard let globe else { return nil }
        let data = (try? JSONSerialization.data(withJSONObject: args)) ?? Data("{}".utf8)
        let json = String(data: data, encoding: .utf8) ?? "{}"
        guard let answer = gc_call(globe, name, json) else { return nil }
        defer { gc_string_free(answer) }
        return String(cString: answer)
    }

    func callObject(_ name: String, _ args: [String: Any] = [:]) -> [String: Any]? {
        guard let text = call(name, args), let data = text.data(using: .utf8) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    func callArray(_ name: String, _ args: [String: Any] = [:]) -> [[String: Any]] {
        guard let text = call(name, args), let data = text.data(using: .utf8) else { return [] }
        return ((try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]]) ?? []
    }

    // MARK: Frames

    /// A new frame is on screen: its borders, names and markers changed.
    func frameShown() {
        guard let globe else { return }
        var count = 0
        if let pointer = gc_lines(globe, &count), count > 0 {
            lines = Array(UnsafeBufferPointer(start: pointer, count: count))
        } else {
            lines = []
        }
        labels = callArray("labels").map {
            MapLabel(x: cg($0["x"]), y: cg($0["y"]),
                     kind: $0["k"] as? Int ?? 2, text: $0["t"] as? String ?? "")
        }
        refreshMarkers()
        refreshCamera()
    }

    func refreshPaths() {
        paths = callArray("paths").map { entry in
            let flat = (entry["p"] as? [NSNumber] ?? []).map { CGFloat($0.doubleValue) }
            let points = stride(from: 0, to: flat.count - 1, by: 2).map { CGPoint(x: flat[$0], y: flat[$0 + 1]) }
            return GroundPath(points: points, colour: entry["c"] as? String ?? "#ffffff",
                              width: cg(entry["w"]), dashed: entry["d"] as? Bool ?? false)
        }
    }

    func refreshMarkers() {
        refreshPaths()
        markers = callArray("markers").map {
            Marker(x: cg($0["x"]), y: cg($0["y"]),
                   kind: $0["k"] as? String ?? "", text: $0["t"] as? String ?? "",
                   radius: cg($0["r"]), colour: $0["c"] as? String ?? "",
                   angle: ($0["a"] as? NSNumber)?.doubleValue ?? 0,
                   planeKind: $0["c"] as? String ?? "")
        }
    }

    func refreshCamera() {
        guard let camera = callObject("camera") else { return }
        heading = camera["heading"] as? Double ?? 0
        tilted = (camera["tilt"] as? Double ?? 0) > 1
    }

    /// Every display refresh while the globe ticks: the Rust side's answers.
    func poll(at time: CFTimeInterval) {
        while let message = callObject("message") {
            if message["query"] != nil {
                showResults(message)
            } else if let passes = message["passes"] as? [[String: Any]] {
                if let error = message["error"] as? String { toast = error }
                sheet = .passes(name: message["name"] as? String ?? "", passes: passes.map {
                    Pass(rise: Date(timeIntervalSince1970: $0["rise"] as? Double ?? 0),
                         set: Date(timeIntervalSince1970: $0["set"] as? Double ?? 0),
                         peakDegrees: Int(($0["peak_deg"] as? Double ?? 0).rounded()),
                         visible: $0["visible"] as? Bool ?? false)
                })
                detent = .medium
            } else if let places = message["places"] as? [[String: Any]] {
                tours = message["tours"] as? [String] ?? tours
                let list = places.map {
                    SearchResult(name: $0["name"] as? String ?? "", lat: $0["lat"] as? Double ?? 0,
                                 lon: $0["lon"] as? Double ?? 0, alt: 3)
                }
                sheet = .places(list)
                detent = .medium
                if let first = list.first {
                    call("fly_to", ["lat": first.lat, "lon": first.lon, "alt": 50])
                    call("clear_pin")
                }
            } else if let board = message["board"] as? [String: Any] {
                showBoard(board)
            } else if let error = message["kml_error"] as? String {
                toast = String(format: NSLocalizedString("kml_failed", comment: ""), error)
            }
        }
        if time - lastStatus > 0.5 {
            lastStatus = time
            if let status = callObject("download_status") {
                let total = status["total"] as? Int ?? 0
                let done = total - (status["left"] as? Int ?? 0)
                let key = status["metered"] as? Bool == true ? "offline_waiting" : "offline_progress"
                downloadText = String(format: NSLocalizedString(key, comment: ""), done, total)
            } else {
                downloadText = nil
            }
        }
    }

    // MARK: Search and places

    func search(_ text: String) {
        let query = text.trimmingCharacters(in: .whitespaces)
        guard !query.isEmpty else { return }
        if query.hasPrefix("globecraft://"), callObject("open_link", ["text": query])?["ok"] as? Bool == true {
            wake?()
            return
        }
        call("search", ["q": query])
        sheet = .searching
        detent = .height(80)
        wake?()
    }

    private func showResults(_ answer: [String: Any]) {
        let results = (answer["results"] as? [[String: Any]] ?? []).map {
            SearchResult(name: $0["name"] as? String ?? "", lat: $0["lat"] as? Double ?? 0,
                         lon: $0["lon"] as? Double ?? 0, alt: $0["alt"] as? Double ?? 10)
        }
        sheet = .results(query: answer["query"] as? String ?? "", results: results, error: answer["error"] as? String)
        detent = .medium
    }

    func fly(to result: SearchResult) {
        call("fly_to", ["lat": result.lat, "lon": result.lon, "alt": result.alt])
        detent = .height(80)
        wake?()
    }

    func pick(x: CGFloat, y: CGFloat) {
        guard let place = callObject("pick", ["x": x, "y": y]) else { return }
        UIImpactFeedbackGenerator(style: .medium).impactOccurred()
        sheet = .place(PickedPlace(lat: place["lat"] as? Double ?? 0, lon: place["lon"] as? Double ?? 0,
                                   country: place["country"] as? String,
                                   elevation: place["elevation_m"] as? Double,
                                   localTime: place["local_time"] as? String))
        detent = .height(80)
    }

    /// A tap on a plane, the station or a place shows what it is.
    func tapMarker(x: CGFloat, y: CGFloat) {
        if measuring {
            showMeasure(callObject("measure_add", ["x": x, "y": y]))
            UISelectionFeedbackGenerator().selectionChanged()
            refreshMarkers()
            return
        }
        guard let marker = callObject("marker_at", ["x": x, "y": y]) else { return }
        UISelectionFeedbackGenerator().selectionChanged()
        switch marker["k"] as? String {
        case "plane":
            var title = (marker["callsign"] as? String) ?? ""
            if title.isEmpty { title = ((marker["hex"] as? String) ?? "").uppercased() }
            var first: [String] = []
            if let feet = (marker["altitude_ft"] as? NSNumber)?.doubleValue {
                first.append("\(Int(feet.rounded())) ft (\(Int((feet * 0.3048).rounded())) m)")
            }
            if let knots = (marker["speed_kt"] as? NSNumber)?.doubleValue {
                first.append("\(Int(knots.rounded())) kt (\(Int((knots * 1.852).rounded())) km/h)")
            }
            let second = ["type", "registration", "squawk"].compactMap { marker[$0] as? String }
            sheet = .info(InfoCard(title: title,
                                   lines: [first.joined(separator: " · "), second.joined(separator: " · ")].filter { !$0.isEmpty },
                                   url: nil, follow: marker["follow"] as? String))
            detent = .height(80)
        case "station":
            askPasses()
        case "info":
            sheet = .info(InfoCard(title: marker["title"] as? String ?? "",
                                   lines: marker["lines"] as? [String] ?? [],
                                   url: (marker["url"] as? String).flatMap(URL.init(string:)),
                                   follow: marker["follow"] as? String,
                                   norad: marker["norad"] as? String,
                                   board: marker["board"] as? String))
            detent = .height(80)
        case "place":
            let place = SearchResult(name: marker["name"] as? String ?? "", lat: marker["lat"] as? Double ?? 0,
                                     lon: marker["lon"] as? Double ?? 0, alt: 3)
            sheet = .places([place])
            detent = .height(80)
        default:
            break
        }
    }

    /// While planes, the station or the clouds show, the globe is looked at again on a
    /// timer: planes move every second, the station every few seconds.
    private var liveTimer: Timer?
    /// The wind's strokes (eight floats each) and the timer that moves them on.
    @Published var wind: [Float] = []
    private var windTimer: Timer?

    private func stepWind() {
        guard let globe else { return }
        var count = 0
        if let pointer = gc_wind(globe, &count), count > 0 {
            wind = Array(UnsafeBufferPointer(start: pointer, count: count))
        } else if !wind.isEmpty {
            wind = []
        }
    }

    func keepLiveMoving() {
        liveTimer?.invalidate()
        liveTimer = nil
        let planes = layer("aircraft")
        // The clouds too: a cloud map that arrived is drawn on the next look.
        let live = callObject("live")
        let extras = live?["live"] as? Bool ?? false
        windTimer?.invalidate()
        windTimer = nil
        if live?["wind"] as? Bool ?? false {
            windTimer = Timer.scheduledTimer(withTimeInterval: 1.0 / 30, repeats: true) { [weak self] _ in
                self?.stepWind()
            }
        } else {
            wind = []
        }
        guard planes || extras || layer("station") || layer("clouds") || layer("radar") else { return }
        liveTimer = Timer.scheduledTimer(withTimeInterval: planes ? 1 : 3, repeats: true) { [weak self] _ in
            self?.refreshMarkers()
            self?.wake?()
        }
    }

    // MARK: Tours, follow, passes

    @Published var tours: [String] = []

    func playTour(_ index: Int) {
        call("play_tour", ["index": index])
        detent = .height(80)
        wake?()
    }

    func follow(_ id: String) {
        if callObject("follow", ["id": id])?["ok"] as? Bool == true {
            UINotificationFeedbackGenerator().notificationOccurred(.success)
            detent = .height(80)
            wake?()
        }
    }

    func satellitePasses(_ norad: String) {
        guard let answer = callObject("satellite_passes", ["norad": norad]) else { return }
        let passes = answer["passes"] as? [[String: Any]] ?? []
        sheet = .passes(name: answer["name"] as? String ?? "", passes: passes.map {
            Pass(rise: Date(timeIntervalSince1970: $0["rise"] as? Double ?? 0),
                 set: Date(timeIntervalSince1970: $0["set"] as? Double ?? 0),
                 peakDegrees: Int(($0["peak_deg"] as? Double ?? 0).rounded()),
                 visible: $0["visible"] as? Bool ?? false)
        })
        detent = .medium
    }

    // MARK: Catalogue, Wayback, globe options, measuring

    func refreshCatalogue() {
        catalogue = callArray("catalogue").map {
            CatalogueEntry(id: $0["id"] as? String ?? "", name: $0["name"] as? String ?? "",
                           group: $0["group"] as? String ?? "", help: $0["help"] as? String ?? "",
                           on: $0["on"] as? Bool ?? false)
        }
    }

    func setExtra(_ id: String, _ on: Bool) {
        call("set_extra", ["id": id, "on": on])
        var kept = Set(UserDefaults.standard.stringArray(forKey: "extras") ?? [])
        if on { kept.insert(id) } else { kept.remove(id) }
        UserDefaults.standard.set(Array(kept), forKey: "extras")
        refreshCatalogue()
        layers = callObject("layers") ?? layers
        keepLiveMoving()
        wake?()
    }

    func refreshWayback() {
        let answer = callObject("wayback") ?? [:]
        waybackDates = answer["dates"] as? [String] ?? []
        waybackIndex = answer["index"] as? Int ?? 0
    }

    /// Wayback's list loads after its basemap is chosen: looks for it for a while.
    func awaitWayback() async {
        for _ in 0..<20 {
            refreshWayback()
            if waybackDates.count > 1 { return }
            try? await Task.sleep(for: .seconds(1))
        }
    }

    func setWayback(_ index: Int) {
        call("set_wayback", ["index": index])
        UserDefaults.standard.set(index, forKey: "wayback")
        waybackIndex = index
        wake?()
    }

    func refreshGlobeOptions() {
        globeOptions = callObject("globe_options") ?? [:]
        terrainSources = callArray("terrain_sources").map {
            TerrainSource(id: $0["code"] as? String ?? "", name: $0["name"] as? String ?? "",
                          on: $0["on"] as? Bool ?? false)
        }
    }

    func setGlobeOption(_ key: String, _ value: Any) {
        if let answer = call("set_globe_options", [key: value]) {
            UserDefaults.standard.set(answer, forKey: "globe")
        }
        refreshGlobeOptions()
        wake?()
    }

    func setTerrain(_ code: String, _ on: Bool) {
        call("set_terrain", ["code": code, "on": on])
        refreshGlobeOptions()
        wake?()
    }

    func setKey(_ id: String, _ key: String) {
        call("set_key", ["id": id, "key": key.trimmingCharacters(in: .whitespaces)])
        refreshCatalogue()
    }

    func startMeasure() {
        measuring = true
        showMeasure(callObject("measure"))
    }

    func measureCall(_ name: String, _ args: [String: Any] = [:]) {
        showMeasure(callObject(name, args))
        refreshMarkers()
    }

    func endMeasure() {
        measuring = false
        sight = false
        call("sight", ["on": false])
        call("measure_clear")
        refreshMarkers()
        sheet = nil
    }

    private func showMeasure(_ state: [String: Any]?) {
        guard let state else { return }
        let km = (state["km"] as? NSNumber)?.doubleValue ?? 0
        var parts = [km < 1 ? "\(Int((km * 1000).rounded())) m" : String(format: "%.2f km", km)]
        if let area = (state["area_km2"] as? NSNumber)?.doubleValue {
            parts.append(area < 1 ? "\(Int((area * 1e6).rounded())) m²" : String(format: "%.2f km²", area))
        }
        measureText = (state["points"] as? Int ?? 0) == 0
            ? NSLocalizedString("measure_help", comment: "")
            : parts.joined(separator: " · ")
        measureClosed = state["closed"] as? Bool ?? false
        measurePoints = state["points"] as? Int ?? 0
        if let profile = state["profile"] as? [String: Any], let heights = profile["h"] as? [Any] {
            profileHeights = heights.map { ($0 as? NSNumber)?.doubleValue }
            if let low = (profile["lowest_m"] as? NSNumber)?.intValue,
               let high = (profile["highest_m"] as? NSNumber)?.intValue,
               let up = (profile["ascent_m"] as? NSNumber)?.intValue,
               let down = (profile["descent_m"] as? NSNumber)?.intValue {
                profileText = String(format: NSLocalizedString("profile_summary", comment: ""), low, high, up, down)
            } else {
                profileText = ""
            }
            // Heights still loading: look again in a moment.
            if profileHeights.contains(where: { $0 == nil }) {
                DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in
                    guard let self, self.measuring, case .measure = self.sheet else { return }
                    self.showMeasure(self.callObject("measure"))
                }
            }
        } else {
            profileHeights = []
            profileText = ""
        }
        sheet = .measure
        detent = .height(80)
    }

    @Published var measureClosed = false
    @Published var measurePoints = 0
    /// The ruler's heights (nil until loaded) and their summary.
    @Published var profileHeights: [Double?] = []
    @Published var profileText = ""
    /// Line of sight along the ruler's first line.
    @Published var sight = false

    func setSight(_ on: Bool) {
        sight = on
        call("sight", ["on": on])
        refreshMarkers()
    }

    // MARK: Airport boards

    func askBoard(_ code: String) {
        if callObject("airport_board", ["code": code])?["ok"] as? Bool == true {
            sheet = .board(code: code, flights: nil, error: nil)
            detent = .medium
        }
    }

    private func showBoard(_ board: [String: Any]) {
        let code = board["code"] as? String ?? ""
        let flights = (board["flights"] as? [[String: Any]] ?? []).map { flight in
            let height = (flight["alt_ft"] as? NSNumber).map { "\($0.intValue) ft" }
                ?? NSLocalizedString("on_ground", comment: "")
            let km = (flight["km"] as? NSNumber)?.doubleValue ?? 0
            return BoardFlight(id: flight["hex"] as? String ?? UUID().uuidString,
                               line: "\(flight["callsign"] as? String ?? "") · \(flight["other"] as? String ?? "") · \(km) km · \(height)",
                               arriving: flight["arriving"] as? Bool ?? false)
        }
        sheet = .board(code: code, flights: flights, error: board["error"] as? String)
        detent = .medium
    }

    // MARK: Viewshed

    @Published var viewshedText = ""

    func viewshed(from place: PickedPlace) {
        call("viewshed", ["lat": place.lat, "lon": place.lon])
        wake?()
        sheet = .viewshed
        detent = .height(80)
        pollViewshed()
    }

    private func pollViewshed() {
        guard case .viewshed = sheet else { return }
        if let share = (callObject("viewshed_state")?["seen_share"] as? NSNumber)?.doubleValue {
            viewshedText = String(format: NSLocalizedString("viewshed_seen", comment: ""), Int((share * 100).rounded()))
        } else {
            viewshedText = NSLocalizedString("viewshed_working", comment: "")
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in self?.pollViewshed() }
        }
    }

    func clearViewshed() {
        call("clear_viewshed")
        wake?()
        sheet = nil
    }

    // MARK: My places

    @Published var myPlaces: [SearchResult] = []

    func refreshMyPlaces() {
        myPlaces = callArray("my_places").map {
            SearchResult(name: $0["name"] as? String ?? "", lat: $0["lat"] as? Double ?? 0,
                         lon: $0["lon"] as? Double ?? 0, alt: 3)
        }
    }

    func savePlace(name: String, lat: Double, lon: Double) {
        call("save_place", ["name": name, "lat": lat, "lon": lon])
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        refreshMyPlaces()
        refreshMarkers()
        sheet = .myPlaces
        detent = .medium
    }

    func removePlaces(at offsets: IndexSet) {
        // From the last, so the indexes stay right.
        for index in offsets.sorted(by: >) {
            call("remove_place", ["index": index])
        }
        refreshMyPlaces()
        refreshMarkers()
    }

    func zoomIn(on place: PickedPlace) {
        let alt = (callObject("camera")?["alt"] as? Double ?? 1000) / 4
        call("fly_to", ["lat": place.lat, "lon": place.lon, "alt": alt])
        wake?()
    }

    func openKML(at url: URL) {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let ext = url.pathExtension.lowercased() == "kmz" ? "kmz" : "kml"
        let target = FileManager.default.temporaryDirectory.appendingPathComponent("opened.\(ext)")
        do {
            try? FileManager.default.removeItem(at: target)
            try FileManager.default.copyItem(at: url, to: target)
            call("open_kml", ["path": target.path])
            wake?()
        } catch {
            toast = String(format: NSLocalizedString("kml_failed", comment: ""), error.localizedDescription)
        }
    }

    func open(url: URL) {
        if url.scheme == "globecraft" {
            call("open_link", ["text": url.absoluteString])
            wake?()
        } else if url.isFileURL {
            openKML(at: url)
        }
    }

    // MARK: Layers

    func refreshLayers() {
        layers = callObject("layers") ?? [:]
        basemaps = callArray("basemaps").map {
            Basemap(code: $0["code"] as? String ?? "", name: $0["name"] as? String ?? "")
        }
    }

    func setLayer(_ key: String, _ value: Any) {
        if let answer = call("set_layers", [key: value]) {
            UserDefaults.standard.set(answer, forKey: "layers")
            layers = callObject("layers") ?? layers
        }
        keepLiveMoving()
        wake?()
    }

    func layer(_ key: String) -> Bool {
        layers[key] as? Bool ?? false
    }

    func askPasses() {
        call("station_passes")
        sheet = .passesLoading
        detent = .height(80)
        wake?()
    }

    func downloadArea() {
        if (callObject("download_region")?["tiles"] as? Int ?? 0) == 0 {
            toast = NSLocalizedString("offline_none", comment: "")
        }
        wake?()
    }

    // MARK: Location, compass and motion

    func locate() {
        switch locations.authorizationStatus {
        case .notDetermined:
            locateWhenFound = true
            locations.requestWhenInUseAuthorization()
            return
        case .denied, .restricted:
            toast = NSLocalizedString("location_denied", comment: "")
            return
        default:
            break
        }
        locations.startUpdatingLocation()
        if located && !compassFollow {
            // Second tap: the map turns with the phone.
            compassFollow = true
            followTilt = callObject("camera")?["tilt"] as? Double ?? 0
            locations.startUpdatingHeading()
            UINotificationFeedbackGenerator().notificationOccurred(.success)
            toast = NSLocalizedString("compass_follow_on", comment: "")
            return
        }
        if callObject("locate")?["ok"] as? Bool == true {
            located = true
        } else {
            locateWhenFound = true
            toast = NSLocalizedString("location_waiting", comment: "")
        }
        wake?()
    }

    func northUp() {
        if compassFollow {
            compassFollow = false
            locations.stopUpdatingHeading()
            toast = NSLocalizedString("compass_follow_off", comment: "")
        }
        call("north_up")
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        wake?()
    }

    /// A finger on the globe takes over from the compass.
    func globeMoved() {
        if compassFollow {
            compassFollow = false
            locations.stopUpdatingHeading()
        }
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        let status = manager.authorizationStatus
        if locateWhenFound, status == .authorizedWhenInUse || status == .authorizedAlways {
            manager.startUpdatingLocation()
        }
    }

    func locationManager(_ manager: CLLocationManager, didUpdateLocations updates: [CLLocation]) {
        guard let location = updates.last else { return }
        call("set_location", ["lat": location.coordinate.latitude, "lon": location.coordinate.longitude,
                              "accuracy": location.horizontalAccuracy])
        if locateWhenFound {
            locateWhenFound = false
            located = callObject("locate")?["ok"] as? Bool == true
        }
        refreshMarkers()
        wake?()
    }

    func locationManager(_ manager: CLLocationManager, didUpdateHeading newHeading: CLHeading) {
        guard compassFollow, !lookAround else { return }
        let degrees = newHeading.trueHeading >= 0 ? newHeading.trueHeading : newHeading.magneticHeading
        call("look", ["heading": degrees, "pitch": followTilt])
        refreshCamera()
        wake?()
    }

    /// Look-around: the view looks out of the back of the device, its compass heading
    /// and how far it is raised from lying flat (0) to upright (90).
    private var lookFrom: Double?
    private var lookBase: Double = 0
    private var lookTurn: Double = 0
    private var lookPitch: Double = 0
    private var lookRoll: Double = 0

    private func startMotion() {
        lookFrom = nil
        lookTurn = 0
        guard motion.isDeviceMotionAvailable else {
            lookAround = false
            return
        }
        motion.deviceMotionUpdateInterval = 1.0 / 60
        motion.startDeviceMotionUpdates(using: .xMagneticNorthZVertical, to: .main) { [weak self] data, _ in
            guard let self, let m = data?.attitude.rotationMatrix else { return }
            // The back of the device (−z) in the north-west-up frame: x north, y west.
            let pitch = acos(max(-1, min(1, m.m33))) * 180 / .pi
            let heading: Double
            if pitch > 45 {
                heading = atan2(m.m32, -m.m31) * 180 / .pi
            } else {
                // Lying flat the back points down: take the device's top instead.
                heading = atan2(-m.m22, m.m21) * 180 / .pi
            }
            // Sideways tilt, right side down positive: about the screen's normal held
            // upright, about its up axis held flat.
            let roll = (pitch > 45 ? atan2(-m.m13, m.m23) : atan2(-m.m13, m.m33)) * 180 / .pi
            // Relative to where look-around started: turning the device turns the view
            // a little more than the turn, and tilting it sideways turns it too; smoothed.
            if self.lookFrom == nil {
                self.lookFrom = heading
                self.lookBase = (self.callObject("camera")?["heading"] as? NSNumber)?.doubleValue ?? 0
                self.lookPitch = pitch
                self.lookRoll = roll
            }
            self.lookPitch += (pitch - self.lookPitch) * 0.25
            self.lookRoll += (max(-90, min(90, roll)) - self.lookRoll) * 0.25
            var turned = heading - (self.lookFrom ?? heading)
            if turned > 180 { turned -= 360 }
            if turned < -180 { turned += 360 }
            self.lookTurn += (turned - self.lookTurn) * 0.3
            let view = self.lookBase + self.lookTurn * 1.3 + self.lookRoll * 1.5
            let wrapped = (view.truncatingRemainder(dividingBy: 360) + 360).truncatingRemainder(dividingBy: 360)
            self.call("look", ["heading": wrapped, "pitch": self.lookPitch])
            self.refreshCamera()
            self.wake?()
        }
    }

    private func stopMotion() {
        motion.stopDeviceMotionUpdates()
    }

    // MARK: Sharing

    func shareText() -> String {
        call("share_text") ?? ""
    }

    func pictureURL() -> URL? {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("GlobeCraft.png")
        guard callObject("save_frame", ["path": url.path])?["ok"] as? Bool == true else { return nil }
        return url
    }

    func logText() -> String {
        call("log") ?? "No run log yet."
    }

    /// The app went to the background: decoded tiles go (the disk keeps them).
    func background() {
        playing = false
        liveTimer?.invalidate()
        liveTimer = nil
        windTimer?.invalidate()
        windTimer = nil
        call("trim_memory")
        locations.stopUpdatingLocation()
        locations.stopUpdatingHeading()
        stopMotion()
    }

    func foreground() {
        keepLiveMoving()
        if located { locations.startUpdatingLocation() }
        if compassFollow { locations.startUpdatingHeading() }
        if lookAround { startMotion() }
        wake?()
    }
}
