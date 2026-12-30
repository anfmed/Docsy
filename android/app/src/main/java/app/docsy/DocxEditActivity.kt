package app.docsy

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.webkit.WebView
import android.widget.*
import android.util.Base64
import android.net.Uri
import android.webkit.ValueCallback
import android.webkit.WebChromeClient

/** Edit DOCX text directly on the page; formatting is kept. */
class DocxEditActivity : Activity() {
    private var page: WebView? = null
    private var changes = ""

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setBackgroundColor(Ui.BG) }
        try {
            val view = WordView.create(this, intent.data!!, true)
            page = view
            view.webChromeClient = object : WebChromeClient() {
                override fun onShowFileChooser(v: WebView, callback: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
                    picking?.onReceiveValue(null)
                    picking = callback
                    startActivityForResult(params.createIntent(), 2)
                    return true
                }
            }
            Ui.action(root, "Save as", Ui.ACCENT) {
                view.evaluateJavascript("build()") { wait(view, 0) }
            }
            val bar = LinearLayout(this)
            for ((label, script) in listOf("B" to "format('b')", "I" to "format('i')", "U" to "format('u')", "+ Para" to "addParagraph()", "Table" to "addTable()", "Picture" to "addPicture()")) {
                bar.addView(Button(this).apply {
                    text = label
                    Ui.style(this)
                    isFocusable = false
                    setOnClickListener { view.evaluateJavascript(script, null) }
                }, LinearLayout.LayoutParams(0, -2, if (label.length > 1) 2f else 1f).apply { setMargins(4, 4, 4, 4) })
            }
            root.addView(bar)
            root.addView(view, LinearLayout.LayoutParams(-1, 0, 1f))
        } catch (e: Exception) {
            root.addView(TextView(this).apply { text = "Cannot edit: ${e.message}" })
        }
        setContentView(root)
    }

    private var picking: ValueCallback<Array<Uri>>? = null

    // The new file is built in the page; ask until it is ready.
    private fun wait(view: WebView, tries: Int) {
        view.evaluateJavascript("window.RESULT") { value ->
            if (value != "null") {
                changes = value.trim('"').replace("\\/", "/")
                startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT)
                    .setType("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
                    .putExtra(Intent.EXTRA_TITLE, "edited.docx"), 1)
            } else if (tries < 100) view.postDelayed({ wait(view, tries + 1) }, 200)
        }
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (request == 2) {
            picking?.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, data))
            picking = null
            return
        }
        val target = data?.data ?: return
        val message = try {
            require(target != intent.data) { "Save under a new name" }
            contentResolver.openOutputStream(target)!!.use { it.write(Base64.decode(changes, Base64.DEFAULT)) }
            "Saved"
        } catch (e: Exception) {
            "Save failed: ${e.message}"
        }
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    }
}
