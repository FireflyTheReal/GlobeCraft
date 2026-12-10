import SwiftUI
import UIKit

struct GlobeRepresentable: UIViewRepresentable {
    let globe: OpaquePointer
    let model: GlobeModel

    func makeUIView(context: Context) -> GlobeUIView {
        let view = GlobeUIView(globe: globe)
        view.onStats = { [weak model] text in model?.stats = text }
        view.onFrame = { [weak model] in model?.frameShown() }
        view.onTick = { [weak model] time in model?.poll(at: time) }
        view.onLongPress = { [weak model] point in model?.pick(x: point.x, y: point.y) }
        view.onTap = { [weak model] point in model?.tapMarker(x: point.x, y: point.y) }
        view.onMoved = { [weak model] in model?.globeMoved() }
        model.wake = { [weak view] in view?.start() }
        return view
    }

    func updateUIView(_ view: GlobeUIView, context: Context) {
        // Settings change through the model; make sure a frame follows.
        view.start()
    }
}

/// The globe, drawn by Rust and shown as the layer's contents. One finger turns the
/// globe; two fingers pinch to zoom and twist to rotate, or drag up and down together
/// to tilt. Double-tap zooms in, a two-finger tap zooms out. Frames are asked for once
/// per display refresh, and only while the globe has work.
final class GlobeUIView: UIView, UIGestureRecognizerDelegate {
    let globe: OpaquePointer
    var onStats: ((String) -> Void)?
    /// A new frame is on screen: its borders, names and markers changed.
    var onFrame: (() -> Void)?
    /// Every display refresh while ticking, with its time.
    var onTick: ((CFTimeInterval) -> Void)?
    /// A single tap on the globe, in points (a marker under it opens).
    var onTap: ((CGPoint) -> Void)?
    /// A finger held still on the globe, in points.
    var onLongPress: ((CGPoint) -> Void)?
    /// A gesture moved the globe.
    var onMoved: (() -> Void)?

    private var link: CADisplayLink?
    private var lastStats: CFTimeInterval = 0
    private var statsBuffer = [CChar](repeating: 0, count: 256)

    private let onePan = UIPanGestureRecognizer()
    private let twoPan = UIPanGestureRecognizer()
    private let pinch = UIPinchGestureRecognizer()
    private let rotation = UIRotationGestureRecognizer()
    /// The two-finger gesture under way: undecided until it moves enough.
    private enum TwoFinger { case undecided, zoomRotate, tilt }
    private var twoFinger = TwoFinger.undecided
    private var pinchSinceStart: CGFloat = 1
    private var turnSinceStart: CGFloat = 0
    private var moveSinceStart = CGPoint.zero
    private var lastMove = CGPoint.zero
    /// Two fingers turn the map only once they twisted past `rotateStart` (radians).
    private var rotating = false
    private let rotateStart: CGFloat = 15 * .pi / 180
    /// Double-tap, hold and drag: down zooms in, up out (e times per 120 points).
    private let quickZoom = UILongPressGestureRecognizer()
    private var quickStart = CGPoint.zero
    private var quickLastY: CGFloat = 0
    private var quickRate: CGFloat = 0
    private var quickTime: CFTimeInterval = 0
    private var lastPinchAt = CGPoint.zero

    init(globe: OpaquePointer) {
        self.globe = globe
        super.init(frame: .zero)
        backgroundColor = .black
        isMultipleTouchEnabled = true
        layer.contentsGravity = .resize
        layer.magnificationFilter = .linear
        isAccessibilityElement = true
        accessibilityLabel = "Globe"
        accessibilityHint = NSLocalizedString("globe_description", comment: "")
        accessibilityTraits = .allowsDirectInteraction

        onePan.maximumNumberOfTouches = 1
        onePan.addTarget(self, action: #selector(handleOnePan))
        twoPan.minimumNumberOfTouches = 2
        twoPan.maximumNumberOfTouches = 2
        twoPan.addTarget(self, action: #selector(handleTwoPan))
        pinch.addTarget(self, action: #selector(handlePinch))
        rotation.addTarget(self, action: #selector(handleRotation))
        let doubleTap = UITapGestureRecognizer(target: self, action: #selector(handleDoubleTap))
        doubleTap.numberOfTapsRequired = 2
        let twoFingerTap = UITapGestureRecognizer(target: self, action: #selector(handleTwoFingerTap))
        twoFingerTap.numberOfTouchesRequired = 2
        let hold = UILongPressGestureRecognizer(target: self, action: #selector(handleLongPress))
        hold.minimumPressDuration = 0.45
        let tap = UITapGestureRecognizer(target: self, action: #selector(handleTap))
        tap.require(toFail: doubleTap)
        quickZoom.numberOfTapsRequired = 1
        quickZoom.minimumPressDuration = 0
        quickZoom.addTarget(self, action: #selector(handleQuickZoom))
        for recognizer in [onePan, twoPan, pinch, rotation, doubleTap, twoFingerTap, hold, tap, quickZoom] {
            recognizer.delegate = self
            addGestureRecognizer(recognizer)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not used") }

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer,
                           shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        true
    }

    // MARK: Size and frames

    override func layoutSubviews() {
        super.layoutSubviews()
        let scale = traitCollection.displayScale
        gc_set_size(globe, UInt32(bounds.width * scale), UInt32(bounds.height * scale), Float(scale))
        start()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil { stop() } else { start() }
    }

    func start() {
        guard link == nil, window != nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(step))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    private func stop() {
        link?.invalidate()
        link = nil
    }

    private var gesturing: Bool {
        [onePan, twoPan, pinch, rotation].contains { $0.state == .began || $0.state == .changed }
    }

    @objc private func step(_ link: CADisplayLink) {
        if gc_tick(globe) {
            show()
            onFrame?()
        }
        onTick?(link.timestamp)
        if link.timestamp - lastStats > 0.5 {
            lastStats = link.timestamp
            let count = statsBuffer.count
            gc_stats(globe, &statsBuffer, count)
            onStats?(String(cString: statsBuffer))
        }
        if !gc_busy(globe) && !gesturing { stop() }
    }

    private func show() {
        var width: UInt32 = 0
        var height: UInt32 = 0
        guard let pixels = gc_frame(globe, &width, &height), width > 0, height > 0 else { return }
        let bytesPerRow = Int(width) * 4
        // Copied: the frame's memory is reused by the next tick.
        guard let data = CFDataCreate(nil, pixels, bytesPerRow * Int(height)),
              let provider = CGDataProvider(data: data),
              let image = CGImage(
                  width: Int(width), height: Int(height),
                  bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: bytesPerRow,
                  space: CGColorSpaceCreateDeviceRGB(),
                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                  provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.contents = image
        CATransaction.commit()
    }

    // MARK: Gestures (points)

    @objc private func handleOnePan(_ g: UIPanGestureRecognizer) {
        // A double-tap drag zooms instead.
        if quickZoom.state == .began || quickZoom.state == .changed {
            g.setTranslation(.zero, in: self)
            return
        }
        let t = g.translation(in: self)
        gc_pan(globe, Float(t.x), Float(t.y))
        g.setTranslation(.zero, in: self)
        onMoved?()
        if g.state == .ended {
            // Let go while moving: the globe carries on and slows.
            let v = g.velocity(in: self)
            if hypot(v.x, v.y) > 150 { fling(vx: v.x, vy: v.y, zoom: 0, at: .zero) }
        }
        start()
    }

    /// Hands momentum to the globe (points a second; zoom as ln of scale a second).
    private func fling(vx: CGFloat, vy: CGFloat, zoom: CGFloat, at: CGPoint) {
        let args = "{\"vx\":\(vx),\"vy\":\(vy),\"zoom\":\(zoom),\"x\":\(at.x),\"y\":\(at.y)}"
        gc_string_free(gc_call(globe, "fling", args))
        start()
    }

    @objc private func handleQuickZoom(_ g: UILongPressGestureRecognizer) {
        let at = g.location(in: self)
        switch g.state {
        case .began:
            quickStart = at
            quickLastY = at.y
            quickRate = 0
            quickTime = CACurrentMediaTime()
        case .changed:
            let dy = at.y - quickLastY
            quickLastY = at.y
            guard abs(at.y - quickStart.y) > 8 else { return }
            let log = dy / 120
            gc_pinch(globe, Float(exp(log)), Float(quickStart.x), Float(quickStart.y))
            let now = CACurrentMediaTime()
            if now > quickTime { quickRate = 0.6 * quickRate + 0.4 * log / CGFloat(now - quickTime) }
            quickTime = now
            onMoved?()
            start()
        case .ended:
            if abs(at.y - quickStart.y) > 8, CACurrentMediaTime() - quickTime < 0.1 {
                fling(vx: 0, vy: 0, zoom: quickRate, at: quickStart)
            }
        default:
            break
        }
    }

    @objc private func handleTap(_ g: UITapGestureRecognizer) {
        onTap?(g.location(in: self))
    }

    @objc private func handleLongPress(_ g: UILongPressGestureRecognizer) {
        if g.state == .began { onLongPress?(g.location(in: self)) }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesBegan(touches, with: event)
        // A finger on the globe stops it.
        gc_string_free(gc_call(globe, "stop_fling", "{}"))
        if (event?.allTouches?.count ?? 0) >= 2 {
            twoFinger = .undecided
            rotating = false
            pinchSinceStart = 1
            turnSinceStart = 0
            moveSinceStart = .zero
            lastMove = .zero
        }
    }

    /// Settles what a two-finger gesture is, once it moved enough: fingers going up or
    /// down together tilt; spreading or twisting zooms and rotates. What moved before the
    /// decision is applied when it falls, so nothing is lost.
    private func decide() {
        guard twoFinger == .undecided else { return }
        let rise = abs(moveSinceStart.y)
        let stretch = abs(pinchSinceStart - 1)
        if rise > 20, abs(moveSinceStart.x) < rise * 0.5, stretch < 0.08, abs(turnSinceStart) < 0.15 {
            twoFinger = .tilt
            gc_tilt(globe, Float(-moveSinceStart.y * 0.3))
        } else if stretch > 0.08 || abs(turnSinceStart) > 0.1 {
            twoFinger = .zoomRotate
            let at = pinch.numberOfTouches >= 2 ? pinch.location(in: self) : CGPoint(x: bounds.midX, y: bounds.midY)
            gc_pinch(globe, Float(pinchSinceStart), Float(at.x), Float(at.y))
            gc_pan(globe, Float(moveSinceStart.x), Float(moveSinceStart.y))
        }
    }

    @objc private func handleTwoPan(_ g: UIPanGestureRecognizer) {
        switch g.state {
        case .began, .changed:
            let total = g.translation(in: self)
            let dx = total.x - lastMove.x
            let dy = total.y - lastMove.y
            lastMove = total
            moveSinceStart = total
            switch twoFinger {
            // Fingers moving up lean the view toward the horizon.
            case .tilt: gc_tilt(globe, Float(-dy * 0.3))
            case .zoomRotate: gc_pan(globe, Float(dx), Float(dy))
            case .undecided: decide()
            }
            onMoved?()
        default:
            lastMove = .zero
        }
        start()
    }

    @objc private func handlePinch(_ g: UIPinchGestureRecognizer) {
        switch twoFinger {
        case .undecided:
            pinchSinceStart *= g.scale
            decide()
        case .zoomRotate where g.state == .ended:
            // Let go while pinching: the zoom carries on and slows.
            let v = twoPan.velocity(in: self)
            fling(vx: v.x, vy: v.y, zoom: g.velocity, at: lastPinchAt)
        case .zoomRotate where g.numberOfTouches >= 2:
            let at = g.location(in: self)
            gc_pinch(globe, Float(g.scale), Float(at.x), Float(at.y))
            lastPinchAt = at
        default:
            break
        }
        g.scale = 1
        start()
    }

    @objc private func handleRotation(_ g: UIRotationGestureRecognizer) {
        switch twoFinger {
        case .undecided:
            turnSinceStart += g.rotation
            decide()
        case .zoomRotate:
            // No turning while pinching until the fingers clearly twist; UIKit's
            // rotation is clockwise-positive, in radians.
            if rotating {
                gc_rotate(globe, Float(g.rotation * 180 / .pi))
            } else {
                turnSinceStart += g.rotation
                if abs(turnSinceStart) > rotateStart { rotating = true }
            }
        case .tilt:
            break
        }
        g.rotation = 0
        start()
    }

    @objc private func handleDoubleTap(_ g: UITapGestureRecognizer) {
        let at = g.location(in: self)
        gc_pinch(globe, 2, Float(at.x), Float(at.y))
        start()
    }

    @objc private func handleTwoFingerTap(_ g: UITapGestureRecognizer) {
        let at = g.location(in: self)
        gc_pinch(globe, 0.5, Float(at.x), Float(at.y))
        start()
    }
}
