package app.patabahar

import android.app.Activity
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.*
import java.util.zip.ZipInputStream

class ViewerActivity : Activity() {
    private var pdf: PdfRenderer? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val uri = intent.data
        if (uri != null) show(uri) else pick()
    }

    private fun pick() {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
        startActivityForResult(i, 1)
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val uri = data?.data
        if (uri != null) show(uri) else finish()
    }

    private fun show(uri: Uri) {
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        try {
            if (contentResolver.getType(uri)?.contains("wordprocessingml") == true) {
                val text = TextView(this).apply {
                    text = docxText(uri)
                    textSize = 16f
                    setPadding(32, 32, 32, 32)
                    setTextIsSelectable(true)
                }
                root.addView(ScrollView(this).apply { addView(text) })
            } else {
                pdf?.close()
                pdf = PdfRenderer(contentResolver.openFileDescriptor(uri, "r")!!)
                root.addView(Button(this).apply {
                    text = "Edit"
                    setOnClickListener {
                        startActivity(Intent(this@ViewerActivity, EditorActivity::class.java)
                            .setData(uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
                        finish()
                    }
                })
                root.addView(ListView(this).apply { adapter = Pages() })
            }
        } catch (e: Exception) {
            root.addView(TextView(this).apply { text = "Cannot open: ${e.message}" })
        }
        setContentView(root)
    }

    private fun docxText(uri: Uri): String {
        ZipInputStream(contentResolver.openInputStream(uri)).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                if (entry.name == "word/document.xml") {
                    val xml = zip.readBytes().decodeToString().replace("</w:p>", "\n")
                    return xml.replace(Regex("<[^>]*>"), "").replace("&lt;", "<")
                        .replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
                }
            }
        }
        return ""
    }

    // Only visible pages are rendered.
    private inner class Pages : BaseAdapter() {
        override fun getCount() = pdf!!.pageCount
        override fun getItem(i: Int) = i
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, old: View?, parent: ViewGroup): View {
            val view = old as? ImageView ?: ImageView(parent.context).apply { adjustViewBounds = true }
            pdf!!.openPage(i).use { page ->
                val w = resources.displayMetrics.widthPixels
                val bmp = Bitmap.createBitmap(w, maxOf(1, w * page.height / page.width), Bitmap.Config.ARGB_8888)
                bmp.eraseColor(Color.WHITE)
                page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                view.setImageBitmap(bmp)
            }
            return view
        }
    }

    override fun onDestroy() {
        pdf?.close()
        super.onDestroy()
    }
}
