package app.globecraft.mobile

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorSpace
import android.graphics.Paint
import android.graphics.Rect
import android.hardware.HardwareBuffer
import java.nio.ByteBuffer

/**
 * The globe's frames as pictures. Each is copied into the next of a few buffers the GPU
 * reads directly, so the screen may still be drawing the last one meanwhile; a device
 * without such buffers gets an ordinary picture.
 */
class Frames(private val handle: Long, private val width: Int, private val height: Int) {
    private class Buffer(val pixels: HardwareBuffer, val picture: Bitmap)

    private val buffers = ArrayList<Buffer>()
    private var next = 0
    private var plain: Pair<Bitmap, ByteBuffer>? = null
    private var shown: Bitmap? = null
    private val part = Rect()
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)

    init {
        if (HardwareBuffer.isSupported(width, height, HardwareBuffer.RGBA_8888, 1, USAGE)) {
            repeat(BUFFERS) {
                val pixels = HardwareBuffer.create(width, height, HardwareBuffer.RGBA_8888, 1, USAGE)
                val picture = Bitmap.wrapHardwareBuffer(pixels, ColorSpace.get(ColorSpace.Named.SRGB))
                if (picture == null) pixels.close() else buffers.add(Buffer(pixels, picture))
            }
        }
        if (buffers.size < BUFFERS) usePlain()
    }

    private fun usePlain() {
        for (buffer in buffers) buffer.pixels.close()
        buffers.clear()
        shown = null
        val picture = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        plain = picture to ByteBuffer.allocateDirect(width * height * 4)
    }

    /** Takes the newest frame, to be drawn from now on. */
    fun take() {
        if (buffers.isNotEmpty()) {
            val buffer = buffers[next]
            next = (next + 1) % buffers.size
            if (sized(GlobeNative.frame(handle, buffer.pixels))) {
                shown = buffer.picture
                return
            }
            if (shown != null) return
            usePlain()
        }
        val (picture, pixels) = plain ?: return
        if (sized(GlobeNative.frameInto(handle, pixels, width, height))) {
            pixels.rewind()
            picture.copyPixelsFromBuffer(pixels)
            shown = picture
        }
    }

    private fun sized(answer: Int): Boolean {
        if (answer == 0) return false
        part.set(0, 0, answer ushr 16, answer and 0xffff)
        return true
    }

    /** The frame over the whole [view]; a moving one has fewer pixels and is stretched. */
    fun draw(canvas: Canvas, view: Rect) {
        val picture = shown ?: return canvas.drawColor(Color.BLACK)
        canvas.drawBitmap(picture, part, view, paint)
    }

    fun close() {
        shown = null
        for (buffer in buffers) buffer.pixels.close()
        buffers.clear()
        plain = null
    }

    private companion object {
        const val BUFFERS = 3
        const val USAGE = HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE or HardwareBuffer.USAGE_CPU_WRITE_OFTEN
    }
}
