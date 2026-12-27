package app.globecraft.mobile

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import java.io.File
import java.time.Instant

/*
 * How the app ended the last times, as Android recorded it: a crash in native code leaves
 * nothing in the app's own run log.
 */

/** So many ends are told, and so much of what was going on at each. */
private const val MOST_EXITS = 6
private const val MOST_TRACE_CHARS = 9_000
private const val MOST_FRAMES = 40
/** A crash counts this long: ten days. */
private const val REMEMBERED_MS = 10L * 24 * 3_600 * 1_000

private fun reason(code: Int) = when (code) {
    ApplicationExitInfo.REASON_CRASH -> "crash (Java)"
    ApplicationExitInfo.REASON_CRASH_NATIVE -> "crash (native)"
    ApplicationExitInfo.REASON_ANR -> "not responding"
    ApplicationExitInfo.REASON_LOW_MEMORY -> "low memory"
    ApplicationExitInfo.REASON_SIGNALED -> "killed by a signal"
    ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE -> "excessive resource usage"
    ApplicationExitInfo.REASON_USER_REQUESTED -> "closed by the user"
    else -> "reason $code"
}

/** Protocol Buffers, as much of it as a crash's record needs: numbers and pieces by their field. */
private class Record(private val bytes: ByteArray, private var at: Int = 0, private val end: Int = bytes.size) {
    private val numbers = HashMap<Int, Long>()
    private val pieces = HashMap<Int, ArrayList<Pair<Int, Int>>>()

    init {
        while (at < end) {
            val key = number().toInt()
            when (key and 7) {
                0 -> numbers[key ushr 3] = number()
                1 -> at += 8
                2 -> {
                    val length = number().toInt()
                    require(length >= 0 && length <= end - at)
                    pieces.getOrPut(key ushr 3) { ArrayList() }.add(at to at + length)
                    at += length
                }
                5 -> at += 4
                else -> error("an unknown record")
            }
        }
    }

    private fun number(): Long {
        var value = 0L
        for (shift in 0 until 64 step 7) {
            val byte = bytes[at++].toLong()
            value = value or ((byte and 127) shl shift)
            if (byte >= 0) break
        }
        return value
    }

    fun number(field: Int) = numbers[field] ?: 0
    fun text(field: Int) = pieces[field]?.first()?.let { (from, to) -> String(bytes, from, to - from) } ?: ""
    fun all(field: Int) = pieces[field].orEmpty().map { (from, to) -> Record(bytes, from, to) }
}

/** What crashed where, from Android's record of it (its `tombstone.proto`). */
private fun nativeCrash(bytes: ByteArray): String {
    val crash = Record(bytes)
    val lines = ArrayList<String>()
    for (signal in crash.all(10)) lines += "${signal.text(2)} ${signal.text(4)}, address 0x${signal.number(9).toString(16)}"
    crash.text(14).takeIf { it.isNotEmpty() }?.let { lines += "message: $it" }
    crash.all(15).forEach { lines += "cause: ${it.text(1)}" }
    val threads = crash.all(16).filter { it.number(1) == crash.number(6) }.flatMap { it.all(2) }
    for (thread in threads) {
        lines += "thread ${thread.text(2)}"
        for (frame in thread.all(4).take(MOST_FRAMES)) {
            lines += "  ${frame.text(6).substringAfterLast('/')} 0x${frame.number(1).toString(16)} ${frame.text(4)}"
        }
    }
    return lines.joinToString("\n")
}

private fun trace(exit: ApplicationExitInfo): String {
    val bytes = exit.traceInputStream?.use { it.readBytes() } ?: return ""
    return if (exit.reason == ApplicationExitInfo.REASON_CRASH_NATIVE) nativeCrash(bytes) else String(bytes).take(MOST_TRACE_CHARS)
}

private fun Context.exits() = getSystemService(ActivityManager::class.java).getHistoricalProcessExitReasons(null, 0, MOST_EXITS)

/** Whether one of the last ends was a crash in native code: the engine's, the system's or a driver's. */
internal fun Context.crashedInNativeCode() = runCatching { exits() }.getOrNull().orEmpty().any {
    it.reason == ApplicationExitInfo.REASON_CRASH_NATIVE && System.currentTimeMillis() - it.timestamp < REMEMBERED_MS
}

private fun Context.errorFile() = File(filesDir, "last-error.txt")

/** Writes down an error nothing caught, which Android's own record tells without its place. */
internal fun Context.keepErrors() {
    val before = Thread.getDefaultUncaughtExceptionHandler()
    if (before is Keeper) return
    Thread.setDefaultUncaughtExceptionHandler(Keeper(errorFile(), before))
}

private class Keeper(val file: File, val before: Thread.UncaughtExceptionHandler?) : Thread.UncaughtExceptionHandler {
    override fun uncaughtException(thread: Thread, error: Throwable) {
        runCatching { file.writeText("${Instant.now()} in ${thread.name}: ${error.stackTraceToString()}".take(MOST_TRACE_CHARS)) }
        before?.uncaughtException(thread, error)
    }
}

/** How the app ended lately, for the shared run log. */
internal fun Context.lastExits(): String = runCatching {
    val ends = exits().map { exit ->
        val told = "${Instant.ofEpochMilli(exit.timestamp)} ended: ${reason(exit.reason)}, status ${exit.status}, " +
            "memory ${exit.pss / 1024} MB of its own, ${exit.rss / 1024} MB in all. ${exit.description ?: ""}"
        val trace = runCatching { trace(exit) }.getOrElse { "its record could not be read: $it" }
        if (trace.isBlank()) told else "$told\n$trace"
    }
    (ends + listOfNotNull(errorFile().takeIf { it.exists() }?.readText())).joinToString("\n\n")
}.getOrElse { "The last ends could not be read: $it" }
