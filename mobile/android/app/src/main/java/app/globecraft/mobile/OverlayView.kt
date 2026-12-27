package app.globecraft.mobile

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.fonts.FontStyle
import android.util.TypedValue
import android.view.View
import org.json.JSONObject

/**
 * What lies over the globe: lines and symbols as one mesh of triangles, and the names,
 * both made by Rust for the frame under them (crates/globecraft-mobile/src/scene.rs).
 * Names come in the order of their weight; one that would cover another is left out.
 */
class OverlayView(context: Context) : View(context) {
    private class Part(val positions: FloatArray, val colours: IntArray, val indices: ShortArray)

    private class Name(
        val text: String, val kind: Int, val x: Float, val y: Float, val reach: Float,
        /** Another world's: how much larger (0 to 1), slanted, picked. */
        val larger: Float, val slanted: Boolean, val picked: Boolean,
    )

    private val density = resources.displayMetrics.density
    private var parts: List<Part> = emptyList()
    private var names: List<Name> = emptyList()
    private var covered: List<RectF> = emptyList()
    private var wind = FloatArray(0)
    private val windLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        strokeWidth = 2f * density; strokeCap = Paint.Cap.ROUND
    }
    private val placed = ArrayList<RectF>()
    /** Where the controls stand (px): no name is drawn under them. */
    var taken: Map<String, RectF> = emptyMap()

    private fun sp(value: Float) =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, value, resources.displayMetrics)

    /** White: the corners' own colours are multiplied with it. */
    private val mesh = Paint().apply { color = Color.WHITE }
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
    private val halo = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = HALO
        style = Paint.Style.STROKE
        strokeWidth = 2.4f * density
        strokeJoin = Paint.Join.ROUND
    }
    private val dot = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
    private val dotEdge = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = HALO }
    /** The controls' typeface, for the names on the map too. */
    private val plain = resources.getFont(R.font.barlow_medium)
    private val strong = resources.getFont(R.font.barlow_semibold)
    private val slanted = Typeface.create(plain, FontStyle.FONT_WEIGHT_MEDIUM, true)

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    /** Takes what Rust has drawn over the frame shown. */
    fun take(handle: Long, namesJson: String?) {
        parts = (0 until GlobeNative.meshParts(handle)).mapNotNull { part ->
            Part(
                GlobeNative.meshPositions(handle, part) ?: return@mapNotNull null,
                GlobeNative.meshColours(handle, part) ?: return@mapNotNull null,
                GlobeNative.meshIndices(handle, part) ?: return@mapNotNull null,
            )
        }
        val json = namesJson?.let { runCatching { JSONObject(it) }.getOrNull() }
        val list = json?.optJSONArray("names")
        names = (0 until minOf(list?.length() ?: 0, MAX_NAMES)).mapNotNull { n ->
            val name = list?.optJSONObject(n) ?: return@mapNotNull null
            Name(
                name.optString("t"), name.optInt("k"),
                name.optDouble("x").toFloat() * density, name.optDouble("y").toFloat() * density,
                name.optDouble("r", 0.0).toFloat() * density,
                name.optDouble("s", 0.0).toFloat(), name.optBoolean("i"), name.optBoolean("p"),
            )
        }
        val boxes = json?.optJSONArray("taken")
        covered = (0 until (boxes?.length() ?: 0)).mapNotNull { n ->
            val box = boxes?.optJSONArray(n) ?: return@mapNotNull null
            val side = { i: Int -> box.optDouble(i).toFloat() * density }
            RectF(side(0), side(1), side(2), side(3))
        }
        invalidate()
    }

    /** The wind's strokes for this step (eight floats each), drawn under everything. */
    fun updateWind(strokes: FloatArray?) {
        wind = strokes ?: FloatArray(0)
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val d = density
        var w = 0
        while (w + 7 < wind.size) {
            windLine.color = Color.argb(wind[w + 7].toInt(), wind[w + 4].toInt(), wind[w + 5].toInt(), wind[w + 6].toInt())
            canvas.drawLine(wind[w] * d, wind[w + 1] * d, wind[w + 2] * d, wind[w + 3] * d, windLine)
            w += 8
        }
        for (part in parts) {
            canvas.drawVertices(
                Canvas.VertexMode.TRIANGLES, part.positions.size, part.positions, 0, null, 0,
                part.colours, 0, part.indices, 0, part.indices.size, mesh,
            )
        }
        placed.clear()
        placed.addAll(taken.values)
        placed.addAll(covered)
        for (name in names) drawName(canvas, name)
    }

    private fun drawName(canvas: Canvas, name: Name) {
        if (name.text.isEmpty()) return
        val d = density
        when (name.kind) {
            COUNTRY -> { text.textSize = sp(14f); text.typeface = strong }
            STATE -> { text.textSize = sp(12f); text.typeface = slanted }
            TOWN, TOWN_HELD -> { text.textSize = sp(12f); text.typeface = plain }
            PICKED -> { text.textSize = sp(13f); text.typeface = strong }
            THERE -> { text.textSize = sp(12f + 5f * name.larger); text.typeface = if (name.picked) strong else if (name.slanted) slanted else plain }
            else -> { text.textSize = sp(11f); text.typeface = strong }
        }
        text.color = if (name.picked) PICKED_COLOUR else Color.WHITE
        halo.textSize = text.textSize
        halo.typeface = text.typeface
        val width = text.measureText(name.text)
        val height = text.textSize
        // Towns and symbols have their name beside them; the others are centred.
        val left = when (name.kind) {
            TOWN -> name.x + 5 * d
            BESIDE, PICKED -> name.x + name.reach + 3 * d
            else -> name.x - width / 2
        }
        val box = RectF(left, name.y - height / 2, left + width, name.y + height / 2)
        box.inset(-NAME_PADDING_DP * d, -NAME_PADDING_DP * d)
        if (name.kind != PICKED && !name.picked && placed.any { RectF.intersects(it, box) }) return
        placed.add(box)
        if (name.kind == TOWN) {
            canvas.drawCircle(name.x, name.y, 3.7f * d, dotEdge)
            canvas.drawCircle(name.x, name.y, 2.5f * d, dot)
        }
        val baseline = name.y + height * 0.35f
        canvas.drawText(name.text, left, baseline, halo)
        canvas.drawText(name.text, left, baseline, text)
    }

    private companion object {
        /** The kinds of names (`Globe::names_json`). */
        const val COUNTRY = 0
        const val STATE = 1
        const val TOWN = 2
        const val BESIDE = 3
        const val PICKED = 4
        /** The town one is in, its own place out of view. */
        const val TOWN_HELD = 6
        /** A place of another world, over its middle. */
        const val THERE = 7
        /** Amber, as the ring round it. */
        val PICKED_COLOUR = Color.rgb(255, 190, 60)
        const val MAX_NAMES = 500
        /** The controls' ink, let through a little: black looked cut out. */
        val HALO = Color.argb(178, 10, 17, 24)
        /** Space kept clear round a name. */
        const val NAME_PADDING_DP = 3f
    }
}
