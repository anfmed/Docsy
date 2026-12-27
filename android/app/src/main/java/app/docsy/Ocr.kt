package app.docsy

import android.app.Activity
import android.app.AlertDialog
import android.graphics.Bitmap
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import com.googlecode.tesseract.android.TessBaseAPI
import java.io.File
import java.net.URL

/** Offline text recognition. Language data is downloaded once, only after asking. */
object Ocr {
    private val languages = listOf("ben", "eng")
    private var busy = false

    fun run(a: Activity, page: Bitmap?) {
        if (page == null || busy) return
        val folder = File(a.filesDir, "tessdata")
        if (languages.all { File(folder, "$it.traineddata").exists() }) {
            recognise(a, page)
            return
        }
        AlertDialog.Builder(a).setTitle("Download OCR data?")
            .setMessage("Bangla and English data is downloaded once from github.com. After that OCR works offline.")
            .setPositiveButton("Download") { _, _ -> recognise(a, page) }
            .setNegativeButton("Cancel", null).show()
    }

    private fun recognise(a: Activity, page: Bitmap) {
        busy = true
        Toast.makeText(a, "Reading text...", Toast.LENGTH_LONG).show()
        Thread {
            val result = try {
                val folder = File(a.filesDir, "tessdata").apply { mkdirs() }
                for (language in languages) {
                    val file = File(folder, "$language.traineddata")
                    if (file.exists()) continue
                    val part = File(folder, "$language.part")
                    URL("https://github.com/tesseract-ocr/tessdata_fast/raw/main/$language.traineddata")
                        .openStream().use { input -> part.outputStream().use { input.copyTo(it) } }
                    part.renameTo(file)
                }
                val tess = TessBaseAPI()
                try {
                    check(tess.init(a.filesDir.absolutePath, "ben+eng")) { "OCR data is damaged" }
                    tess.setImage(page)
                    tess.getUTF8Text() ?: ""
                } finally {
                    tess.recycle()
                }
            } catch (e: Exception) {
                "Failed: ${e.message}"
            }
            a.runOnUiThread {
                busy = false
                if (!a.isFinishing) {
                    val view = TextView(a).apply { text = result; setTextIsSelectable(true); setPadding(48, 24, 48, 24) }
                    AlertDialog.Builder(a).setTitle("Recognised text")
                        .setView(ScrollView(a).apply { addView(view) })
                        .setPositiveButton("Close", null).show()
                }
            }
        }.start()
    }
}
