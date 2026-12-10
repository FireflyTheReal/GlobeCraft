package app.globecraft.mobile

/** The Rust globe (crates/globecraft-mobile/src/android.rs). Gestures are in dp. */
object GlobeNative {
    init {
        System.loadLibrary("globecraft_mobile")
    }

    /** [tick]'s answer: keep ticking. */
    const val TICK_BUSY = 1
    /** [tick]'s answer: a new frame is on screen, so its overlays changed. */
    const val TICK_NEW_FRAME = 2

    /**
     * Starts the globe with its caches below [appDir]; 0 if it could not start. [context]
     * lets the Rust side check server certificates with Android's own verifier;
     * [memoryBytes] (the device's RAM) sizes the tile caches; [language] is a BCP 47 tag.
     */
    external fun create(
        context: android.content.Context,
        appDir: String,
        memoryBytes: Long,
        language: String,
    ): Long
    external fun destroy(handle: Long)
    /** The Surface to draw into, or null when it is gone. */
    external fun setSurface(handle: Long, surface: android.view.Surface?)
    external fun setSize(handle: Long, width: Int, height: Int, density: Float)
    external fun pan(handle: Long, dx: Float, dy: Float)
    external fun pinch(handle: Long, scale: Float, x: Float, y: Float)
    external fun rotate(handle: Long, degrees: Float)
    external fun tilt(handle: Long, degrees: Float)
    external fun setRelief(handle: Long, on: Boolean)
    /** One display refresh; [TICK_BUSY] and [TICK_NEW_FRAME] as bits. */
    external fun tick(handle: Long): Int
    external fun stats(handle: Long): String?
    /** The run log's last part (up to 64 KB), to share in a bug report. */
    external fun log(): String?
    /**
     * Everything else (crates/globecraft-mobile/src/calls.rs): runs [name] with [args], a
     * JSON object, and returns its JSON answer or null.
     */
    external fun call(handle: Long, name: String, args: String): String?
    /** The frame's border segments in dp: x0, y0, x1, y1, kind for each. */
    external fun lines(handle: Long): FloatArray?
    /** The wind's strokes moved one step, in dp: x0, y0, x1, y1, red, green, blue, alpha. */
    external fun wind(handle: Long): FloatArray?
}

/** [GlobeNative] bound to one globe, with JSON arguments built from pairs. */
class Globe(val handle: Long) {
    fun call(name: String, vararg args: Pair<String, Any?>): String? {
        val json = org.json.JSONObject()
        for ((key, value) in args) json.put(key, value)
        return GlobeNative.call(handle, name, json.toString())
    }
}
