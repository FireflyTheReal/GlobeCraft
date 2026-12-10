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
    /// A plane's heading on screen, degrees clockwise from up, and its kind.
    let angle: Double
    let planeKind: String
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
}

/// What the bottom sheet shows.
enum SheetContent: Identifiable {
    case searching
    case results(query: String, results: [SearchResult], error: String?)
    case layers
    case place(PickedPlace)
    case passesLoading
    case passes(name: String, passes: [Pass])
    case places([SearchResult])
    case plane(PlaneInfo)
    case myPlaces
    case settings

    var id: String {
        switch self {
        case .searching: return "searching"
        case .results: return "results"
        case .layers: return "layers"
        case .place: return "place"
        case .passesLoading, .passes: return "passes"
        case .places: return "places"
        case .plane: return "plane"
        case .myPlaces: return "my_places"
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

    func refreshMarkers() {
        markers = callArray("markers").map {
            Marker(x: cg($0["x"]), y: cg($0["y"]),
                   kind: $0["k"] as? String ?? "", text: $0["t"] as? String ?? "",
                   radius: cg($0["r"]), angle: ($0["a"] as? NSNumber)?.doubleValue ?? 0,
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
                                   elevation: place["elevation_m"] as? Double))
        detent = .height(80)
    }

    /// A tap on a plane, the station or a place shows what it is.
    func tapMarker(x: CGFloat, y: CGFloat) {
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
            sheet = .plane(PlaneInfo(title: title, lines: [first.joined(separator: " · "), second.joined(separator: " · ")].filter { !$0.isEmpty }))
            detent = .height(80)
        case "station":
            askPasses()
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

    func keepLiveMoving() {
        liveTimer?.invalidate()
        liveTimer = nil
        let planes = layer("aircraft")
        // The clouds too: a cloud map that arrived is drawn on the next look.
        guard planes || layer("station") || layer("clouds") || layer("radar") else { return }
        liveTimer = Timer.scheduledTimer(withTimeInterval: planes ? 1 : 3, repeats: true) { [weak self] _ in
            self?.refreshMarkers()
            self?.wake?()
        }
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
    private func startMotion() {
        guard motion.isDeviceMotionAvailable else {
            lookAround = false
            return
        }
        motion.deviceMotionUpdateInterval = 1.0 / 30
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
            self.call("look", ["heading": (heading + 360).truncatingRemainder(dividingBy: 360), "pitch": pitch])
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
