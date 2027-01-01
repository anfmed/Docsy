package app.docsy

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.OpenableColumns
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.*
import org.json.JSONArray
import org.json.JSONObject

/** Device documents, recent files and Docsy folders. Folders hold links; files never move. */
class LibraryActivity : Activity() {
    private class Doc(val name: String, val uri: Uri, val modified: Long = 0)

    private val kinds = linkedMapOf("All" to listOf("pdf", "docx", "txt", "md"), "PDF" to listOf("pdf"),
        "Word" to listOf("docx"), "Text" to listOf("txt", "md"))
    private var files = listOf<Doc>()
    private var scanning = false
    private var tab = "All"
    private var folder: String? = null
    private var fromHome = false
    private val pictures = HashMap<Uri, Bitmap>()

    private fun store() = getSharedPreferences("library", MODE_PRIVATE)
    private fun folders() = JSONObject(store().getString("folders", "{}")!!)
    private fun save(all: JSONObject) = store().edit().putString("folders", all.toString()).apply()
    private fun links(name: String): List<String> {
        val list = folders().optJSONArray(name) ?: return emptyList()
        return List(list.length()) { list.getString(it) }
    }
    private fun add(name: String, docs: List<Doc>) {
        val all = links(name) + docs.map { "${it.uri}\t${it.name.replace('\t', ' ')}" }
        save(folders().put(name, JSONArray(all.distinctBy { it.substringBefore('\t') })))
        draw()
    }

    private fun grid() = store().getBoolean("grid", false)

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

    private fun sources() = contentResolver.persistedUriPermissions.map { it.uri }.filter { DocumentsContract.isTreeUri(it) }

    /** Every supported file below one chosen folder. Runs off the UI thread. */
    private fun walk(tree: Uri): List<Doc> {
        val found = ArrayList<Doc>()
        val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE, Document.COLUMN_LAST_MODIFIED)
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
                        else if (name.substringAfterLast('.', "").lowercase() in kinds.getValue("All")) {
                            found.add(Doc(name, DocumentsContract.buildDocumentUriUsingTree(tree, id), c.getLong(3)))
                        }
                    }
                }
            } catch (e: Exception) {
                // A folder that was removed or cannot be read is skipped.
            }
        }
        return found
    }

    private fun scan() {
        if (scanning) return
        scanning = true
        val trees = sources()
        Thread {
            val found = trees.flatMap { walk(it) }.distinctBy { it.uri }.sortedByDescending { it.modified }
            runOnUiThread { files = found; scanning = false; draw() }
        }.start()
    }

    private fun draw() {
        val pad = Ui.dp(this, 12)
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Ui.BG)
            setPadding(pad, pad, pad, pad)
        }
        val inside = folder
        title = inside ?: when (tab) { "Recent" -> "Recent files"; "Folders" -> "Folders"; else -> "My documents" }
        if (inside == null && tab == "Folders") {
            Ui.action(root, "+ New folder", Ui.ACCENT) { create() }
            val names = folders().keys().asSequence().toList().sorted()
            val list = ListView(this)
            list.adapter = ArrayAdapter(this, android.R.layout.simple_list_item_1, names.map { "$it  (${links(it).size})" })
            list.setOnItemClickListener { _, _, i, _ -> folder = names[i]; draw() }
            list.setOnItemLongClickListener { _, _, i, _ -> remove(names[i]); true }
            root.addView(list, LinearLayout.LayoutParams(-1, 0, 1f))
        } else {
            if (inside != null) {
                Ui.action(root, "+ Add files or a folder", Ui.ACCENT) { addChoice() }
            } else if (tab != "Recent") {
                val tabs = LinearLayout(this)
                for (name in kinds.keys) {
                    tabs.addView(Button(this).apply {
                        text = name
                        Ui.style(this, if (name == tab) Ui.ACCENT else Ui.CARD)
                        setOnClickListener { tab = name; draw() }
                    }, LinearLayout.LayoutParams(0, Ui.dp(this, 44), 1f).apply { setMargins(4, 0, 4, 0) })
                }
                root.addView(tabs)
                Ui.action(root, "+ Add device folder", Ui.CARD) { startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), 1) }
            }
            Ui.action(root, if (grid()) "List view" else "Grid view", Ui.CARD) {
                store().edit().putBoolean("grid", !grid()).apply()
                draw()
            }
            val shown = when {
                inside != null -> links(inside).map { Doc(it.substringAfter('\t'), Uri.parse(it.substringBefore('\t'))) }
                tab == "Recent" -> Recent.list(this).map { Doc(it.first, it.second) }
                else -> files.filter { it.name.substringAfterLast('.').lowercase() in kinds.getValue(tab) }
            }
            if (shown.isEmpty()) root.addView(TextView(this).apply {
                text = if (scanning) "Searching..." else "Nothing here yet"
                setTextColor(Color.LTGRAY)
                setPadding(8, 32, 8, 8)
            })
            root.addView(documents(shown, inside), LinearLayout.LayoutParams(-1, 0, 1f))
        }
        setContentView(root)
    }

    /** One view for both layouts: a list is a grid with one column. */
    private fun documents(shown: List<Doc>, inside: String?) = GridView(this).apply {
        numColumns = if (grid()) 3 else 1
        verticalSpacing = Ui.dp(context, 8)
        horizontalSpacing = Ui.dp(context, 8)
        setPadding(0, Ui.dp(context, 8), 0, 0)
        adapter = object : BaseAdapter() {
            override fun getCount() = shown.size
            override fun getItem(i: Int) = shown[i]
            override fun getItemId(i: Int) = i.toLong()
            override fun getView(i: Int, old: View?, parent: ViewGroup): View {
                val doc = shown[i]
                val tall = grid()
                return LinearLayout(context).apply {
                    orientation = if (tall) LinearLayout.VERTICAL else LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    background = android.graphics.drawable.GradientDrawable().apply { setColor(Ui.CARD); cornerRadius = Ui.dp(context, 12).toFloat() }
                    val p = Ui.dp(context, 8)
                    setPadding(p, p, p, p)
                    addView(ImageView(context).apply {
                        scaleType = ImageView.ScaleType.CENTER_CROP
                        setImageBitmap(pictures.getOrPut(doc.uri) { Home.thumbnail(this@LibraryActivity, doc.name, doc.uri) })
                    }, LinearLayout.LayoutParams(if (tall) -1 else Ui.dp(context, 44), Ui.dp(context, if (tall) 120 else 56)))
                    addView(TextView(context).apply {
                        text = doc.name
                        setTextColor(Color.WHITE)
                        textSize = if (tall) 12f else 15f
                        maxLines = 2
                        setPadding(p, p / 2, 0, 0)
                    })
                }
            }
        }
        setOnItemClickListener { _, _, i, _ ->
            startActivity(Intent(this@LibraryActivity, ViewerActivity::class.java)
                .setData(shown[i].uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        }
        if (inside != null) setOnItemLongClickListener { _, _, i, _ ->
            val rest = links(inside).filterIndexed { n, _ -> n != i }
            AlertDialog.Builder(this@LibraryActivity).setTitle("Remove from folder?").setMessage("The file is not deleted.")
                .setPositiveButton("Remove") { _, _ -> save(folders().put(inside, JSONArray(rest))); draw() }
                .setNegativeButton("Cancel", null).show()
            true
        }
    }

    private fun addChoice() {
        AlertDialog.Builder(this).setTitle("Add to folder")
            .setItems(arrayOf("Files from the device", "A whole folder from the device", "From Documents on this device")) { _, which ->
                when (which) {
                    0 -> startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                        .setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), 2)
                    1 -> startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), 3)
                    else -> pickListed()
                }
            }.show()
    }

    private fun pickListed() {
        val name = folder ?: return
        val choices = files
        val picked = BooleanArray(choices.size)
        AlertDialog.Builder(this).setTitle("Add documents")
            .setMultiChoiceItems(choices.map { it.name }.toTypedArray(), picked) { _, i, on -> picked[i] = on }
            .setPositiveButton("Add") { _, _ -> add(name, choices.filterIndexed { i, _ -> picked[i] }) }
            .setNegativeButton("Cancel", null).show()
    }

    private fun nameOf(uri: Uri) = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    }

    private fun keep(uri: Uri) = try {
        contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        true
    } catch (e: SecurityException) {
        false
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (result != RESULT_OK || data == null) return
        val name = folder
        if (request == 2 && name != null) {
            val clip = data.clipData
            val uris = if (clip != null) List(clip.itemCount) { clip.getItemAt(it).uri } else listOfNotNull(data.data)
            val docs = uris.filter { keep(it) }.mapNotNull { uri -> nameOf(uri)?.let { Doc(it, uri) } }
                .filter { it.name.substringAfterLast('.').lowercase() in kinds.getValue("All") }
            add(name, docs)
            return
        }
        val tree = data.data ?: return
        if (!keep(tree)) return
        if (request == 3 && name != null) {
            Thread {
                val docs = walk(tree)
                runOnUiThread { add(name, docs); scan() }
            }.start()
        } else scan()
    }

    private fun create() {
        val name = EditText(this).apply { hint = "Folder name" }
        AlertDialog.Builder(this).setTitle("New folder").setView(name)
            .setPositiveButton("Create") { _, _ ->
                val value = name.text.toString().trim()
                if (value.isNotEmpty() && !folders().has(value)) save(folders().put(value, JSONArray()))
                draw()
            }
            .setNegativeButton("Cancel", null).show()
    }

    private fun remove(name: String) {
        AlertDialog.Builder(this).setTitle("Delete folder \"$name\"?").setMessage("Your files are not deleted.")
            .setPositiveButton("Delete") { _, _ -> save(folders().apply { remove(name) }); draw() }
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
