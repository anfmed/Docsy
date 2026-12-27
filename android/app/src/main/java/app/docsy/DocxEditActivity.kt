package app.docsy

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.widget.*
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/** Change the text of a DOCX while keeping its formatting. */
class DocxEditActivity : Activity() {
    private val pattern = Regex("(<w:t(?: [^>]*)?(?<!/)>)([^<]*)(</w:t>)")
    private val fields = ArrayList<EditText>()
    private var xml = ""

    private fun decode(s: String) = s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
    private fun encode(s: String) = s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        root.addView(Button(this).apply {
            text = "Save as"
            setOnClickListener {
                startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT)
                    .setType("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
                    .putExtra(Intent.EXTRA_TITLE, "edited.docx"), 1)
            }
        })
        try {
            ZipInputStream(contentResolver.openInputStream(intent.data!!)).use { zip ->
                while (true) {
                    val e = zip.nextEntry ?: break
                    if (e.name == "word/document.xml") xml = zip.readBytes().decodeToString()
                }
            }
            val all = pattern.findAll(xml).toList()
            for (m in all.take(600)) fields.add(EditText(this).apply { setText(decode(m.groupValues[2])); root.addView(this) })
            if (all.size > 600) root.addView(TextView(this).apply { text = "Only the first 600 pieces can be edited here" })
        } catch (e: Exception) {
            root.addView(TextView(this).apply { text = "Cannot edit: ${e.message}" })
        }
        setContentView(ScrollView(this).apply { setBackgroundColor(Ui.BG); addView(Ui.polish(root)) })
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val target = data?.data ?: return
        val message = try {
            var index = 0
            val changed = pattern.replace(xml) { m ->
                val field = fields.getOrNull(index++)
                if (field == null) m.value else m.groupValues[1] + encode(field.text.toString()) + m.groupValues[3]
            }
            require(target != intent.data) { "Save under a new name" }
            ZipInputStream(contentResolver.openInputStream(intent.data!!)).use { zip ->
                ZipOutputStream(contentResolver.openOutputStream(target)!!).use { out ->
                    while (true) {
                        val e = zip.nextEntry ?: break
                        out.putNextEntry(ZipEntry(e.name))
                        if (e.name == "word/document.xml") out.write(changed.toByteArray()) else zip.copyTo(out)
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
