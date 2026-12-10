package app.globecraft.mobile

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.view.View
import org.json.JSONArray

/** The ruler's height profile: heights along it (null not loaded yet) as a filled line. */
class ProfileView(context: Context, private val heights: JSONArray) : View(context) {
    private val density = resources.displayMetrics.density
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(255, 110, 110); style = Paint.Style.STROKE; strokeWidth = 2f * density
    }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.argb(150, 150, 64, 64) }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), (96 * density).toInt())
    }

    override fun onDraw(canvas: Canvas) {
        val known = (0 until heights.length()).filter { !heights.isNull(it) }
        if (known.size < 2) return
        val low = known.minOf { heights.getDouble(it) }
        val high = maxOf(known.maxOf { heights.getDouble(it) }, low + 1)
        val w = width.toFloat()
        val h = height.toFloat()
        val step = w / (heights.length() - 1)
        val outline = Path()
        known.forEachIndexed { n, index ->
            val x = index * step
            val y = h - 4 * density - ((heights.getDouble(index) - low) / (high - low)).toFloat() * (h - 8 * density)
            if (n == 0) outline.moveTo(x, y) else outline.lineTo(x, y)
        }
        val area = Path(outline).apply {
            lineTo(known.last() * step, h); lineTo(known.first() * step, h); close()
        }
        canvas.drawPath(area, fill)
        canvas.drawPath(outline, line)
    }
}
