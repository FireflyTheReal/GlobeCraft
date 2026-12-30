package app.globecraft.mobile

import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect

/*
 * What is written over street view's photo: the streets' names on the ground, shops and
 * sights where they stand, the place one came to look at, and a measurement. Where all of
 * it goes is worked out in Rust (`street/aids.rs`).
 */

/** A street's name, its letters so many metres high; [toScreen] carries metres on the ground to the screen. */
class GroundName(val name: String, val letter: Float, val toScreen: FloatArray)

/** A shop or, written larger, a sight. */
class PlaceName(val name: String, val at: Offset, val sight: Boolean)

/** What is measured, from one point to the other, and its length in words. */
class MeasuredLine(val from: Offset?, val to: Offset?, val says: String?)

class StreetLabels(val streets: List<GroundName>, val places: List<PlaceName>, val target: PlaceName?, val measured: MeasuredLine?) {
    /** [covered]: no place's name is written there. */
    fun draw(canvas: Canvas, dp: Float, covered: Rect? = null) {
        for (street in streets) draw(canvas, street)
        // A near one's label lies over the farther ones'.
        for (place in places.asReversed()) label(canvas, dp, place.at, place.name, if (place.sight) SIGHT_DP else PLACE_DP, LIGHT, covered)
        target?.let { label(canvas, dp, it.at, it.name.ifEmpty { "⬇" }, SIGHT_DP, TARGET) }
        measured?.let { draw(canvas, dp, it) }
    }

    private fun draw(canvas: Canvas, street: GroundName) {
        canvas.save()
        canvas.concat(Matrix().apply {
            setValues(street.toScreen)
            preScale(street.letter / GROUND_TEXT, street.letter / GROUND_TEXT)
        })
        text.textSize = GROUND_TEXT
        val (x, y) = -text.measureText(street.name) / 2 to -(text.ascent() + text.descent()) / 2
        text.style = Paint.Style.STROKE
        text.strokeWidth = GROUND_TEXT / 9
        text.color = SHADE
        canvas.drawText(street.name, x, y, text)
        text.style = Paint.Style.FILL
        text.color = LIGHT
        canvas.drawText(street.name, x, y, text)
        canvas.restore()
    }

    /** Words on a stem that stands on [at]. */
    private fun label(canvas: Canvas, dp: Float, at: Offset, words: String, size: Float, colour: Int, covered: Rect? = null) {
        text.textSize = size * dp
        val (wide, high) = text.measureText(words) / 2 + 8 * dp to text.descent() - text.ascent() + 6 * dp
        val foot = at.y - 12 * dp
        // Whole at the screen's edge too.
        val middle = if (2 * wide > canvas.width) canvas.width / 2f else at.x.coerceIn(wide + 4 * dp, canvas.width - wide - 4 * dp)
        val box = RectF(middle - wide, foot - high, middle + wide, foot)
        if (covered != null && box.left < covered.right && box.top < covered.bottom) return
        line.color = colour
        line.strokeWidth = 1.5f * dp
        canvas.drawLine(at.x, at.y, at.x, foot, line)
        fill.color = colour
        canvas.drawCircle(at.x, at.y, 2.5f * dp, fill)
        fill.color = BOX
        canvas.drawRoundRect(box, 7 * dp, 7 * dp, fill)
        text.color = colour
        canvas.drawText(words, box.left + 8 * dp, foot - 3 * dp - text.descent(), text)
    }

    private fun draw(canvas: Canvas, dp: Float, measured: MeasuredLine) {
        val (from, to) = measured.from to measured.to
        if (from != null && to != null) for ((colour, width) in listOf(SHADE to 6f, AMBER to 3f)) {
            line.color = colour
            line.strokeWidth = width * dp
            canvas.drawLine(from.x, from.y, to.x, to.y, line)
        }
        for (end in listOfNotNull(from, to)) {
            fill.color = SHADE
            canvas.drawCircle(end.x, end.y, 7 * dp, fill)
            fill.color = AMBER
            canvas.drawCircle(end.x, end.y, 5 * dp, fill)
        }
        if (from != null && to != null && measured.says != null) label(canvas, dp, (from + to) / 2f, measured.says, SIGHT_DP, AMBER)
    }

    companion object {
        private const val PLACE_DP = 14f
        private const val SIGHT_DP = 16f
        /** Letters on the ground are drawn this large and carried over from there. */
        private const val GROUND_TEXT = 100f
        private const val LIGHT = 0xF5FFFFFF.toInt()
        private const val SHADE = 0x82000000.toInt()
        private const val BOX = 0xD2101A24.toInt()
        private const val TARGET = 0xFF7DB4FF.toInt()
        private const val AMBER = 0xFFFFCD3C.toInt()
        private val text = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
            typeface = Typeface.create(Typeface.DEFAULT, 600, false)
            strokeJoin = Paint.Join.ROUND
        }
        private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeCap = Paint.Cap.ROUND }
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG)

        /** As `street_labels` tells them; [says]: a length in words, by metres, how far it may be off, and whether it is a height. */
        fun of(told: org.json.JSONObject, says: (Double, Double, Boolean) -> String): StreetLabels {
            fun point(list: org.json.JSONArray?) = list?.let { Offset(it.getDouble(0).toFloat(), it.getDouble(1).toFloat()) }
            fun <T> each(key: String, of: (org.json.JSONObject) -> T) = told.optJSONArray(key).let { list -> (0 until (list?.length() ?: 0)).map { of(list!!.getJSONObject(it)) } }
            fun place(of: org.json.JSONObject) = PlaceName(of.optString("name"), Offset(of.getDouble("x").toFloat(), of.getDouble("y").toFloat()), of.optBoolean("sight"))
            return StreetLabels(
                each("streets") { of -> GroundName(of.getString("name"), of.getDouble("letter").toFloat(), of.getJSONArray("m").let { m -> FloatArray(9) { m.getDouble(it).toFloat() } }) },
                each("places", ::place),
                told.optJSONObject("target")?.let(::place),
                told.optJSONObject("measure")?.let {
                    MeasuredLine(point(it.optJSONArray("from")), point(it.optJSONArray("to")), if (it.isNull("metres")) null else says(it.getDouble("metres"), it.getDouble("within"), it.optBoolean("upright")))
                },
            )
        }
    }
}
