package app.docsy

import android.app.Activity
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.Bundle
import android.view.Gravity
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.widget.*

class ViewerActivity : Activity() {
    private var pdf: PdfRenderer? = null
    private var viewing = false
    private var pages: ListView? = null
    private var current: Uri? = null
    private var editor: Class<*>? = null
    private var zoom = 1f

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val uri = intent.data
        if (uri != null) show(uri) else home()
        Brand.refresh(this)
        Brand.welcome(this)
    }

    private fun button(label: String, color: Int, action: () -> Unit) = Button(this).apply {
        text = label
        Ui.style(this, color)
        setPadding(Ui.dp(context, 20), 0, Ui.dp(context, 20), 0)
        setOnClickListener { action() }
    }

    private fun home() {
        viewing = false
        editor = null
        invalidateOptionsMenu()
        setContentView(Home.build(this) { show(it) })
    }

    // Recent files and folders may have changed while another screen was open.
    override fun onResume() {
        super.onResume()
        if (!viewing) home()
    }

    fun pick() {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addFlags(Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
        i.putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("application/pdf",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"))
        startActivityForResult(i, 1)
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        data?.data?.let { show(it) }
    }

    // Back closes the document first. A file opened from another app returns there.
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (viewing && intent.data == null) home() else super.onBackPressed()
    }

    private fun show(uri: Uri) {
        viewing = true
        current = uri
        editor = null
        pages = null
        zoom = 1f
        if (uri.path?.startsWith(cacheDir.path) != true) Recent.add(this, uri)
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setBackgroundColor(Ui.BG) }
        try {
            val path = uri.path?.lowercase() ?: ""
            if (path.endsWith(".txt") || path.endsWith(".md") || contentResolver.getType(uri)?.startsWith("text/") == true) {
                root.addView(ScrollView(this).apply {
                    addView(TextView(context).apply {
                        text = contentResolver.openInputStream(uri)!!.bufferedReader().use { it.readText().take(500_000) }
                        setTextColor(Color.WHITE); setTextIsSelectable(true); setPadding(32, 32, 32, 32)
                    })
                }, LinearLayout.LayoutParams(-1, 0, 1f))
            } else if (path.endsWith(".docx") || contentResolver.getType(uri)?.contains("wordprocessingml") == true) {
                root.addView(WordView.create(this, uri), LinearLayout.LayoutParams(-1, 0, 1f))
                editor = DocxEditActivity::class.java
            } else {
                pdf?.close()
                pdf = PdfRenderer(contentResolver.openFileDescriptor(uri, "r")!!)
                val list = ListView(this).also { pages = it }.apply {
                    adapter = Pages()
                    divider = android.graphics.drawable.ColorDrawable(Ui.BG)
                    dividerHeight = Ui.dp(context, 8)
                    isFastScrollEnabled = true
                }
                root.addView(ZoomPane(this, list) { zoom = it; (list.adapter as BaseAdapter).notifyDataSetChanged() },
                    LinearLayout.LayoutParams(-1, 0, 1f))
                editor = EditorActivity::class.java
            }
        } catch (e: SecurityException) {
            PdfTools.unlock(this, uri) { show(it) }
            root.addView(TextView(this).apply { text = "This PDF is locked"; setTextColor(Color.WHITE); setPadding(48, 48, 48, 48) })
        } catch (e: Exception) {
            root.addView(TextView(this).apply { text = "Cannot open: ${e.message}"; setPadding(48, 48, 48, 48) })
        }
        setContentView(root)
        invalidateOptionsMenu()
    }

    override fun onCreateOptionsMenu(menu: Menu): Boolean {
        if (editor != null) {
            menu.add(0, 3, 0, "Edit").setIcon(R.drawable.ic_edit).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS)
        }
        if (pages != null) {
            menu.add(0, 4, 0, "Search")
            menu.add(0, 5, 0, "Copy page text")
        }
        menu.add(0, 1, 0, "Feedback")
        menu.add(0, 2, 1, "About")
        return true
    }

    override fun onOptionsItemSelected(item: MenuItem): Boolean {
        when (item.itemId) {
            1 -> Brand.feedback(this)
            2 -> Brand.about(this)
            4 -> PdfTools.search(this, current!!) { pages?.setSelection(it) }
            5 -> PdfTools.copy(this, current!!, pages?.firstVisiblePosition ?: 0)
            else -> editor?.let { startActivity(Intent(this, it).setData(current).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)) }
        }
        return true
    }

    // Only visible pages are rendered.
    private inner class Pages : BaseAdapter() {
        override fun getCount() = pdf!!.pageCount
        override fun getItem(i: Int) = i
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, old: View?, parent: ViewGroup): View {
            val view = old as? ImageView ?: ImageView(parent.context).apply { adjustViewBounds = true }
            pdf!!.openPage(i).use { page ->
                val w = (resources.displayMetrics.widthPixels * zoom).toInt()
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
        if (isFinishing) java.io.File(cacheDir, "unlocked.pdf").delete()
        super.onDestroy()
    }
}
