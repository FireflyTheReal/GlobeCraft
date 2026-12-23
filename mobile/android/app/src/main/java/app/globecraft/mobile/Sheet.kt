package app.globecraft.mobile

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.animation.DecelerateInterpolator
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import kotlin.math.abs

/**
 * The bottom sheet: search results, layers, a place's details, passes, places and
 * settings, at three heights (a peek with its title, half the screen, nearly all of
 * it). Drag its top to move it, or its list as Google Maps' (up below the top
 * height raises it, down at the list's top lowers it); it settles at the nearest
 * height. Hidden when closed.
 */
@SuppressLint("ViewConstructor")
class Sheet(context: Context, private val onClosed: () -> Unit) : LinearLayout(context) {
    enum class Height { HIDDEN, PEEK, HALF, FULL }

    private val density = resources.displayMetrics.density
    val title = TextView(context)
    val content = LinearLayout(context)
    private val scroll = ScrollView(context)
    var height = Height.HIDDEN
        private set
    /** Space at the bottom the system's bars take, set by the window insets. */
    var bottomInset = 0
        set(value) {
            field = value
            content.setPadding(pad(), 0, pad(), pad() + value)
        }
    /** Called when the sheet opens, closes or settles at another height. */
    var onHeight: ((Height) -> Unit)? = null
    /** Called whenever the sheet moves: the timeline and buttons ride on its top. */
    var onMoved: ((Float) -> Unit)? = null
    private var animator: ValueAnimator? = null

    private fun dp(value: Float) = (value * density).toInt()
    private fun pad() = dp(16f)

    init {
        orientation = VERTICAL
        background = GradientDrawable().apply {
            setColor(Color.rgb(28, 28, 32))
            val r = 20 * density
            cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
        }
        elevation = 12 * density
        isClickable = true // touches on the sheet stay off the globe
        val handle = View(context).apply {
            background = GradientDrawable().apply {
                setColor(Color.argb(120, 255, 255, 255)); cornerRadius = 3 * density
            }
            contentDescription = context.getString(R.string.sheet_handle)
        }
        addView(handle, LayoutParams(dp(36f), dp(5f)).apply {
            gravity = Gravity.CENTER_HORIZONTAL; topMargin = dp(8f); bottomMargin = dp(4f)
        })
        val header = FrameLayout(context)
        title.setTextColor(Color.WHITE)
        title.textSize = 18f
        title.setTypeface(title.typeface, android.graphics.Typeface.BOLD)
        header.addView(title, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.CENTER_VERTICAL or Gravity.START,
        ).apply { marginStart = pad() })
        val close = ImageButton(context).apply {
            setImageResource(R.drawable.ic_close)
            background = null
            contentDescription = context.getString(R.string.close)
            setOnClickListener { hide() }
        }
        header.addView(close, FrameLayout.LayoutParams(dp(48f), dp(48f), Gravity.END or Gravity.CENTER_VERTICAL))
        addView(header, LayoutParams(LayoutParams.MATCH_PARENT, dp(52f)))
        content.orientation = VERTICAL
        content.setPadding(pad(), 0, pad(), pad())
        scroll.addView(content)
        addView(scroll, LayoutParams(LayoutParams.MATCH_PARENT, 0, 1f))
        visibility = INVISIBLE
        // Dragging the handle or the title moves the sheet.
        val drag = DragListener()
        handle.setOnTouchListener(drag)
        header.setOnTouchListener(drag)
    }

    private fun parentHeight() = (parent as? View)?.height ?: 0

    /** The sheet's top (as `translationY` from the parent's top) at [h]. */
    private fun topAt(h: Height): Float {
        val full = parentHeight().toFloat()
        return when (h) {
            Height.HIDDEN -> full
            Height.PEEK -> full - dp(PEEK_DP) - bottomInset
            Height.HALF -> full * 0.5f
            Height.FULL -> full * 0.08f
        }
    }

    /** Opens with [heading] at [h], its content emptied for the caller to fill. */
    fun open(heading: String, h: Height = Height.HALF): LinearLayout {
        title.text = heading
        content.tag = null
        content.removeAllViews()
        scroll.scrollTo(0, 0)
        moveTo(h)
        return content
    }

    fun moveTo(h: Height) {
        if (parentHeight() == 0) {
            post { moveTo(h) }
            return
        }
        visibility = VISIBLE
        val wasOpen = height != Height.HIDDEN
        height = h
        onHeight?.invoke(h)
        animator?.cancel()
        val from = if (wasOpen) translationY else topAt(Height.HIDDEN)
        animator = ValueAnimator.ofFloat(from, topAt(h)).apply {
            duration = 220
            interpolator = DecelerateInterpolator()
            addUpdateListener { setTop(it.animatedValue as Float) }
            start()
        }
        if (h == Height.HIDDEN) postDelayed({ if (height == Height.HIDDEN) visibility = INVISIBLE }, 240)
    }

    fun hide() {
        if (height == Height.HIDDEN) return
        moveTo(Height.HIDDEN)
        onClosed()
    }

    private fun setTop(top: Float) {
        translationY = top
        // The sheet is as tall as the screen and slides down: keep its lower part,
        // which is off screen, out of the scrolling area so all content stays reachable.
        val offScreen = top.toInt().coerceAtLeast(0)
        if (scroll.paddingBottom != offScreen) scroll.setPadding(0, 0, 0, offScreen)
        onMoved?.invoke(top)
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        super.onLayout(changed, l, t, r, b)
        if (changed && animator?.isRunning != true) setTop(topAt(height))
    }

    // --- Dragging -----------------------------------------------------------------

    private var startY = 0f
    private var startTop = 0f
    /** The list's drag was taken over: it moves the sheet now. */
    private var draggingList = false
    /** Where a touch on the sheet began, and whether on the list. */
    private var inList = false
    private var listX = 0f
    private var listY = 0f
    private val slop = ViewConfiguration.get(context).scaledTouchSlop

    private fun dragStart(rawY: Float) {
        animator?.cancel(); startY = rawY; startTop = translationY
    }

    private fun dragTo(rawY: Float) =
        setTop((startTop + rawY - startY).coerceIn(topAt(Height.FULL), topAt(Height.HIDDEN)))

    /** Let go: settles at the nearest height; dragged well below the peek, closes. */
    private fun dragEnd() {
        val nearest = listOf(Height.PEEK, Height.HALF, Height.FULL).minBy { abs(topAt(it) - translationY) }
        if (translationY > topAt(Height.PEEK) + dp(40f)) hide() else moveTo(nearest)
    }

    private inner class DragListener : OnTouchListener {
        @SuppressLint("ClickableViewAccessibility")
        override fun onTouch(v: View, event: MotionEvent): Boolean {
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> dragStart(event.rawY)
                MotionEvent.ACTION_MOVE -> dragTo(event.rawY)
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    if (abs(event.rawY - startY) < dp(6f)) {
                        // A tap on the title cycles peek → half → full.
                        moveTo(when (height) { Height.PEEK -> Height.HALF; Height.HALF -> Height.FULL; else -> Height.HALF })
                    } else {
                        dragEnd()
                    }
                }
            }
            return true
        }
    }

    /**
     * A drag on the list that goes up while the sheet is below its top height, or down
     * while the list is at its top, moves the sheet instead of scrolling; sideways ones
     * (sliders) and taps stay with the list.
     */
    override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                // Only drags that start on the list: the handle and title drag themselves.
                draggingList = false
                inList = event.y >= scroll.top
                listX = event.rawX
                listY = event.rawY
            }
            MotionEvent.ACTION_MOVE -> {
                val dy = event.rawY - listY
                val dx = event.rawX - listX
                if (inList && !draggingList && abs(dy) > slop && abs(dy) > abs(dx) * 1.5f) {
                    val raise = dy < 0 && height != Height.FULL
                    val lower = dy > 0 && !scroll.canScrollVertically(-1)
                    if (raise || lower) {
                        draggingList = true
                        dragStart(event.rawY) // from here: no jump by the slop
                    }
                }
            }
        }
        return draggingList
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!draggingList) return super.onTouchEvent(event)
        when (event.actionMasked) {
            MotionEvent.ACTION_MOVE -> dragTo(event.rawY)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                draggingList = false
                dragEnd()
            }
        }
        return true
    }

    companion object {
        /** The peek shows the handle and the title. */
        const val PEEK_DP = 72f
    }
}
