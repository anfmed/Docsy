package app.docsy

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.view.View
import android.view.ViewGroup
import android.widget.*
import org.json.JSONArray
import org.json.JSONObject

/** Documents in folders the user chose, and the user's own Docsy folders. Folders hold links; files never move. */
class LibraryActivity : Activity() {
    private class Doc(val name: String, val uri: Uri, val modified: Long = 0)

    private val kinds = linkedMapOf("All" to listOf("pdf", "docx", "txt", "md"), "PDF" to listOf("pdf"),
        "Word" to listOf("docx"), "Text" to listOf("txt", "md"))
    private var files = listOf<Doc>()
    private var scanning = false
    private var tab = "All"
    private var folder: String? = null

    private fun store() = getSharedPreferences("library", MODE_PRIVATE)
    private fun folders() = JSONObject(store().getString("folders", "{}")!!)
    private fun save(all: JSONObject) = store().edit().putString("folders", all.toString()).apply()
    private fun links(name: String): List<String> {
        val list = folders().optJSONArray(name) ?: return emptyList()
        return List(list.length()) { list.getString(it) }
    }
    private fun setLinks(name: String, list: List<String>) = save(folders().put(name, JSONArray(list.distinct())))

    private fun sources() = contentResolver.persistedUriPermissions.map { it.uri }.filter { DocumentsContract.isTreeUri(it) }

    private fun choose() = startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), 1)

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val tree = data?.data ?: return
        contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        draw()
        scan()
    }

    private var fromHome = false

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        tab = intent.getStringExtra("tab") ?: "All"
        folder = intent.getStringExtra("folder")
        fromHome = folder != null
        if (intent.getBooleanExtra("create", false) && state == null) create()
    }

    override fun onResume() {
        super.onResume()
        draw()
        scan()
    }

    private fun scan() {
        if (scanning) return
        scanning = true
        val trees = sources()
        Thread {
            val found = ArrayList<Doc>()
            val wanted = kinds.getValue("All")
            val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME,
                Document.COLUMN_MIME_TYPE, Document.COLUMN_LAST_MODIFIED)
            for (tree in trees) {
                val queue = ArrayDeque<String>()
                queue.add(DocumentsContract.getTreeDocumentId(tree))
                var visited = 0
                while (queue.isNotEmpty() && visited++ < 2000 && found.size < 5000) {
                    val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, queue.removeFirst())
                    try {
                        contentResolver.query(children, columns, null, null, null)?.use { c ->
                            while (c.moveToNext()) {
                                val id = c.getString(0)
                                val name = c.getString(1) ?: continue
                                if (name.startsWith(".")) continue
                                if (c.getString(2) == Document.MIME_TYPE_DIR) queue.add(id)
                                else if (name.substringAfterLast('.', "").lowercase() in wanted) {
                                    found.add(Doc(name, DocumentsContract.buildDocumentUriUsingTree(tree, id), c.getLong(3)))
                                }
                            }
                        }
                    } catch (e: Exception) {
                        // A folder that was removed or cannot be read is skipped.
                    }
                }
            }
            val sorted = found.distinctBy { it.uri }.sortedByDescending { it.modified }
            runOnUiThread { files = sorted; scanning = false; draw() }
        }.start()
    }

    private fun open(uri: Uri) {
        startActivity(Intent(this, ViewerActivity::class.java).setData(uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    }

    private fun draw() {
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setBackgroundColor(Ui.BG) }
        val pad = Ui.dp(this, 12)
        root.setPadding(pad, pad, pad, pad)
        val inside = folder
        title = inside ?: "My documents"
        if (sources().isEmpty() && inside == null && tab != "Folders") {
            note(root, "Choose a folder, such as Documents. Docsy lists what is inside it. Nothing is uploaded.")
            Ui.action(root, "Choose folder", Ui.ACCENT) { choose() }
                    } else if (inside == null) {
            val tabs = LinearLayout(this)
            for (name in if (tab == "Folders") emptySet() else kinds.keys) {
                tabs.addView(Button(this).apply {
                    text = name
                    Ui.style(this, if (name == tab) Ui.ACCENT else Ui.CARD)
                    setOnClickListener { tab = name; draw() }
                }, LinearLayout.LayoutParams(0, Ui.dp(this, 48), 1f).apply { setMargins(4, 0, 4, pad) })
            }
            root.addView(tabs)
            if (tab == "Folders") {
                Ui.action(root, "+ New folder", Ui.ACCENT) { create() }
                val names = folders().keys().asSequence().toList().sorted()
                show(root, names.map { "$it  (${links(it).size})" }, { folder = names[it]; draw() }, { remove(names[it]) })
            } else {
                Ui.action(root, "+ Add device folder", Ui.CARD) { choose() }
                val shown = files.filter { it.name.substringAfterLast('.').lowercase() in kinds.getValue(tab) }
                if (shown.isEmpty()) note(root, if (scanning) "Searching..." else "No $tab files found")
                show(root, shown.map { it.name }, { open(shown[it].uri) }, null)
            }
        } else {
            Ui.action(root, "+ Add documents", Ui.ACCENT) { add(inside) }
            val list = links(inside)
            if (list.isEmpty()) note(root, "This folder is empty") else note(root, "Long press to remove from the folder")
            show(root, list.map { it.substringAfter('\t') },
                { open(Uri.parse(list[it].substringBefore('\t'))) },
                { i -> setLinks(inside, links(inside) - list[i]); draw() })
        }
        setContentView(root)
    }

    private fun note(root: LinearLayout, value: String) = root.addView(TextView(this).apply {
        text = value
        setTextColor(Color.LTGRAY)
        setPadding(8, 24, 8, 8)
    })

    private fun show(root: LinearLayout, names: List<String>, tap: (Int) -> Unit, hold: ((Int) -> Unit)?) {
        root.addView(ListView(this).apply {
            adapter = object : ArrayAdapter<String>(context, android.R.layout.simple_list_item_1, names) {
                override fun getView(position: Int, old: View?, parent: ViewGroup): View =
                    super.getView(position, old, parent).also { (it as TextView).setTextColor(Color.WHITE) }
            }
            setOnItemClickListener { _, _, i, _ -> tap(i) }
            if (hold != null) setOnItemLongClickListener { _, _, i, _ -> hold(i); true }
        }, LinearLayout.LayoutParams(-1, 0, 1f))
    }

    private fun create() {
        val name = EditText(this).apply { hint = "Folder name" }
        AlertDialog.Builder(this).setTitle("New folder").setView(name)
            .setPositiveButton("Create") { _, _ ->
                val value = name.text.toString().trim()
                if (value.isNotEmpty() && !folders().has(value)) setLinks(value, emptyList())
                draw()
            }
            .setNegativeButton("Cancel", null).show()
    }

    private fun remove(name: String) {
        AlertDialog.Builder(this).setTitle("Delete folder \"$name\"?").setMessage("Your files are not deleted.")
            .setPositiveButton("Delete") { _, _ -> save(folders().apply { remove(name) }); draw() }
            .setNegativeButton("Cancel", null).show()
    }

    private fun add(name: String) {
        val choices = files
        val picked = BooleanArray(choices.size)
        AlertDialog.Builder(this).setTitle("Add documents")
            .setMultiChoiceItems(choices.map { it.name }.toTypedArray(), picked) { _, i, on -> picked[i] = on }
            .setPositiveButton("Add") { _, _ ->
                setLinks(name, links(name) + choices.filterIndexed { i, _ -> picked[i] }.map { "${it.uri}\t${it.name}" })
                draw()
            }
            .setNegativeButton("Cancel", null).show()
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (folder != null && !fromHome) {
            folder = null
            draw()
        } else super.onBackPressed()
    }
}
