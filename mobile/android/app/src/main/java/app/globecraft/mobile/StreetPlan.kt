package app.globecraft.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlin.math.cos
import kotlin.math.sin

/*
 * The small plan in street view: the houses and roads around, north up, which way one
 * looks, and in blue the roads with photos. A touch on one of those goes there.
 */

private val PLAN_SIZE = 132.dp
/** Metres from its middle to its edge. */
private const val PLAN_REACH_M = 100f
private const val CONE_HALF_DEG = 32f
private val PLAN_GROUND = Color(0xF0262C34)
private val PLAN_HOUSE = Color(0xFF4A535F)
private val PLAN_ROAD = Color(0xFF78818D)
private val PLAN_COVERED = Color(0xFF2887FF)

/** A line of the plan: what it is, its width in metres, and its points in metres. */
private class PlanLine(val kind: Int, val width: Float, val path: Path)

private fun lines(plan: FloatArray): List<PlanLine> {
    val lines = ArrayList<PlanLine>()
    var at = 0
    while (at + 2 < plan.size) {
        val (kind, count) = plan[at].toInt() to plan[at + 2].toInt()
        val path = Path()
        for (n in 0 until count) {
            val (x, y) = plan[at + 3 + 2 * n] to plan[at + 4 + 2 * n]
            if (n == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        if (kind == 0) path.close()
        lines += PlanLine(kind, plan[at + 1], path)
        at += 3 + 2 * count
    }
    return lines
}

@Composable
internal fun StreetPlan(plan: FloatArray, state: StreetState, host: StreetHost) {
    val lines = remember(plan) { lines(plan) }
    val shape = RoundedCornerShape(20.dp)
    val says = stringResource(R.string.street_plan)
    val to = rememberUpdatedState(host)
    Canvas(
        Modifier
            .size(PLAN_SIZE)
            .clip(shape)
            .border(1.dp, Edge, shape)
            .semantics { contentDescription = says }
            .pointerInput(Unit) {
                detectTapGestures { at ->
                    val metre = size.width / 2 / PLAN_REACH_M
                    to.value.goOnPlan((at.x - size.width / 2) / metre, (at.y - size.height / 2) / metre)
                }
            },
    ) {
        drawRect(PLAN_GROUND)
        val metre = size.width / 2 / PLAN_REACH_M
        drawContext.canvas.save()
        drawContext.canvas.translate(center.x, center.y)
        drawContext.canvas.scale(metre, metre)
        for (line in lines) when (line.kind) {
            0 -> drawPath(line.path, PLAN_HOUSE)
            1 -> drawPath(line.path, PLAN_ROAD, style = Stroke(line.width, cap = StrokeCap.Round, join = StrokeJoin.Round))
            else -> drawPath(line.path, PLAN_COVERED.copy(alpha = if (line.kind == 3) 1f else 0.6f), style = Stroke(2.5.dp.toPx() / metre, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        drawContext.canvas.restore()
        if (state.photo?.heading != null) {
            fun toward(aside: Float) = Math.toRadians((state.bearing + aside).toDouble()).let { center + Offset(sin(it).toFloat(), -cos(it).toFloat()) * 28.dp.toPx() }
            val (left, ahead, right) = Triple(toward(-CONE_HALF_DEG), toward(0f), toward(CONE_HALF_DEG))
            drawPath(Path().apply { moveTo(center.x, center.y); lineTo(left.x, left.y); lineTo(ahead.x, ahead.y); lineTo(right.x, right.y); close() }, Color.White.copy(alpha = 0.45f))
        }
        drawCircle(Color.White, 7.dp.toPx())
        drawCircle(PLAN_COVERED, 5.dp.toPx())
    }
}
