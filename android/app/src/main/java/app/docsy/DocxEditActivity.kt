package app.docsy

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.webkit.WebView
import android.widget.*
import org.json.JSONObject
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/** Edit DOCX text directly on the page; formatting is kept. */
class DocxEditActivity : Activity() {
    // Must match TEXT in page.js, so that the numbers refer to the same pieces.
    private val pattern = Regex("(<w:t(?: [^>]*)?(?:[^/>])?>)([^<]*)(</w:t>)")
    private var page: WebView? = null
    private var changes = JSONObject()

    private fun encode(s: String) = s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setBackgroundColor(Ui.BG) }
        try {
            val view = WordView.create(this, intent.data!!, true)
            page = view
            Ui.action(root, "Save as", Ui.ACCENT) {
                view.evaluateJavascript("collect()") { json ->
                    changes = JSONObject(json)
                    startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT)
                        .setType("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
                        .putExtra(Intent.EXTRA_TITLE, "edited.docx"), 1)
                }
            }
            root.addView(view, LinearLayout.LayoutParams(-1, 0, 1f))
        } catch (e: Exception) {
            root.addView(TextView(this).apply { text = "Cannot edit: ${e.message}" })
        }
        setContentView(root)
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val target = data?.data ?: return
        val message = try {
            require(target != intent.data) { "Save under a new name" }
            ZipInputStream(contentResolver.openInputStream(intent.data!!)).use { zip ->
                ZipOutputStream(contentResolver.openOutputStream(target)!!).use { out ->
                    while (true) {
                        val e = zip.nextEntry ?: break
                        out.putNextEntry(ZipEntry(e.name))
                        if (e.name == "word/document.xml") {
                            var i = 0
                            val changed = pattern.replace(zip.readBytes().decodeToString()) { m ->
                                val key = (i++).toString()
                                if (changes.has(key)) m.groupValues[1] + encode(changes.getString(key)) + m.groupValues[3] else m.value
                            }
                            out.write(changed.toByteArray())
                        } else zip.copyTo(out)
                        out.closeEntry()
                    }
                }
            }
            "Saved"
        } catch (e: Exception) {
            "Save failed: ${e.message}"
        }
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    }
}
