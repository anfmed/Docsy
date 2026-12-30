package app.docsy

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.text.InputType
import android.widget.*
import com.tom_roush.pdfbox.android.PDFBoxResourceLoader
import com.tom_roush.pdfbox.multipdf.PDFMergerUtility
import com.tom_roush.pdfbox.pdmodel.PDDocument
import com.tom_roush.pdfbox.pdmodel.PDPageContentStream
import com.tom_roush.pdfbox.pdmodel.font.PDType1Font
import com.tom_roush.pdfbox.util.Matrix
import com.tom_roush.pdfbox.pdmodel.encryption.AccessPermission
import com.tom_roush.pdfbox.pdmodel.encryption.StandardProtectionPolicy

class EditorActivity : Activity() {
    private var doc: PDDocument? = null
    private var wanted = listOf<Int>()
    private var strip: HorizontalScrollView? = null
    private var field: EditText? = null
    private var locked = false
    private val added = mutableListOf<PDDocument>()

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        PDFBoxResourceLoader.init(applicationContext)
        val status = TextView(this)
        val number = EditText(this).apply {
            hint = "Page number"
            inputType = InputType.TYPE_CLASS_NUMBER
        }
        field = number
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(status)
            addView(number)
            addView(thumbnails(number).also { strip = it })
        }
        try {
            doc = contentResolver.openInputStream(intent.data!!).use { PDDocument.load(it) }
            status.text = "${doc!!.numberOfPages} pages"
        } catch (e: Exception) {
            status.text = "Cannot edit: ${e.message}"
        }
        fun button(label: String, action: (PDDocument) -> Unit) =
            root.addView(Button(this).apply {
                text = label
                setOnClickListener { doc?.let { action(it); if (label == "Lock with password") locked = true; refresh() } }
            })
        fun index(d: PDDocument) = number.text.toString().toIntOrNull()?.minus(1)?.takeIf { it in 0 until d.numberOfPages }
        button("Rotate page") { d ->
            index(d)?.let {
                val page = d.getPage(it)
                page.rotation = (page.rotation + 90) % 360
                status.text = "Rotated page ${it + 1}"
            }
        }
        button("Delete page") { d ->
            val i = index(d)
            if (i != null && d.numberOfPages > 1) {
                d.removePage(i)
                status.text = "Deleted. ${d.numberOfPages} pages left"
            }
        }
        val password = EditText(this).apply {
            hint = "Password (optional)"
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
        }
        root.addView(password)
        button("Lock with password") { d ->
            val secret = password.text.toString()
            if (secret.isNotEmpty()) {
                val policy = StandardProtectionPolicy(secret, secret, AccessPermission())
                policy.encryptionKeyLength = 128
                policy.setPreferAES(true)
                d.protect(policy)
                status.text = "Will be locked when saved"
            }
        }
        button("Add another PDF") {
            startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf"), 3)
        }
        val mark = EditText(this).apply { hint = "Watermark text (English)" }
        root.addView(mark)
        button("Watermark all pages") { d ->
            val text = mark.text.toString()
            if (text.isNotBlank()) {
                status.text = try {
                    for (page in d.pages) {
                        val box = page.cropBox
                        PDPageContentStream(d, page, PDPageContentStream.AppendMode.APPEND, true, true).use {
                            it.beginText()
                            it.setFont(PDType1Font.HELVETICA, 48f)
                            it.setNonStrokingColor(190, 190, 190)
                            val shift = text.length * 48f * 0.3f * 0.707f
                            it.setTextMatrix(Matrix.getRotateInstance(Math.PI / 4,
                                box.lowerLeftX + box.width / 2 - shift, box.lowerLeftY + box.height / 2 - shift))
                            it.showText(text)
                            it.endText()
                        }
                    }
                    "Watermark added"
                } catch (e: Exception) {
                    "Cannot add: ${e.message}"
                }
            }
        }
        button("Highlight, sign, write on page") {
            startActivity(Intent(this, MarkupActivity::class.java)
                .setData(intent.data).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        }
        val range = EditText(this).apply { hint = "Pages to extract (1-3,5), or new position for a move" }
        root.addView(range)
        button("Move page to position") { d ->
            val from = index(d)
            val to = range.text.toString().toIntOrNull()?.minus(1)
            if (from != null && to != null && to in 0 until d.numberOfPages) {
                val page = d.getPage(from)
                // Keep settings the page may inherit before it leaves its place.
                page.resources = page.resources
                page.mediaBox = page.mediaBox
                page.cropBox = page.cropBox
                page.rotation = page.rotation
                d.removePage(from)
                if (to >= d.numberOfPages) d.addPage(page) else d.pages.insertBefore(page, d.getPage(to))
                status.text = "Moved page ${from + 1} to ${to + 1}"
            } else status.text = "Enter the page number above and the new position here"
        }
        button("Extract pages") { d ->
            wanted = range.text.toString().split(',').flatMap { part ->
                val ends = part.split('-').mapNotNull { it.trim().toIntOrNull() }
                if (ends.isEmpty()) emptyList() else (maxOf(1, ends.first())..minOf(d.numberOfPages, ends.last())).toList()
            }
            if (wanted.isEmpty()) status.text = "Type the pages, for example 1-3,5"
            else startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT)
                .setType("application/pdf").putExtra(Intent.EXTRA_TITLE, "pages.pdf"), 4)
        }
        button("Save as") {
            startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT)
                .setType("application/pdf").putExtra(Intent.EXTRA_TITLE, "edited.pdf"), 2)
        }
        setContentView(ScrollView(this).apply { setBackgroundColor(Ui.BG); addView(Ui.polish(root)) })
    }

    /** The document as it is now, or the opened file before any change. */
    private fun source(): android.os.ParcelFileDescriptor {
        val d = doc
        if (strip == null || d == null) return contentResolver.openFileDescriptor(intent.data!!, "r")!!
        val file = java.io.File(cacheDir, "preview.pdf")
        d.save(file)
        return android.os.ParcelFileDescriptor.open(file, android.os.ParcelFileDescriptor.MODE_READ_ONLY)
    }

    private fun refresh() {
        val old = strip ?: return
        val parent = old.parent as? android.view.ViewGroup ?: return
        // A locked document cannot be saved twice, so keep the last pictures then.
        if (locked || doc?.encryption?.let { true } == true) return
        val at = parent.indexOfChild(old)
        val new = thumbnails(field!!)
        parent.removeViewAt(at)
        parent.addView(new, at)
        strip = new
    }

    /** Tap a page picture to choose it. */
    private fun thumbnails(number: EditText): HorizontalScrollView {
        val row = LinearLayout(this)
        try {
            android.graphics.pdf.PdfRenderer(source()).use { r ->
                for (i in 0 until minOf(r.pageCount, 60)) {
                    r.openPage(i).use { page ->
                        val w = Ui.dp(this, 72)
                        val bmp = android.graphics.Bitmap.createBitmap(w, maxOf(1, w * page.height / page.width), android.graphics.Bitmap.Config.ARGB_8888)
                        bmp.eraseColor(android.graphics.Color.WHITE)
                        page.render(bmp, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        row.addView(ImageView(this).apply {
                            setImageBitmap(bmp)
                            setPadding(6, 6, 6, 6)
                            contentDescription = "Page ${i + 1}"
                            setOnClickListener { number.setText("${i + 1}") }
                        })
                    }
                }
            }
        } catch (e: Exception) {
            // The number box still works without pictures.
        }
        return HorizontalScrollView(this).apply { addView(row) }
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val uri = data?.data ?: return
        if (request == 3) {
            try {
                // The added file must stay open until saving, so it is closed with the screen.
                val other = contentResolver.openInputStream(uri).use { PDDocument.load(it) }
                added.add(other)
                PDFMergerUtility().appendDocument(doc!!, other)
                Toast.makeText(this, "Added. ${doc!!.numberOfPages} pages now", Toast.LENGTH_LONG).show()
                refresh()
            } catch (e: Exception) {
                Toast.makeText(this, "Cannot add: ${e.message}", Toast.LENGTH_LONG).show()
            }
            return
        }
        if (request == 4) {
            val message = try {
                PDDocument().use { part ->
                    wanted.forEach { part.importPage(doc!!.getPage(it - 1)) }
                    contentResolver.openOutputStream(uri)!!.use { part.save(it) }
                }
                "Saved ${wanted.size} pages"
            } catch (e: Exception) {
                "Extract failed: ${e.message}"
            }
            Toast.makeText(this, message, Toast.LENGTH_LONG).show()
            return
        }
        val message = try {
            contentResolver.openOutputStream(uri)!!.use { doc!!.save(it) }
            "Saved"
        } catch (e: Exception) {
            "Save failed: ${e.message}"
        }
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    }

    override fun onDestroy() {
        doc?.close()
        added.forEach { it.close() }
        super.onDestroy()
    }
}
