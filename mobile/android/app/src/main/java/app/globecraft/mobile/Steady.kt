package app.globecraft.mobile

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.setValue
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.sqrt

/*
 * How the view follows the phone (Julien, 25 Dec 2026: "Smoother camera/phone movement
 * setting"): like a weight on a spring that never swings past its goal. A trembling hand
 * hardly moves it, a turn takes it along.
 */

/** How smoothly the view follows the phone, 0 (at once) to 1: chosen by the user, kept. */
object Smoothness {
    const val AT_FIRST = 0.5f
    private const val KEY = "follow_smooth"
    private var read = false
    private var kept by mutableFloatStateOf(AT_FIRST)

    fun of(context: Context): Float {
        if (!read) {
            read = true
            kept = settings(context).getFloat(KEY, AT_FIRST).coerceIn(0f, 1f)
        }
        return kept
    }

    fun set(context: Context, share: Float) {
        kept = share.coerceIn(0f, 1f)
        settings(context).edit().putFloat(KEY, kept).apply()
    }

    private fun settings(context: Context) = (context.applicationContext as android.app.Application).getSharedPreferences("size", Context.MODE_PRIVATE)
}

/** Follows how the phone is held, a step a picture. */
class Follower {
    private var now: Held? = null
    private val speed = FloatArray(3)

    fun begin() {
        now = null
        speed.fill(0f)
    }

    /**
     * [seconds] on towards [goal], as [smooth] as chosen; the view is drawn [closer] than
     * in the overview, and trembles so much more. Null when nothing moved.
     */
    fun follow(goal: Held, seconds: Float, smooth: Float, closer: Float): Held? {
        val was = now ?: return goal.also { now = it }
        val away = floatArrayOf(turned(goal.heading, was.heading), was.pitch - goal.pitch, turned(goal.roll, was.roll))
        val near = closer.coerceAtLeast(1f)
        // The further it is behind, the harder the spring pulls: a quick turn is not late.
        val behind = max(abs(away[0]), max(abs(away[1]), abs(away[2])))
        val pull = (AT_ONCE * (SMOOTHEST / AT_ONCE).pow(smooth) / near.pow(CLOSER_SHARE)) * (1 + behind / (QUICK_DEG / sqrt(near)))
        val left = exp(-pull * seconds)
        var moved = 0f
        for (n in away.indices) {
            // No faster than it can stop at its goal.
            val most = pull * abs(away[n])
            if (speed[n] * away[n] < 0) speed[n] = speed[n].coerceIn(-most, most)
            val push = (speed[n] + pull * away[n]) * seconds
            val next = (away[n] + push) * left
            speed[n] = (speed[n] - pull * push) * left
            moved = max(moved, abs(next - away[n]))
            away[n] = next
        }
        if (moved < STILL_DEG / near) return null
        return Held((goal.heading + away[0] + 360f) % 360f, goal.pitch + away[1], turned(0f, goal.roll + away[2])).also { now = it }
    }

    private companion object {
        /** The spring's pull, by the second: with no smoothing, and with the most. */
        const val AT_ONCE = 60f
        const val SMOOTHEST = 5f
        /** This far behind it pulls twice as hard. */
        const val QUICK_DEG = 6f
        /** Drawn ten times nearer it pulls about half as hard. */
        const val CLOSER_SHARE = 0.3f
        /** Less than this is no movement. */
        const val STILL_DEG = 0.002f
    }
}
