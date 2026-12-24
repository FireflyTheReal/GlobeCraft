package app.globecraft.mobile

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Path
import android.graphics.Typeface
import android.graphics.fonts.FontStyle
import android.util.TypedValue
import android.view.View
import org.json.JSONArray

/**
 * Borders, names and markers over the globe, drawn from the frame's geometry
 * (crates/globecraft-mobile/src/overlays.rs). Names come in priority order; one that
 * would overlap a name already placed is left out. Text follows the system's size.
 */
class OverlayView(context: Context) : View(context) {
    private val density = resources.displayMetrics.density
    private var lines = FloatArray(0)
    private var labels = JSONArray()
    private var markers = JSONArray()
    private var paths = JSONArray()
    private var wind = FloatArray(0)
    private val windLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        strokeWidth = 2f * density; strokeCap = Paint.Cap.ROUND
    }
    private val placed = ArrayList<RectF>()
    /** Where the controls stand (px): no name is drawn under them. */
    var taken: Map<String, RectF> = emptyMap()

    private fun sp(value: Float) =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, value, resources.displayMetrics)

    private val countryLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(220, 255, 255, 255); strokeWidth = 1.4f * density
    }
    private val stateLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(150, 255, 236, 180); strokeWidth = 1f * density
    }
    private val cityLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(110, 255, 255, 255); strokeWidth = 0.8f * density
    }
    private val disputedLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(200, 255, 170, 120); strokeWidth = 1.2f * density
    }
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
    private val halo = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(200, 0, 0, 0)
        style = Paint.Style.STROKE
        strokeWidth = 3f * density
        strokeJoin = Paint.Join.ROUND
    }
    private val dot = Paint(Paint.ANTI_ALIAS_FLAG)
    /** The controls' typeface, for the names on the map too. */
    private val plain = resources.getFont(R.font.barlow_medium)
    private val strong = resources.getFont(R.font.barlow_semibold)
    private val slanted = Typeface.create(plain, FontStyle.FONT_WEIGHT_MEDIUM, true)

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    /** The new frame's overlays, all in dp. */
    fun update(lines: FloatArray?, labels: String?, markers: String?, paths: String?) {
        this.lines = lines ?: FloatArray(0)
        this.labels = parse(labels)
        this.markers = parse(markers)
        this.paths = parse(paths)
        invalidate()
    }

    fun updateMarkers(markers: String?, paths: String?) {
        this.markers = parse(markers)
        this.paths = parse(paths)
        invalidate()
    }

    /** The wind's strokes for this step (eight floats each), drawn under everything. */
    fun updateWind(strokes: FloatArray?) {
        wind = strokes ?: FloatArray(0)
        invalidate()
    }

    private fun parse(json: String?) = json?.let { runCatching { JSONArray(it) }.getOrNull() } ?: JSONArray()

    private val pathPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE; strokeJoin = Paint.Join.ROUND; strokeCap = Paint.Cap.ROUND
    }
    private val dash = android.graphics.DashPathEffect(floatArrayOf(8f, 6f), 0f)

    /** Lines on the ground: storm tracks, the library's lines, the ruler. */
    private fun drawPaths(canvas: Canvas) {
        val d = density
        for (n in 0 until paths.length()) {
            val path = paths.optJSONObject(n) ?: continue
            val points = path.optJSONArray("p") ?: continue
            if (points.length() < 4) continue
            val line = Path()
            line.moveTo(points.optDouble(0).toFloat() * d, points.optDouble(1).toFloat() * d)
            var i = 2
            while (i + 1 < points.length()) {
                line.lineTo(points.optDouble(i).toFloat() * d, points.optDouble(i + 1).toFloat() * d)
                i += 2
            }
            pathPaint.color = runCatching { Color.parseColor(path.optString("c")) }.getOrDefault(Color.WHITE)
            pathPaint.strokeWidth = path.optDouble("w", 1.5).toFloat() * d
            pathPaint.pathEffect = if (path.optBoolean("d")) dash else null
            canvas.drawPath(line, pathPaint)
        }
    }

    override fun onDraw(canvas: Canvas) {
        val d = density
        var w = 0
        while (w + 7 < wind.size) {
            windLine.color = Color.argb(wind[w + 7].toInt(), wind[w + 4].toInt(), wind[w + 5].toInt(), wind[w + 6].toInt())
            canvas.drawLine(wind[w] * d, wind[w + 1] * d, wind[w + 2] * d, wind[w + 3] * d, windLine)
            w += 8
        }
        var i = 0
        while (i + 4 < lines.size) {
            val paint = when (lines[i + 4].toInt()) {
                0 -> countryLine
                1 -> stateLine
                2 -> cityLine
                else -> disputedLine
            }
            canvas.drawLine(lines[i] * d, lines[i + 1] * d, lines[i + 2] * d, lines[i + 3] * d, paint)
            i += 5
        }
        placed.clear()
        placed.addAll(taken.values)
        drawPaths(canvas)
        drawMarkers(canvas)
        for (n in 0 until minOf(labels.length(), MAX_LABELS)) {
            val label = labels.optJSONObject(n) ?: continue
            val kind = label.optInt("k")
            val name = label.optString("t")
            if (name.isEmpty()) continue
            when (kind) {
                0 -> { text.textSize = sp(14f); text.typeface = strong }
                1 -> { text.textSize = sp(12f); text.typeface = slanted }
                else -> { text.textSize = sp(12f); text.typeface = plain }
            }
            halo.textSize = text.textSize
            halo.typeface = text.typeface
            val x = label.optDouble("x").toFloat() * d
            val y = label.optDouble("y").toFloat() * d
            val width = text.measureText(name)
            val height = text.textSize
            // Cities sit beside their dot; countries and states are centred.
            val left = if (kind == 2) x + 5 * d else x - width / 2
            val box = RectF(left, y - height / 2, left + width, y + height / 2)
            box.inset(-LABEL_PADDING_DP * d, -LABEL_PADDING_DP * d)
            if (placed.any { RectF.intersects(it, box) }) continue
            placed.add(box)
            val baseline = y + height * 0.35f
            if (kind == 2) {
                dot.color = Color.WHITE
                canvas.drawCircle(x, y, 2.5f * d, halo)
                canvas.drawCircle(x, y, 2.5f * d, dot)
            }
            canvas.drawText(name, left, baseline, halo)
            canvas.drawText(name, left, baseline, text)
        }
    }

    private fun drawMarkers(canvas: Canvas) {
        val d = density
        for (n in 0 until markers.length()) {
            val marker = markers.optJSONObject(n) ?: continue
            val x = marker.optDouble("x").toFloat() * d
            val y = marker.optDouble("y").toFloat() * d
            when (marker.optString("k")) {
                "me" -> {
                    val radius = marker.optDouble("r").toFloat() * d
                    if (radius > 8 * d) {
                        dot.color = Color.argb(50, 66, 133, 244)
                        canvas.drawCircle(x, y, radius, dot)
                    }
                    dot.color = Color.WHITE
                    canvas.drawCircle(x, y, 9 * d, dot)
                    dot.color = Color.rgb(66, 133, 244)
                    canvas.drawCircle(x, y, 6.5f * d, dot)
                }
                "pin" -> {
                    canvas.save()
                    canvas.translate(x, y)
                    canvas.scale(d, d)
                    planeOutline.strokeWidth = 2f
                    canvas.drawPath(pinShape, planeOutline)
                    placed.add(RectF(x - 14 * d, y - 39 * d, x + 14 * d, y))
                    dot.color = AMBER
                    canvas.drawPath(pinShape, dot)
                    dot.color = INK
                    canvas.drawCircle(0f, -25f, 5f, dot)
                    canvas.restore()
                }
                "place" -> drawNamedDot(canvas, x, y, marker.optString("t"), Color.rgb(251, 188, 4))
                "station" -> drawNamedDot(canvas, x, y, marker.optString("t"), Color.rgb(0, 200, 255))
                "plane" -> drawPlane(canvas, x, y, marker.optDouble("a").toFloat(), marker.optString("c"), marker.optBoolean("s"))
                "dot" -> {
                    val r = marker.optDouble("r", 3.0).toFloat() * d
                    dot.color = Color.argb(160, 0, 0, 0)
                    canvas.drawCircle(x, y, r + 1f * d, dot)
                    dot.color = runCatching { Color.parseColor(marker.optString("c")) }.getOrDefault(Color.WHITE)
                    canvas.drawCircle(x, y, r, dot)
                    marker.optString("t").takeIf { it.isNotEmpty() }?.let { label ->
                        text.textSize = sp(11f); text.typeface = strong
                        halo.textSize = text.textSize; halo.typeface = text.typeface
                        canvas.drawText(label, x + r + 3 * d, y + text.textSize * 0.35f, halo)
                        canvas.drawText(label, x + r + 3 * d, y + text.textSize * 0.35f, text)
                        placed.add(RectF(x - r, y - text.textSize / 2, x + r + 3 * d + text.measureText(label), y + text.textSize / 2))
                    }
                }
            }
        }
    }

    /** The pin over a picked place, its tip at the place, in dp. */
    private val pinShape = Path().apply {
        moveTo(0f, 0f); cubicTo(-9f, -11f, -14f, -18f, -14f, -25f)
        arcTo(-14f, -39f, 14f, -11f, 180f, 180f, false)
        cubicTo(14f, -18f, 9f, -11f, 0f, 0f); close()
    }

    /** A plane's outline, nose up, in a box 2 units across (scaled to its kind). */
    private val planeShape = Path().apply {
        moveTo(0f, -1f); lineTo(0.12f, -0.6f); lineTo(0.12f, -0.2f); lineTo(0.95f, 0.25f)
        lineTo(0.95f, 0.4f); lineTo(0.12f, 0.15f); lineTo(0.1f, 0.65f); lineTo(0.35f, 0.85f)
        lineTo(0.35f, 0.97f); lineTo(0f, 0.88f); lineTo(-0.35f, 0.97f); lineTo(-0.35f, 0.85f)
        lineTo(-0.1f, 0.65f); lineTo(-0.12f, 0.15f); lineTo(-0.95f, 0.4f); lineTo(-0.95f, 0.25f)
        lineTo(-0.12f, -0.2f); lineTo(-0.12f, -0.6f); close()
    }
    private val planeOutline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(200, 0, 0, 0); style = Paint.Style.STROKE; strokeJoin = Paint.Join.ROUND
    }

    private fun drawPlane(canvas: Canvas, x: Float, y: Float, angle: Float, kind: String, picked: Boolean) {
        val d = density
        val size = (if (picked) 13f else when (kind) { "heavy" -> 11f; "light", "helicopter", "drone", "balloon" -> 7f; else -> 9f }) * d
        // Amber is for the one picked; the others tell their kind.
        dot.color = if (picked) AMBER else when (kind) {
            "helicopter" -> Color.rgb(150, 225, 150)
            "fast" -> Color.rgb(255, 140, 130)
            else -> Color.rgb(207, 224, 232)
        }
        canvas.save()
        canvas.translate(x, y)
        canvas.rotate(angle)
        canvas.scale(size, size)
        planeOutline.strokeWidth = 1.6f / size * d
        canvas.drawPath(planeShape, planeOutline)
        canvas.drawPath(planeShape, dot)
        canvas.restore()
    }

    private fun drawNamedDot(canvas: Canvas, x: Float, y: Float, name: String, colour: Int) {
        val d = density
        dot.color = Color.BLACK
        canvas.drawCircle(x, y, 6 * d, dot)
        dot.color = colour
        canvas.drawCircle(x, y, 4.5f * d, dot)
        if (name.isEmpty()) return
        text.textSize = sp(12f)
        text.typeface = strong
        halo.textSize = text.textSize
        halo.typeface = text.typeface
        val width = text.measureText(name)
        val box = RectF(x + 8 * d, y - text.textSize / 2, x + 8 * d + width, y + text.textSize / 2)
        placed.add(box)
        canvas.drawText(name, x + 8 * d, y + text.textSize * 0.35f, halo)
        canvas.drawText(name, x + 8 * d, y + text.textSize * 0.35f, text)
    }

    private companion object {
        /** The look's amber, for what is picked, and its ink (`Look.kt`). */
        val AMBER = Color.rgb(255, 190, 60)
        val INK = Color.rgb(18, 33, 43)
        /** Names drawn at most, as on the desktop. */
        const val MAX_LABELS = 500
        /** Space kept clear round a name. */
        const val LABEL_PADDING_DP = 3f
    }
}
