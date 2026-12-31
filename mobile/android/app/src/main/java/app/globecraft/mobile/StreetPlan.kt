package app.globecraft.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.cos
import kotlin.math.sin

/*
 * The small plan in street view: the houses and roads around, north up, which way one
 * looks, and in blue the roads with photos. A touch on it opens the map (Julien, 30 Dec 2026):
 * the plan grows over the upper half of the screen (lying: the left one) and gives way to
 * the globe itself there, the photo stays in the other half.
 */

private val PLAN_SIZE = 132.dp

/** From the corner, before the layout has told where the plan is. */
private val PLAN_FROM = 16.dp
/** Metres from its middle to its edge. */
private const val PLAN_REACH_M = 100f
private val PLAN_ROUND = 20.dp
/** The plan fades over this last share of its way. */
private const val PLAN_GOES_FROM = 0.35f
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

/** In the photo's corner. */
@Composable
internal fun StreetPlan(plan: FloatArray, state: StreetState, open: () -> Unit) {
    val shape = RoundedCornerShape(PLAN_ROUND)
    val says = stringResource(R.string.street_plan)
    PlanDrawing(plan, state, Modifier.size(PLAN_SIZE).clip(shape).border(1.dp, Edge, shape).clickable(onClickLabel = says, role = Role.Button, onClick = open).semantics { contentDescription = says })
}

@Composable
private fun PlanDrawing(plan: FloatArray, state: StreetState, modifier: Modifier) {
    val lines = remember(plan) { lines(plan) }
    Canvas(modifier) {
        drawRect(PLAN_GROUND)
        val metre = size.minDimension / 2 / PLAN_REACH_M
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

/** The part of the screen the map takes, as far as it is open ([share]). */
internal fun mapPart(whole: IntSize, share: Float): Rect {
    val lying = whole.width > whole.height
    return Rect(0f, 0f, whole.width * (if (lying) share / 2 else 1f), whole.height * (if (lying) 1f else share / 2))
}

/** Over the globe in its part of the screen: the plan on its way, where one stands, and what closes the map. */
@Composable
internal fun BoxScope.StreetMap(state: StreetState, host: StreetHost, whole: IntSize, share: Float) {
    if (share == 0f || whole == IntSize.Zero) return
    val full = mapPart(whole, 1f)
    val px = LocalDensity.current
    val small = state.planAt ?: with(px) { Rect(Offset(PLAN_FROM.toPx(), PLAN_FROM.toPx()), Size(PLAN_SIZE.toPx(), PLAN_SIZE.toPx())) }
    val at = lerp(small, full, share)
    // It gives way to the map once it is nearly there.
    val shows = ((1 - share) / PLAN_GOES_FROM).coerceAtMost(1f)
    state.plan?.takeIf { it.isNotEmpty() && shows > 0 }?.let { plan ->
        with(px) {
            PlanDrawing(plan, state, Modifier.offset { IntOffset(at.left.toInt(), at.top.toInt()) }.size(at.width.toDp(), at.height.toDp()).alpha(shows).clip(RoundedCornerShape(PLAN_ROUND * (1 - share))))
        }
    }
    if (share < 1f) return
    with(px) {
        Box(Modifier.size(full.width.toDp(), full.height.toDp())) {
            Canvas(Modifier.fillMaxSize().clipToBounds()) { state.here?.let { here(it, state.bearing - state.mapHeading, state.photo?.heading != null) } }
            Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Start))) {
                Box(Modifier.align(Alignment.TopEnd).padding(8.dp).clip(CircleShape).background(Ink)) { IconButton(Icons.CLOSE, stringResource(R.string.street_map_close)) { host.showMap(false) } }
                Words(state.mapCredits, 12.sp, shadow = OnMap, modifier = Modifier.align(Alignment.BottomStart).padding(10.dp))
            }
        }
    }
}

/** Where the photo was taken, and which way one looks ([toward]: degrees from the map's top). */
private fun DrawScope.here(at: Offset, toward: Float, known: Boolean) {
    if (known) {
        fun side(aside: Float) = Math.toRadians((toward + aside).toDouble()).let { at + Offset(sin(it).toFloat(), -cos(it).toFloat()) * 46.dp.toPx() }
        val (left, ahead, right) = Triple(side(-CONE_HALF_DEG), side(0f), side(CONE_HALF_DEG))
        drawPath(Path().apply { moveTo(at.x, at.y); lineTo(left.x, left.y); lineTo(ahead.x, ahead.y); lineTo(right.x, right.y); close() }, Color.White.copy(alpha = 0.5f))
    }
    drawCircle(Color.White, 10.dp.toPx(), at)
    drawCircle(PLAN_COVERED, 7.dp.toPx(), at)
}
