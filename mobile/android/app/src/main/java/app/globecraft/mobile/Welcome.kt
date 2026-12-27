package app.globecraft.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/*
 * A short welcome at the first start: how the globe is moved, and where the rest is. Again
 * from Settings.
 */

private const val WELCOMED = "welcomed"

/** Shown once, to who has the app for the first time. */
internal fun MainActivity.welcomeOnce() {
    val prefs = prefs()
    if (prefs.getBoolean(WELCOMED, false)) return
    // Who had it before this page knows it.
    val new = prefs.all.isEmpty()
    prefs.edit().putBoolean(WELCOMED, true).apply()
    ui.welcome = new
}

private val WELCOME = listOf(
    Icons.WORLD to R.string.welcome_move, Icons.PIN to R.string.welcome_hold,
    Icons.LAYERS to R.string.welcome_layers, Icons.SEARCH to R.string.welcome_search,
    Icons.DIPPER to R.string.welcome_more,
)

/** Over the whole screen: a line for each thing worth knowing, and one button. */
@Composable
fun Welcome(begin: () -> Unit) = Box(
    contentAlignment = Alignment.Center,
    modifier = Modifier.fillMaxSize().background(Ink.copy(alpha = 0.94f)).opaqueToTouch().safeDrawingPadding(),
) {
    Column(Modifier.widthIn(max = 460.dp).verticalScroll(rememberScrollState()).padding(horizontal = 28.dp, vertical = 24.dp)) {
        Words("GlobeCraft", 34.sp, weight = FontWeight.SemiBold)
        Words(stringResource(R.string.welcome_about), 18.sp, Quiet, lines = 3, modifier = Modifier.padding(top = 4.dp, bottom = 22.dp))
        for ((icon, words) in WELCOME) Row(
            horizontalArrangement = Arrangement.spacedBy(18.dp),
            modifier = Modifier.fillMaxWidth().padding(vertical = 11.dp),
        ) {
            LineIcon(icon, 26.dp, Amber)
            Words(stringResource(words), 17.sp, lines = 5, modifier = Modifier.weight(1f))
        }
        Words(stringResource(R.string.welcome_data), 15.sp, Quiet, lines = 5, modifier = Modifier.padding(top = 14.dp, bottom = 18.dp))
        MainButton(stringResource(R.string.welcome_begin), action = begin)
    }
}
