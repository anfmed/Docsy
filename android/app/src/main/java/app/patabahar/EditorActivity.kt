package app.patabahar

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.text.InputType
import android.widget.*
import com.tom_roush.pdfbox.android.PDFBoxResourceLoader
import com.tom_roush.pdfbox.pdmodel.PDDocument

class EditorActivity : Activity() {
    private var doc: PDDocument? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        PDFBoxResourceLoader.init(applicationContext)
        val status = TextView(this)
        val number = EditText(this).apply {
            hint = "Page number"
            inputType = InputType.TYPE_CLASS_NUMBER
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(status)
            addView(number)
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
                setOnClickListener { doc?.let(action) }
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
        button("Save as") {
            startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT)
                .setType("application/pdf").putExtra(Intent.EXTRA_TITLE, "edited.pdf"), 2)
        }
        setContentView(root)
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val uri = data?.data ?: return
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
        super.onDestroy()
    }
}
