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

    /** A rounded card dialog with a title and a scrolling body. */
    fun sheet(a: android.app.Activity, title: String, body: LinearLayout): android.app.Dialog {
        val p = dp(a, 22)
        body.setPadding(p, p, p, p)
        body.background = GradientDrawable().apply { setColor(CARD); cornerRadius = dp(a, 24).toFloat() }
        body.addView(TextView(a).apply { text = title; textSize = 22f; setTextColor(Color.WHITE); setPadding(0, 0, 0, dp(a, 8)) }, 0)
        return android.app.Dialog(a).apply {
            requestWindowFeature(android.view.Window.FEATURE_NO_TITLE)
            setContentView(ScrollView(a).apply { addView(body) })
            window?.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(0))
            show()
            window?.setLayout((a.resources.displayMetrics.widthPixels * 0.9).toInt(), -2)
        }
    }

    fun action(box: LinearLayout, label: String, color: Int, run: () -> Unit) = Button(box.context).also { b ->
        b.text = label
        style(b, color)
        b.setOnClickListener { run() }
        box.addView(b, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(box.context, 10) })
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
