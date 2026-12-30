package app.globecraft.mobile

/** The Rust globe (crates/globecraft-mobile/src/android.rs). Gestures are in dp. */
object GlobeNative {
    init {
        System.loadLibrary("globecraft_mobile")
    }

    /** [tick]'s answer: keep ticking. */
    const val TICK_BUSY = 1
    /** [tick]'s answer: a new frame is ready, with all that lies over it. */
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
    /** Copies the newest frame into [buffer]: its width shl 16 or its height, 0 if it could not. */
    external fun frame(handle: Long, buffer: android.hardware.HardwareBuffer): Int
    /** As [frame], into a direct buffer of [width] by [height] pixels. */
    external fun frameInto(handle: Long, buffer: java.nio.ByteBuffer, width: Int, height: Int): Int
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
    /** The mesh over the frame, in parts: corners (x, y in px), a colour for each, triangles. */
    external fun meshParts(handle: Long): Int
    external fun meshPositions(handle: Long, part: Int): FloatArray?
    external fun meshColours(handle: Long, part: Int): IntArray?
    external fun meshIndices(handle: Long, part: Int): ShortArray?
    /**
     * The bright satellites over a place, ten numbers each: catalogue number, bearing,
     * height, magnitudes over the faintest seen, magnitude, distance (km), whether the Sun
     * lights it, its bearing and height some seconds before, and what it is picked as.
     */
    external fun skyCraft(handle: Long, lat: Double, lon: Double, heightM: Double, unix: Double, cityMcd: Double): FloatArray?
    /** The mountains' outlines: how many points, then for each its bearing, height (degrees) and distance (km). */
    external fun outlines(handle: Long): FloatArray?
    /** How high the land stands against the sky, degrees, at even steps round from north; empty while nothing is known. */
    external fun landEdge(handle: Long): FloatArray?
    /**
     * The sky over a place at a moment (Unix seconds), [cityMcd] of light from cities
     * straight up, through a glass that adds [gain] magnitudes, before a [land] (`landEdge`)
     * and what is behind it if one looks [throughGround]; read by [SkyNow]. It needs
     * no globe: any thread may ask.
     */
    external fun nightSky(lat: Double, lon: Double, heightM: Double, unix: Double, cityMcd: Double, gain: Double, throughGround: Boolean, land: FloatArray): IntArray?
    /** The stars only the glass shows, [radius] degrees about a direction; read by [FaintStars]. It needs no globe either. */
    external fun faintStars(lat: Double, lon: Double, heightM: Double, unix: Double, cityMcd: Double, gain: Double, throughGround: Boolean, land: FloatArray, bearing: Float, up: Float, radius: Double): IntArray?
    /**
     * The disc of a [body] (as in `sky_bodies`) from a place at a moment, some [side]
     * pixels wide, and its moons; read by [Disc]. It needs no globe either.
     */
    external fun closeUp(lat: Double, lon: Double, unix: Double, body: Int, side: Int): IntArray?
    /** Lets go of the maps the discs were drawn from. */
    external fun forgetMaps()
    /**
     * Street view's photo (-1), or a sharper piece of it, handed over once: its width, its
     * height and its pixels.
     */
    external fun streetPicture(handle: Long, piece: Int): IntArray?
    /** The pieces to hold for what is looked at, by twos: a piece's number, and 1 if it can be taken now. */
    external fun streetPieces(handle: Long, yaw: Double, pitch: Double, field: Double, width: Float, height: Float): IntArray?
    /**
     * The photo (-1) or a piece of it as it is looked at: triangles, first where their
     * corners stand on the screen, then the corners' places in the picture (0 to 1).
     */
    external fun streetMesh(handle: Long, piece: Int, yaw: Double, pitch: Double, field: Double, width: Float, height: Float, gone: Double): FloatArray?
    /** As [streetMesh] gives it, but bent as an eye is to see it in a cardboard viewer, on a screen of [perMm] pixels a millimetre. */
    external fun streetEye(handle: Long, piece: Int, right: Boolean, yaw: Double, pitch: Double, roll: Double, width: Float, height: Float, perMm: Float): FloatArray?
    /**
     * The plan of the streets around the photo: for each line what it is (0 a house, 1 a
     * road, 2 one with photos, 3 with all-round ones), its width in metres, how many points
     * it has, and those, metres east and south of the photo.
     */
    external fun streetPlan(handle: Long): FloatArray?
    /** The arrows on the street, six corners each. */
    external fun streetArrows(handle: Long, yaw: Double, pitch: Double, field: Double, width: Float, height: Float): FloatArray?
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
