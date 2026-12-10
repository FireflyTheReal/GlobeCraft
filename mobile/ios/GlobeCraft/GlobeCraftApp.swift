import SwiftUI
import UniformTypeIdentifiers

@main
struct GlobeCraftApp: App {
    var body: some Scene {
        WindowGroup {
            ContentView()
        }
    }
}

/// The screen (mobile plan, Phase 2): the globe full screen with its borders, names and
/// markers; the search field on top; Layers, compass and My Location buttons; a slim
/// timeline for the sun; and a sheet at three heights for results, layers, a place,
/// the space station's passes, opened places and settings.
struct ContentView: View {
    @StateObject private var model = GlobeModel()
    @State private var query = ""
    @State private var importing = false
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        ZStack {
            if let globe = model.globe {
                GlobeRepresentable(globe: globe, model: model)
                    .ignoresSafeArea()
                OverlayCanvas(model: model)
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
                controls
            } else {
                Text("start_failed")
                    .foregroundStyle(.white)
            }
        }
        .background(.black)
        .sheet(item: $model.sheet, onDismiss: {
            model.call("clear_pin")
            // Closing the sheet ends measuring too.
            if model.measuring {
                model.measuring = false
                model.call("measure_clear")
            }
            model.refreshMarkers()
        }) { content in
            SheetView(model: model, content: content, importing: $importing)
                .presentationDetents([.height(80), .medium, .large], selection: $model.detent)
                .presentationBackgroundInteraction(.enabled(upThrough: .medium))
                .presentationBackground(.regularMaterial)
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: kmlTypes) { result in
            if case .success(let url) = result { model.openKML(at: url) }
        }
        .onOpenURL { model.open(url: $0) }
        .onChange(of: scenePhase) { _, phase in
            if phase == .background { model.background() }
            if phase == .active { model.foreground() }
        }
        .overlay(alignment: .top) {
            if let toast = model.toast {
                Text(toast)
                    .font(.callout)
                    .padding(.horizontal, 14).padding(.vertical, 8)
                    .background(.regularMaterial, in: Capsule())
                    .padding(.top, 70)
                    .task(id: toast) {
                        try? await Task.sleep(for: .seconds(2.5))
                        if !Task.isCancelled { model.toast = nil }
                    }
            }
        }
    }

    private var kmlTypes: [UTType] {
        [UTType(filenameExtension: "kml"), UTType(filenameExtension: "kmz")].compactMap { $0 }
    }

    private var controls: some View {
        VStack(spacing: 12) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField("search_hint", text: $query)
                    .submitLabel(.search)
                    .autocorrectionDisabled()
                    .onSubmit { model.search(query) }
                Button {
                    model.sheet = .settings
                    model.detent = .medium
                } label: {
                    Image(systemName: "slider.horizontal.3")
                }
                .accessibilityLabel(Text("settings"))
            }
            .padding(.horizontal, 16)
            .frame(height: 52)
            .background(.regularMaterial, in: Capsule())
            if model.showStats {
                Text(model.stats)
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.white)
                    .padding(6)
                    .background(.black.opacity(0.55), in: RoundedRectangle(cornerRadius: 6))
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            Spacer()
            HStack(alignment: .bottom) {
                Spacer()
                VStack(spacing: 12) {
                    roundButton("square.3.layers.3d", "layers") {
                        model.refreshLayers()
                        model.sheet = .layers
                        model.detent = .medium
                    }
                    roundButton("location.north.line.fill", "compass") { model.northUp() }
                        .rotationEffect(.degrees(-model.heading))
                        .opacity(model.tilted || abs(model.heading.remainder(dividingBy: 360)) > 1 || model.compassFollow ? 1 : 0.6)
                    roundButton(model.compassFollow ? "location.north.circle.fill" : "location.fill", "locate") {
                        model.locate()
                    }
                }
            }
            if let text = model.downloadText {
                Text(text)
                    .font(.footnote)
                    .padding(8)
                    .background(.regularMaterial, in: Capsule())
            }
            HStack(spacing: 10) {
                Button {
                    model.timeOffsetHours = 0
                } label: {
                    Text(timeLabel).font(.footnote.monospacedDigit()).frame(minWidth: 64)
                }
                Slider(value: $model.timeOffsetHours, in: -24...24, step: 0.25)
                    .accessibilityLabel(Text("timeline_description"))
                Button {
                    model.playing.toggle()
                } label: {
                    Image(systemName: model.playing ? "pause.fill" : "play.fill")
                        .frame(width: 32, height: 32)
                }
                .accessibilityLabel(Text(LocalizedStringKey(model.playing ? "timeline_pause" : "timeline_play")))
            }
            .padding(.horizontal, 14)
            .frame(height: 44)
            .background(.regularMaterial, in: Capsule())
            .padding(.trailing, 64)
        }
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
    }

    private var timeLabel: String {
        if model.timeOffsetHours == 0 { return String(localized: "timeline_now") }
        let date = Date().addingTimeInterval(model.timeOffsetHours * 3600)
        return date.formatted(date: .omitted, time: .shortened)
    }

    private func roundButton(_ symbol: String, _ label: LocalizedStringKey, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 20, weight: .semibold))
                .frame(width: 52, height: 52)
                .background(.regularMaterial, in: Circle())
        }
        .accessibilityLabel(Text(label))
    }
}

/// Borders, names and markers over the globe, in points. Names come in priority order;
/// one that would overlap a name already placed is left out. Text follows Dynamic Type.
/// The ruler's height profile as a filled outline (heights not loaded are left out).
struct ProfileShape: Shape {
    let heights: [Double?]

    func path(in rect: CGRect) -> Path {
        let known = heights.enumerated().compactMap { index, h in h.map { (index, $0) } }
        guard known.count >= 2, let low = known.map(\.1).min(), let top = known.map(\.1).max() else { return Path() }
        let high = max(top, low + 1)
        let step = rect.width / CGFloat(max(heights.count - 1, 1))
        var path = Path()
        path.move(to: CGPoint(x: CGFloat(known[0].0) * step, y: rect.maxY))
        for (index, h) in known {
            path.addLine(to: CGPoint(x: CGFloat(index) * step,
                                     y: rect.maxY - 4 - CGFloat((h - low) / (high - low)) * (rect.height - 8)))
        }
        path.addLine(to: CGPoint(x: CGFloat(known[known.count - 1].0) * step, y: rect.maxY))
        path.closeSubpath()
        return path
    }
}

struct OverlayCanvas: View {
    @ObservedObject var model: GlobeModel

    /// The wind's strokes: from, to, then red, green, blue, alpha (0–255).
    private func drawWind(_ context: GraphicsContext) {
        let w = model.wind
        var i = 0
        while i + 7 < w.count {
            var line = Path()
            line.move(to: CGPoint(x: CGFloat(w[i]), y: CGFloat(w[i + 1])))
            line.addLine(to: CGPoint(x: CGFloat(w[i + 2]), y: CGFloat(w[i + 3])))
            let colour = Color(red: Double(w[i + 4]) / 255, green: Double(w[i + 5]) / 255,
                               blue: Double(w[i + 6]) / 255, opacity: Double(w[i + 7]) / 255)
            context.stroke(line, with: .color(colour), style: StrokeStyle(lineWidth: 2, lineCap: .round))
            i += 8
        }
    }
    @ScaledMetric private var countrySize: CGFloat = 14
    @ScaledMetric private var nameSize: CGFloat = 12

    var body: some View {
        Canvas { context, _ in
            drawWind(context)
            drawLines(context)
            for path in model.paths where path.points.count > 1 {
                var line = Path()
                line.addLines(path.points)
                context.stroke(line, with: .color(Color(hex: path.colour)),
                               style: StrokeStyle(lineWidth: path.width, lineCap: .round, lineJoin: .round,
                                                  dash: path.dashed ? [8, 6] : []))
            }
            var placed: [CGRect] = []
            drawMarkers(context, &placed)
            for label in model.labels.prefix(500) where !label.text.isEmpty {
                let font: Font = label.kind == 0
                    ? .system(size: countrySize, weight: .bold)
                    : (label.kind == 1 ? .system(size: nameSize).italic() : .system(size: nameSize))
                let text = Text(label.text).font(font).foregroundColor(.white)
                let resolved = context.resolve(text)
                let size = resolved.measure(in: CGSize(width: 400, height: 100))
                let origin = label.kind == 2
                    ? CGPoint(x: label.x + 5, y: label.y - size.height / 2)
                    : CGPoint(x: label.x - size.width / 2, y: label.y - size.height / 2)
                let box = CGRect(origin: origin, size: size).insetBy(dx: -3, dy: -3)
                if placed.contains(where: { $0.intersects(box) }) { continue }
                placed.append(box)
                if label.kind == 2 {
                    context.fill(Path(ellipseIn: CGRect(x: label.x - 3, y: label.y - 3, width: 6, height: 6)), with: .color(.white))
                }
                // A soft dark halo keeps names readable on bright ground.
                var shadowed = context
                shadowed.addFilter(.shadow(color: .black.opacity(0.9), radius: 1.5))
                shadowed.draw(resolved, at: origin, anchor: .topLeading)
            }
        }
    }

    private func drawLines(_ context: GraphicsContext) {
        let lines = model.lines
        guard lines.count >= 5 else { return }
        var paths = [Path(), Path(), Path(), Path()]
        var i = 0
        while i + 4 < lines.count {
            let kind = min(3, max(0, Int(lines[i + 4])))
            paths[kind].move(to: CGPoint(x: CGFloat(lines[i]), y: CGFloat(lines[i + 1])))
            paths[kind].addLine(to: CGPoint(x: CGFloat(lines[i + 2]), y: CGFloat(lines[i + 3])))
            i += 5
        }
        context.stroke(paths[0], with: .color(.white.opacity(0.86)), lineWidth: 1.4)
        context.stroke(paths[1], with: .color(Color(red: 1, green: 0.93, blue: 0.7).opacity(0.6)), lineWidth: 1)
        context.stroke(paths[2], with: .color(.white.opacity(0.43)), lineWidth: 0.8)
        context.stroke(paths[3], with: .color(Color(red: 1, green: 0.67, blue: 0.47).opacity(0.8)), lineWidth: 1.2)
    }

    private func drawMarkers(_ context: GraphicsContext, _ placed: inout [CGRect]) {
        for marker in model.markers {
            let p = CGPoint(x: marker.x, y: marker.y)
            switch marker.kind {
            case "me":
                if marker.radius > 8 {
                    context.fill(circle(p, marker.radius), with: .color(.blue.opacity(0.2)))
                }
                context.fill(circle(p, 9), with: .color(.white))
                context.fill(circle(p, 6.5), with: .color(.blue))
            case "pin":
                let head = CGPoint(x: p.x, y: p.y - 14)
                context.fill(Path(CGRect(x: p.x - 1.2, y: head.y, width: 2.4, height: 14)), with: .color(.red))
                context.fill(circle(head, 8), with: .color(.red))
                context.fill(circle(head, 3), with: .color(.white))
            case "plane":
                drawPlane(context, at: p, angle: marker.angle, kind: marker.planeKind)
            case "dot":
                let r = max(marker.radius, 1)
                context.fill(circle(p, r + 1), with: .color(.black.opacity(0.6)))
                context.fill(circle(p, r), with: .color(Color(hex: marker.colour)))
                if !marker.text.isEmpty {
                    let resolved = context.resolve(Text(marker.text).font(.system(size: nameSize - 1, weight: .bold)).foregroundColor(.white))
                    var shadowed = context
                    shadowed.addFilter(.shadow(color: .black.opacity(0.9), radius: 1.5))
                    shadowed.draw(resolved, at: CGPoint(x: p.x + r + 3, y: p.y), anchor: .leading)
                }
            case "place", "station":
                context.fill(circle(p, 6), with: .color(.black))
                context.fill(circle(p, 4.5), with: .color(marker.kind == "place" ? .yellow : .cyan))
                if !marker.text.isEmpty {
                    let resolved = context.resolve(Text(marker.text).font(.system(size: nameSize, weight: .bold)).foregroundColor(.white))
                    let size = resolved.measure(in: CGSize(width: 400, height: 100))
                    let origin = CGPoint(x: p.x + 8, y: p.y - size.height / 2)
                    placed.append(CGRect(origin: origin, size: size))
                    var shadowed = context
                    shadowed.addFilter(.shadow(color: .black.opacity(0.9), radius: 1.5))
                    shadowed.draw(resolved, at: origin, anchor: .topLeading)
                }
            default:
                break
            }
        }
    }

    /// A plane's outline, nose up, 2 units across, turned to its heading on screen.
    private func drawPlane(_ context: GraphicsContext, at p: CGPoint, angle: Double, kind: String) {
        let points: [(CGFloat, CGFloat)] = [
            (0, -1), (0.12, -0.6), (0.12, -0.2), (0.95, 0.25), (0.95, 0.4), (0.12, 0.15), (0.1, 0.65),
            (0.35, 0.85), (0.35, 0.97), (0, 0.88), (-0.35, 0.97), (-0.35, 0.85), (-0.1, 0.65),
            (-0.12, 0.15), (-0.95, 0.4), (-0.95, 0.25), (-0.12, -0.2), (-0.12, -0.6),
        ]
        let size: CGFloat
        switch kind {
        case "heavy": size = 11
        case "light", "helicopter", "drone", "balloon": size = 7
        default: size = 9
        }
        let colour: Color
        switch kind {
        case "helicopter": colour = Color(red: 0.47, green: 0.86, blue: 0.47)
        case "fast": colour = Color(red: 1, green: 0.47, blue: 0.47)
        case "light": colour = Color(red: 0.78, green: 0.9, blue: 1)
        default: colour = Color(red: 1, green: 0.84, blue: 0.04)
        }
        var shape = Path()
        shape.addLines(points.map { CGPoint(x: $0.0 * size, y: $0.1 * size) })
        shape.closeSubpath()
        let placed = shape
            .applying(CGAffineTransform(rotationAngle: angle * .pi / 180))
            .applying(CGAffineTransform(translationX: p.x, y: p.y))
        context.stroke(placed, with: .color(.black.opacity(0.8)), lineWidth: 1.6)
        context.fill(placed, with: .color(colour))
    }

    private func circle(_ p: CGPoint, _ r: CGFloat) -> Path {
        Path(ellipseIn: CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2))
    }
}

/// A layer's switch in the Layers sheet: its key in `set_layers` and its label.
struct LayerSwitch: Identifiable {
    let id: String
    let label: String

    static let all = [
        LayerSwitch(id: "relief", label: "relief"),
        LayerSwitch(id: "borders", label: "borders"),
        LayerSwitch(id: "labels", label: "names"),
        LayerSwitch(id: "sunlight", label: "sunlight"),
        LayerSwitch(id: "night_lights", label: "night_lights"),
        LayerSwitch(id: "station", label: "station"),
        LayerSwitch(id: "aircraft", label: "aircraft"),
        LayerSwitch(id: "clouds", label: "clouds"),
        LayerSwitch(id: "radar", label: "radar"),
        LayerSwitch(id: "stars", label: "stars"),
    ]
}

/// The sheet's contents for each thing it shows.
struct SheetView: View {
    @ObservedObject var model: GlobeModel
    let content: SheetContent
    @Binding var importing: Bool

    var body: some View {
        NavigationStack {
            List {
                switch content {
                case .searching:
                    Text("searching")
                case .results(let query, let results, let error):
                    if let error {
                        Text(String(format: NSLocalizedString("search_failed", comment: ""), error))
                    } else if results.isEmpty {
                        Text(String(format: NSLocalizedString("search_none", comment: ""), query))
                    }
                    ForEach(results) { result in
                        Button(result.name) { model.fly(to: result) }
                    }
                case .layers:
                    layers
                case .place(let place):
                    Text(String(format: "%.5f, %.5f", place.lat, place.lon)).textSelection(.enabled)
                    if let elevation = place.elevation {
                        Text(String(format: NSLocalizedString("elevation", comment: ""), "\(Int(elevation.rounded()))"))
                    }
                    if let localTime = place.localTime { Text(localTime) }
                    Button("zoom_here") { model.zoomIn(on: place) }
                    Button("viewshed") { model.viewshed(from: place) }
                    Button("save_place") {
                        placeName = place.country ?? ""
                        placeToSave = place
                    }
                    ShareLink(item: String(format: "%.5f, %.5f\nhttps://www.openstreetmap.org/?mlat=%.5f&mlon=%.5f",
                                           place.lat, place.lon, place.lat, place.lon)) {
                        Label("share_place", systemImage: "square.and.arrow.up")
                    }
                case .board(_, let flights, let error):
                    if let error { Text(error) }
                    if let flights {
                        if flights.isEmpty && error == nil { Text("board_none") }
                        ForEach([true, false], id: \.self) { arriving in
                            let these = flights.filter { $0.arriving == arriving }
                            if !these.isEmpty {
                                Section(LocalizedStringKey(arriving ? "arrivals" : "departures")) {
                                    ForEach(these) { flight in
                                        Button(flight.line) { model.follow("plane:" + flight.id) }
                                    }
                                }
                            }
                        }
                    } else if error == nil {
                        Text("board_loading")
                    }
                case .passesLoading:
                    Text("passes_loading")
                case .passes(_, let passes):
                    if passes.isEmpty { Text("passes_none") }
                    ForEach(passes) { pass in
                        VStack(alignment: .leading) {
                            Text("\(pass.rise.formatted(date: .abbreviated, time: .shortened)) – \(pass.set.formatted(date: .omitted, time: .shortened)) · \(pass.peakDegrees)°")
                            if pass.visible {
                                Label("pass_visible", systemImage: "star.fill").font(.footnote)
                            }
                        }
                    }
                case .places(let places):
                    if !model.tours.isEmpty {
                        Section("tours") {
                            ForEach(Array(model.tours.enumerated()), id: \.offset) { index, name in
                                Button("▶ \(name)") { model.playTour(index) }
                            }
                        }
                    }
                    ForEach(places) { place in
                        Button(place.name) { model.fly(to: place) }
                    }
                case .info(let card):
                    ForEach(card.lines, id: \.self) { Text($0) }
                    if let id = card.follow {
                        Button("follow") { model.follow(id) }
                    }
                    if let code = card.board {
                        Button("flights") { model.askBoard(code) }
                    }
                    if let norad = card.norad {
                        Button("passes") { model.satellitePasses(norad) }
                    }
                    if let url = card.url {
                        Link(destination: url) { Label("open_link", systemImage: "safari") }
                    }
                case .catalogue:
                    catalogue
                case .terrain:
                    ForEach(model.terrainSources) { source in
                        Toggle(source.name, isOn: Binding(
                            get: { source.on },
                            set: { model.setTerrain(source.id, $0) }
                        ))
                    }
                case .measure:
                    Text(model.measureText)
                    HStack {
                        Button("undo") { model.measureCall("measure_undo") }
                        Spacer()
                        Button("clear") { model.measureCall("measure_clear") }
                        Spacer()
                        Button(model.measureClosed ? "measure_open" : "measure_area") {
                            model.measureCall("measure_close", ["closed": !model.measureClosed])
                        }
                    }
                    .buttonStyle(.borderless)
                    if model.profileHeights.compactMap({ $0 }).count >= 2 {
                        ProfileShape(heights: model.profileHeights)
                            .fill(Color(red: 0.59, green: 0.25, blue: 0.25, opacity: 0.6))
                            .frame(height: 96)
                        if !model.profileText.isEmpty { Text(model.profileText).font(.footnote) }
                    }
                    if model.measurePoints >= 2 {
                        Toggle("line_of_sight", isOn: Binding(get: { model.sight }, set: { model.setSight($0) }))
                    }
                    Button("done") { model.endMeasure() }
                case .viewshed:
                    Text(model.viewshedText)
                    Button("clear") { model.clearViewshed() }
                case .myPlaces:
                    if model.myPlaces.isEmpty { Text("my_places_none") }
                    ForEach(model.myPlaces) { place in
                        Button(place.name) { model.fly(to: place) }
                    }
                    .onDelete { model.removePlaces(at: $0) }
                case .plane(let plane):
                    ForEach(plane.lines, id: \.self) { Text($0) }
                case .settings:
                    settings
                }
            }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .alert("save_place", isPresented: Binding(
                get: { placeToSave != nil },
                set: { if !$0 { placeToSave = nil } }
            )) {
                TextField("save_place", text: $placeName)
                Button("save") {
                    if let place = placeToSave {
                        model.savePlace(name: placeName, lat: place.lat, lon: place.lon)
                    }
                    placeToSave = nil
                }
                Button("close", role: .cancel) { placeToSave = nil }
            }
        }
    }

    @State private var placeToSave: PickedPlace?
    @State private var placeName = ""

    private var title: LocalizedStringKey {
        switch content {
        case .searching: return "searching"
        case .results: return "results"
        case .layers: return "layers"
        case .place(let place): return LocalizedStringKey(place.country ?? NSLocalizedString("place", comment: ""))
        case .board(let code, _, _): return LocalizedStringKey(code)
        case .passesLoading, .passes: return "passes"
        case .places: return "places"
        case .plane(let plane): return LocalizedStringKey(plane.title)
        case .myPlaces: return "my_places"
        case .info(let card): return LocalizedStringKey(card.title)
        case .catalogue: return "more_layers"
        case .terrain: return "terrain_models"
        case .measure: return "measure"
        case .viewshed: return "viewshed"
        case .settings: return "settings"
        }
    }

    @ViewBuilder private var layers: some View {
        Section("basemap") {
            Picker("basemap", selection: Binding(
                get: { model.layers["basemap"] as? String ?? "satellite" },
                set: { model.setLayer("basemap", $0) }
            )) {
                ForEach(model.basemaps) { map in
                    Text(map.name).tag(map.code)
                }
            }
            .pickerStyle(.inline)
            .labelsHidden()
            if model.layers["basemap"] as? String == "wayback" {
                if model.waybackDates.count > 1 {
                    Text(model.waybackDates[min(model.waybackIndex, model.waybackDates.count - 1)])
                    // Newest first in the list: the slider runs old (left) to new (right).
                    Slider(value: Binding(
                        get: { Double(model.waybackDates.count - 1 - model.waybackIndex) },
                        set: { model.setWayback(model.waybackDates.count - 1 - Int($0.rounded())) }
                    ), in: 0...Double(model.waybackDates.count - 1), step: 1)
                } else {
                    Text("wayback_loading")
                        .task { await model.awaitWayback() }
                }
            }
        }
        Section("layers") {
            ForEach(LayerSwitch.all) { layer in
                Toggle(LocalizedStringKey(layer.label), isOn: Binding(
                    get: { model.layer(layer.id) },
                    set: { model.setLayer(layer.id, $0) }
                ))
            }
        }
        Section {
            Button("more_layers") {
                model.refreshCatalogue()
                model.sheet = .catalogue
                model.detent = .large
            }
            Button("measure") { model.startMeasure() }
            Button("my_places") {
                model.refreshMyPlaces()
                model.sheet = .myPlaces
            }
            Button("passes_button") { model.askPasses() }
            Button("open_kml") { importing = true }
            Button("offline_download") { model.downloadArea() }
            if model.downloadText != nil {
                Button("offline_cancel", role: .destructive) { model.call("cancel_download") }
            }
        } footer: {
            Text(model.layers["credits"] as? String ?? "")
        }
    }

    @State private var keyFor: KeyService?
    @State private var keyText = ""

    @ViewBuilder private var catalogue: some View {
        ForEach(groups, id: \.self) { group in
            Section(LocalizedStringKey("group_" + group)) {
                ForEach(model.catalogue.filter { $0.group == group }) { entry in
                    VStack(alignment: .leading) {
                        Toggle(entry.name, isOn: Binding(
                            get: { entry.on },
                            set: { model.setExtra(entry.id, $0) }
                        ))
                        if !entry.help.isEmpty {
                            Text(entry.help).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
            }
        }
        Section {
            ForEach(KeyService.all) { service in
                Button(service.name) {
                    keyText = ""
                    keyFor = service
                }
            }
        } header: {
            Text("keys")
        } footer: {
            Text("keys_help")
        }
        .alert("keys", isPresented: Binding(get: { keyFor != nil }, set: { if !$0 { keyFor = nil } })) {
            TextField(keyFor?.name ?? "", text: $keyText)
            Button("save") {
                if let key = keyFor { model.setKey(key.id, keyText) }
                keyFor = nil
            }
            Button("close", role: .cancel) { keyFor = nil }
        }
    }

    private var groups: [String] {
        var seen: [String] = []
        for entry in model.catalogue where !seen.contains(entry.group) {
            seen.append(entry.group)
        }
        return seen
    }

    @ViewBuilder private var settings: some View {
        Section("motion_quality") {
            Slider(value: $model.motionQuality, in: 0.25...1, step: 0.25)
        }
        Section("exaggeration") {
            Slider(value: Binding(
                get: { (model.globeOptions["exaggeration"] as? NSNumber)?.doubleValue ?? 1 },
                set: { model.setGlobeOption("exaggeration", $0) }
            ), in: 0.5...5, step: 0.5)
            Toggle("grid", isOn: Binding(
                get: { model.globeOptions["grid"] as? Bool ?? false },
                set: { model.setGlobeOption("grid", $0) }
            ))
            Toggle("atmosphere", isOn: Binding(
                get: { model.globeOptions["atmosphere"] as? Bool ?? true },
                set: { model.setGlobeOption("atmosphere", $0) }
            ))
            Toggle("municipal", isOn: Binding(
                get: { model.globeOptions["municipal"] as? Bool ?? false },
                set: { model.setGlobeOption("municipal", $0) }
            ))
            Toggle("coastlines", isOn: Binding(
                get: { model.globeOptions["coastlines"] as? Bool ?? false },
                set: { model.setGlobeOption("coastlines", $0) }
            ))
            Toggle("seafloor", isOn: Binding(
                get: { model.globeOptions["seafloor"] as? Bool ?? false },
                set: { model.setTerrain("seafloor", $0) }
            ))
            Toggle("surface_models", isOn: Binding(
                get: { model.globeOptions["surface"] as? Bool ?? false },
                set: { model.setTerrain("surface", $0) }
            ))
            Button("terrain_models") {
                model.refreshGlobeOptions()
                model.sheet = .terrain
            }
        }
        .onAppear { model.refreshGlobeOptions() }
        Section {
            Toggle("look_around", isOn: $model.lookAround)
            Toggle("statistics", isOn: $model.showStats)
        }
        Section {
            ShareLink(item: model.shareText()) { Label("share_view", systemImage: "link") }
            if let picture = model.pictureURL() {
                ShareLink(item: picture) { Label("share_picture", systemImage: "photo") }
            }
            ShareLink(item: model.logText()) { Label("share_log", systemImage: "doc.text") }
        }
    }
}

extension Color {
    /// A colour from `#rrggbb` (white when it is not one).
    init(hex: String) {
        let digits = hex.trimmingCharacters(in: CharacterSet(charactersIn: "#"))
        let value = UInt32(digits, radix: 16) ?? 0xFFFFFF
        self.init(red: Double((value >> 16) & 0xFF) / 255,
                  green: Double((value >> 8) & 0xFF) / 255,
                  blue: Double(value & 0xFF) / 255)
    }
}
