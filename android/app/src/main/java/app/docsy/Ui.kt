package app.docsy

import android.content.Context
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.View
import android.view.ViewGroup
import android.widget.*

/** One look for every screen. */
object Ui {
    const val BG = 0xFF15171C.toInt()
    const val CARD = 0xFF232730.toInt()
    const val ACCENT = 0xFF4F6EF7.toInt()

    fun dp(c: Context, v: Int) = (v * c.resources.displayMetrics.density).toInt()

    fun style(b: Button, color: Int = CARD) {
        b.background = GradientDrawable().apply { setColor(color); cornerRadius = dp(b.context, 12).toFloat() }
        b.isAllCaps = false
        b.textSize = 15f
        b.setTextColor(Color.WHITE)
        b.stateListAnimator = null
        b.minHeight = dp(b.context, 48)
    }

    fun polish(view: View): View {
        if (view is Button && view !is CompoundButton) style(view)
        if (view is LinearLayout && view.orientation == LinearLayout.VERTICAL) {
            val p = dp(view.context, 16)
            view.setPadding(p, p, p, p)
            view.showDividers = LinearLayout.SHOW_DIVIDER_MIDDLE
            view.dividerDrawable = GradientDrawable().apply { setSize(0, dp(view.context, 10)); setColor(0) }
        }
        if (view is ViewGroup) for (i in 0 until view.childCount) polish(view.getChildAt(i))
        return view
    }
}
