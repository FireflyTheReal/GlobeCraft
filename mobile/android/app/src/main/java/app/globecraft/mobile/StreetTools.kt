package app.globecraft.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The photo of the same spot on another day. */
class OtherDay(val picture: StreetPicture, val round: Boolean, val day: String?)

/** Then and now: the line between the two days, to drag, and on which side each is. */
@Composable
internal fun BoxScope.DayLine(state: StreetState) {
    val other = state.other ?: return
    val says = stringResource(R.string.then_and_now)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = with(LocalDensity.current) { maxWidth.toPx() }
        val at = maxWidth * state.split
        Box(Modifier.offset(at - 1.dp).width(2.dp).fillMaxHeight().background(Color.White))
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .offset(at - 28.dp)
                .width(56.dp)
                .fillMaxHeight()
                .semantics { contentDescription = says }
                .pointerInput(Unit) { detectHorizontalDragGestures { change, by -> change.consume(); state.split = (state.split + by / wide).coerceIn(LEAST_SHARE, 1 - LEAST_SHARE) } },
        ) { Box(Modifier.size(40.dp).clip(CircleShape).background(Light), Alignment.Center) { LineIcon(Icons.SPLIT, 24.dp, Ink) } }
        // Low enough to be clear of the plan and the street's name.
        val chip = Modifier.align(Alignment.CenterStart).clip(CircleShape).background(Ink)
        other.day?.let { Words(it, 16.sp, modifier = Modifier.padding(start = 12.dp).then(chip).padding(horizontal = 12.dp, vertical = 6.dp)) }
        state.photo?.day?.let { Words(it, 16.sp, modifier = Modifier.align(Alignment.CenterEnd).padding(end = 12.dp).clip(CircleShape).background(Ink).padding(horizontal = 12.dp, vertical = 6.dp)) }
    }
}

private const val LEAST_SHARE = 0.06f
