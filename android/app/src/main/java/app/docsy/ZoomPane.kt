package app.docsy

import android.content.Context
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.widget.HorizontalScrollView
import android.widget.ListView

/** Pinch to zoom a page list; pages are drawn again sharply after the pinch. */
class ZoomPane(c: Context, private val list: ListView, private val changed: (Float) -> Unit) : HorizontalScrollView(c) {
    private var zoom = 1f
    private var scale = 1f
    private val detector = ScaleGestureDetector(c, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(d: ScaleGestureDetector): Boolean {
            scale *= d.scaleFactor
            list.scaleX = scale.coerceIn(1f / zoom, 3f / zoom)
            list.scaleY = list.scaleX
            return true
        }

        override fun onScaleEnd(d: ScaleGestureDetector) {
            zoom = (zoom * scale).coerceIn(1f, 3f)
            scale = 1f
            list.scaleX = 1f
            list.scaleY = 1f
            holder.requestLayout()
            changed(zoom)
        }
    })

    // A horizontal scroller ignores a child's width, so the holder sets it itself.
    private val holder = object : android.widget.FrameLayout(c) {
        override fun onMeasure(widthSpec: Int, heightSpec: Int) {
            val wide = (resources.displayMetrics.widthPixels * zoom).toInt()
            super.onMeasure(MeasureSpec.makeMeasureSpec(wide, MeasureSpec.EXACTLY), heightSpec)
        }
    }

    init {
        holder.addView(list, -1, -1)
        addView(holder, -2, -1)
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        detector.onTouchEvent(event)
        // While two fingers are down, do not scroll.
        return if (event.pointerCount > 1) true else super.dispatchTouchEvent(event)
    }
}
