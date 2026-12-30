package app.docsy

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import android.text.InputType
import android.widget.EditText
import android.widget.Toast
import com.tom_roush.pdfbox.android.PDFBoxResourceLoader
import com.tom_roush.pdfbox.pdmodel.PDDocument
import com.tom_roush.pdfbox.text.PDFTextStripper
import java.io.File

/** Locked files, search and text copy for the PDF viewer. */
object PdfTools {
    private fun toast(a: Activity, message: String) = Toast.makeText(a, message, Toast.LENGTH_LONG).show()

    private fun <T> load(a: Activity, uri: Uri, password: String = "", work: (PDDocument) -> T): T {
        PDFBoxResourceLoader.init(a.applicationContext)
        return a.contentResolver.openInputStream(uri)!!.use { PDDocument.load(it, password) }.use(work)
    }

    private fun page(d: PDDocument, i: Int) = PDFTextStripper().apply { startPage = i + 1; endPage = i + 1 }.getText(d)

    private fun background(a: Activity, work: () -> String?, done: (String?) -> Unit) = Thread {
        val result = try { work() } catch (e: Exception) { a.runOnUiThread { toast(a, "Failed: ${e.message}") }; return@Thread }
        a.runOnUiThread { if (!a.isFinishing) done(result) }
    }.start()

    /** Ask for the password and open an unlocked temporary copy. */
    fun unlock(a: Activity, uri: Uri, open: (Uri) -> Unit) {
        val input = EditText(a).apply { inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD }
        AlertDialog.Builder(a).setTitle("Password").setView(input).setNegativeButton("Cancel", null)
            .setPositiveButton("Open") { _, _ ->
                val secret = input.text.toString()
                background(a, {
                    val copy = File(a.cacheDir, "unlocked.pdf")
                    load(a, uri, secret) { d ->
                        d.isAllSecurityToBeRemoved = true
                        d.save(copy)
                    }
                    Uri.fromFile(copy).toString()
                }) { open(Uri.parse(it)) }
            }.show()
    }

    fun search(a: Activity, uri: Uri, go: (Int) -> Unit) {
        val input = EditText(a).apply { hint = "Text to find" }
        AlertDialog.Builder(a).setTitle("Search").setView(input).setNegativeButton("Cancel", null)
            .setPositiveButton("Find") { _, _ ->
                val query = input.text.toString()
                if (query.isNotEmpty()) background(a, {
                    load(a, uri) { d -> (0 until d.numberOfPages).filter { page(d, it).contains(query, true) }.joinToString(",") }
                }) { found ->
                    val hits = found.orEmpty().split(',').mapNotNull { it.toIntOrNull() }
                    if (hits.isEmpty()) toast(a, "Not found")
                    else AlertDialog.Builder(a).setTitle("Found on")
                        .setItems(hits.map { "Page ${it + 1}" }.toTypedArray()) { _, i -> go(hits[i]) }.show()
                }
            }.show()
    }

    fun copy(a: Activity, uri: Uri, index: Int) = background(a, { load(a, uri) { page(it, index) } }) { text ->
        if (text.isNullOrBlank()) toast(a, "No text on page ${index + 1}. Scanned pages need OCR")
        else {
            val board = a.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            board.setPrimaryClip(ClipData.newPlainText("Page text", text.take(200_000)))
            toast(a, "Copied the text of page ${index + 1}")
        }
    }
}
