package app.docsy

import android.app.AlertDialog
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.view.Gravity
import android.view.View
import android.widget.*
import org.json.JSONObject

/** Home screen: recent files, documents by type, then Docsy folders. */
object Home {
    fun build(a: ViewerActivity, open: (Uri) -> Unit): View {
        val m = Ui.dp(a, 16)
        val page = LinearLayout(a).apply { orientation = LinearLayout.VERTICAL; setPadding(m, m, m, m) }

        fun text(value: String, size: Float, color: Int = Color.WHITE) = TextView(a).apply {
            text = value; textSize = size; setTextColor(color); gravity = Gravity.START
        }
        fun library(vararg extra: Pair<String, Any>) {
            val i = Intent(a, LibraryActivity::class.java)
            for ((key, value) in extra) if (value is Boolean) i.putExtra(key, value) else i.putExtra(key, value.toString())
            a.startActivity(i)
        }
        fun heading(title: String, seeAll: (() -> Unit)?) {
            val row = LinearLayout(a).apply { gravity = Gravity.CENTER_VERTICAL; setPadding(0, m, 0, m / 2) }
            row.addView(text(title, 18f), LinearLayout.LayoutParams(0, -2, 1f))
            if (seeAll != null) row.addView(text("See all", 14f, 0xFF8FA6FF.toInt()).apply {
                setPadding(m, m / 2, 0, m / 2)
                setOnClickListener { seeAll() }
            })
            page.addView(row)
        }
        fun card(label: String, height: Int, picture: Bitmap?, tap: () -> Unit) = LinearLayout(a).apply {
            orientation = LinearLayout.VERTICAL
            background = android.graphics.drawable.GradientDrawable().apply { setColor(Ui.CARD); cornerRadius = Ui.dp(a, 14).toFloat() }
            setPadding(m / 2, m / 2, m / 2, m / 2)
            if (picture != null) addView(ImageView(a).apply { setImageBitmap(picture); scaleType = ImageView.ScaleType.CENTER_CROP },
                LinearLayout.LayoutParams(-1, 0, 1f))
            addView(text(label, 14f).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.MIDDLE; setPadding(0, m / 4, 0, 0) })
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = Ui.dp(a, height)
            setOnClickListener { tap() }
        }
        /** Two equal columns; every card has the same size. */
        fun grid(cards: List<View>, height: Int) {
            for (pair in cards.chunked(2)) {
                val row = LinearLayout(a)
                for (i in 0..1) row.addView(pair.getOrNull(i) ?: View(a),
                    LinearLayout.LayoutParams(0, Ui.dp(a, height), 1f).apply { setMargins(m / 4, m / 4, m / 4, m / 4) })
                page.addView(row)
            }
        }

        val top = LinearLayout(a).apply { gravity = Gravity.CENTER_VERTICAL }
        top.addView(text("Docsy", 26f), LinearLayout.LayoutParams(0, -2, 1f))
        // A small pill that does not compete with the main button.
        top.addView(Button(a).apply {
            text = "\u2665 Support"
            Ui.style(this, Ui.ACCENT)
            textSize = 12f
            minHeight = 0; minimumHeight = 0; minWidth = 0; minimumWidth = 0
            setPadding(Ui.dp(a, 12), 0, Ui.dp(a, 12), 0)
            setOnClickListener { Brand.open(a, Brand.supportUrl(a)) }
        }, LinearLayout.LayoutParams(-2, Ui.dp(a, 32)))
        page.addView(top)
        page.addView(Button(a).apply {
            text = "Open a document"
            Ui.style(this, Ui.ACCENT)
            setOnClickListener { a.pick() }
        }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = m })

        val recent = Recent.list(a)
        heading("Recent files", if (recent.isNotEmpty()) ({ library("tab" to "Recent") }) else null)
        if (recent.isEmpty()) page.addView(text("Files you open will show here", 14f, Color.LTGRAY))
        // Swipe sideways through the latest files.
        val strip = LinearLayout(a)
        for ((name, uri) in recent.take(10)) {
            strip.addView(card(name, 150, thumbnail(a, name, uri)) { open(uri) },
                LinearLayout.LayoutParams(Ui.dp(a, 112), Ui.dp(a, 150)).apply { marginEnd = m / 2 })
        }
        page.addView(HorizontalScrollView(a).apply { isHorizontalScrollBarEnabled = false; addView(strip) })

        heading("Documents", null)
        page.addView(card("Documents on this device", 64, null) { library("tab" to "All") },
            LinearLayout.LayoutParams(-1, Ui.dp(a, 64)))

        val folders = JSONObject(a.getSharedPreferences("library", 0).getString("folders", "{}")!!)
        val names = folders.keys().asSequence().toList().sorted()
        heading("Folders", if (names.size > 4) ({ library("tab" to "Folders") }) else null)
        grid(names.take(4).map { name ->
            card("$name  (${folders.getJSONArray(name).length()})", 72, null) { library("tab" to "Folders", "folder" to name) }
        }, 72)
        page.addView(Button(a).apply {
            text = "+ Add new folder"
            Ui.style(this)
            setOnClickListener { library("tab" to "Folders", "create" to true) }
        }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = m / 2 })

        return ScrollView(a).apply { setBackgroundColor(Ui.BG); isFillViewport = true; addView(page) }
    }

    /** First page of a PDF; other types have no picture. */
    fun thumbnail(a: android.app.Activity, name: String, uri: Uri): Bitmap {
        val w = Ui.dp(a, 112)
        val bitmap = Bitmap.createBitmap(w, w, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(Color.WHITE)
        try {
            if (name.lowercase().endsWith(".pdf")) {
                PdfRenderer(a.contentResolver.openFileDescriptor(uri, "r")!!).use { r ->
                    r.openPage(0).use { p ->
                        val matrix = android.graphics.Matrix().apply { setScale(w.toFloat() / p.width, w.toFloat() / p.width) }
                        p.render(bitmap, null, matrix, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                    }
                }
                return bitmap
            }
        } catch (e: Exception) {
            // Fall back to the type label.
        }
        val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
            color = Ui.ACCENT; textSize = w / 5f; textAlign = android.graphics.Paint.Align.CENTER
        }
        android.graphics.Canvas(bitmap).drawText(name.substringAfterLast('.').uppercase(), w / 2f, w / 2f, paint)
        return bitmap
    }
}
