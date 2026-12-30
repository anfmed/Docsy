package app.docsy

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.*
import android.graphics.pdf.PdfRenderer
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.view.MotionEvent
import android.view.View
import android.widget.*
import com.tom_roush.pdfbox.android.PDFBoxResourceLoader
import com.tom_roush.pdfbox.pdmodel.PDDocument
import com.tom_roush.pdfbox.pdmodel.PDPageContentStream
import com.tom_roush.pdfbox.pdmodel.graphics.image.LosslessFactory
import com.tom_roush.pdfbox.pdmodel.graphics.state.PDExtendedGraphicsState
import com.tom_roush.pdfbox.util.Matrix
import java.io.File

class MarkupActivity : Activity() {
    private lateinit var doc: PDDocument
    private lateinit var work: File
    private lateinit var canvas: PageView
    private var page = 0
    private var tool = 0

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        PDFBoxResourceLoader.init(applicationContext)
        work = File(cacheDir, "markup.pdf")
        val text = EditText(this).apply { hint = "Text to write" }
        canvas = PageView(this) { points -> apply(points, text.text.toString()) }
        val tools = Spinner(this).apply {
            adapter = ArrayAdapter(this@MarkupActivity, android.R.layout.simple_spinner_dropdown_item,
                arrayOf("Highlight", "Draw / Sign", "Write text", "Erase and rewrite (drag a box)", "Redact (drag a box)"))
            onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                override fun onItemSelected(p: AdapterView<*>?, v: View?, i: Int, id: Long) { tool = i }
                override fun onNothingSelected(p: AdapterView<*>?) {}
            }
        }
        val bar = LinearLayout(this)
        fun button(label: String, action: () -> Unit) = bar.addView(Button(this).apply {
            this.text = label
            setOnClickListener { action() }
        }, LinearLayout.LayoutParams(0, -2, 1f))
        button("Previous") { if (page > 0) { page--; render() } }
        button("Next") { if (page < doc.numberOfPages - 1) { page++; render() } }
        button("OCR") { Ocr.run(this, canvas.bitmap) }
        button("Save as") {
            startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT)
                .setType("application/pdf").putExtra(Intent.EXTRA_TITLE, "marked.pdf"), 1)
        }
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        listOf(bar, tools, text).forEach { root.addView(it) }
        root.addView(canvas, LinearLayout.LayoutParams(-1, 0, 1f))
        try {
            doc = contentResolver.openInputStream(intent.data!!).use { PDDocument.load(it) }
            doc.save(work)
            setContentView(Ui.polish(root).apply { setBackgroundColor(Ui.BG) })
            render()
        } catch (e: Exception) {
            Toast.makeText(this, "Cannot edit: ${e.message}", Toast.LENGTH_LONG).show()
            finish()
        }
    }

    private fun render() {
        ParcelFileDescriptor.open(work, ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
            PdfRenderer(fd).use { r ->
                r.openPage(page).use { p ->
                    val w = resources.displayMetrics.widthPixels
                    val bmp = Bitmap.createBitmap(w, maxOf(1, w * p.height / p.width), Bitmap.Config.ARGB_8888)
                    bmp.eraseColor(Color.WHITE)
                    p.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                    canvas.show(bmp)
                }
            }
        }
    }

    private fun apply(points: List<PointF>, text: String) {
        val bitmap = canvas.bitmap ?: return
        try {
            val target = doc.getPage(page)
            val box = target.cropBox
            val turn = ((target.rotation % 360) + 360) % 360
            val shownWidth = if (turn % 180 == 0) box.width else box.height
            val scale = shownWidth / bitmap.width
            // Screen point to PDF point, allowing for page rotation.
            fun map(p: PointF): PointF {
                val u = p.x * scale
                val v = p.y * scale
                return when (turn) {
                    90 -> PointF(box.lowerLeftX + v, box.lowerLeftY + u)
                    180 -> PointF(box.upperRightX - u, box.lowerLeftY + v)
                    270 -> PointF(box.upperRightX - v, box.upperRightY - u)
                    else -> PointF(box.lowerLeftX + u, box.upperRightY - v)
                }
            }
            if (tool == 4) {
                redact(points.first(), points.last(), bitmap.width)
                return
            }
            PDPageContentStream(doc, target, PDPageContentStream.AppendMode.APPEND, true, true).use { out ->
                val a = map(points.first())
                val b = map(points.last())
                when (tool) {
                    0 -> {
                        val state = PDExtendedGraphicsState()
                        state.setNonStrokingAlphaConstant(0.35f)
                        out.setGraphicsStateParameters(state)
                        out.setNonStrokingColor(255, 230, 0)
                        out.addRect(minOf(a.x, b.x), minOf(a.y, b.y), Math.abs(a.x - b.x), Math.abs(a.y - b.y))
                        out.fill()
                    }
                    1 -> {
                        out.setStrokingColor(13, 26, 115)
                        out.setLineWidth(1.8f)
                        out.moveTo(a.x, a.y)
                        points.drop(1).forEach { val q = map(it); out.lineTo(q.x, q.y) }
                        out.stroke()
                    }
                    else -> if (text.isNotBlank()) {
                        if (tool == 3) {
                            // Covers the old text; it is not removed from the file.
                            out.setNonStrokingColor(255, 255, 255)
                            out.addRect(minOf(a.x, b.x), minOf(a.y, b.y), Math.abs(a.x - b.x), Math.abs(a.y - b.y))
                            out.fill()
                        }
                        // Android shapes Bangla correctly, so the text is placed as a picture.
                        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.BLACK; textSize = 48f }
                        val w = paint.measureText(text).toInt() + 4
                        val picture = Bitmap.createBitmap(w, 72, Bitmap.Config.ARGB_8888)
                        Canvas(picture).drawText(text, 2f, 52f, paint)
                        val start = points.first()
                        fun at(dx: Float, dy: Float) = map(PointF(start.x + dx / scale, start.y + dy / scale))
                        val o = at(0f, 18f)
                        val x = at(w / 4f, 18f)
                        val y = at(0f, 0f)
                        out.drawImage(LosslessFactory.createFromImage(doc, picture),
                            Matrix(x.x - o.x, x.y - o.y, y.x - o.x, y.y - o.y, o.x, o.y))
                    }
                }
            }
            doc.save(work)
            render()
        } catch (e: Exception) {
            Toast.makeText(this, "Failed: ${e.message}", Toast.LENGTH_LONG).show()
        }
    }

    /** The page becomes a picture with the box blacked out, so the text under it is gone. */
    private fun redact(a: PointF, b: PointF, shown: Int) {
        lateinit var picture: Bitmap
        var width = 0f
        var height = 0f
        ParcelFileDescriptor.open(work, ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
            PdfRenderer(fd).use { r ->
                r.openPage(page).use { p ->
                    width = p.width.toFloat()
                    height = p.height.toFloat()
                    picture = Bitmap.createBitmap(1600, maxOf(1, 1600 * p.height / p.width), Bitmap.Config.ARGB_8888)
                    picture.eraseColor(Color.WHITE)
                    p.render(picture, null, null, PdfRenderer.Page.RENDER_MODE_FOR_PRINT)
                }
            }
        }
        val k = 1600f / shown
        Canvas(picture).drawRect(minOf(a.x, b.x) * k, minOf(a.y, b.y) * k, maxOf(a.x, b.x) * k, maxOf(a.y, b.y) * k,
            Paint().apply { color = Color.BLACK })
        val target = doc.getPage(page)
        target.resources = com.tom_roush.pdfbox.pdmodel.PDResources()
        target.annotations = ArrayList()
        target.rotation = 0
        val box = com.tom_roush.pdfbox.pdmodel.common.PDRectangle(width, height)
        target.mediaBox = box
        target.cropBox = box
        doc.documentCatalog.structureTreeRoot = null
        PDPageContentStream(doc, target, PDPageContentStream.AppendMode.OVERWRITE, true).use {
            it.drawImage(LosslessFactory.createFromImage(doc, picture), 0f, 0f, width, height)
        }
        doc.save(work)
        render()
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        val uri = data?.data ?: return
        val message = try {
            contentResolver.openOutputStream(uri)!!.use { out -> work.inputStream().use { it.copyTo(out) } }
            "Saved"
        } catch (e: Exception) {
            "Save failed: ${e.message}"
        }
        Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    }

    override fun onDestroy() {
        if (::doc.isInitialized) doc.close()
        work.delete()
        super.onDestroy()
    }

    private class PageView(c: Context, val done: (List<PointF>) -> Unit) : View(c) {
        var bitmap: Bitmap? = null
        private val points = mutableListOf<PointF>()
        private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = 0xFF4F6EF7.toInt()
            style = Paint.Style.STROKE
            strokeWidth = 5f
        }

        // The page is shrunk to fit, so a tall page is never cut off.
        private fun fit(): Float {
            val b = bitmap ?: return 1f
            return if (height > 0) minOf(1f, height.toFloat() / b.height) else 1f
        }

        fun show(b: Bitmap) {
            bitmap = b
            invalidate()
        }

        override fun onDraw(canvas: Canvas) {
            canvas.save()
            canvas.scale(fit(), fit())
            bitmap?.let { canvas.drawBitmap(it, 0f, 0f, null) }
            for (i in 1 until points.size) {
                canvas.drawLine(points[i - 1].x, points[i - 1].y, points[i].x, points[i].y, ink)
            }
            canvas.restore()
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {
            if (event.action == MotionEvent.ACTION_DOWN) points.clear()
            points.add(PointF(event.x / fit(), event.y / fit()))
            if (event.action == MotionEvent.ACTION_UP) {
                done(points.toList())
                points.clear()
            }
            invalidate()
            return true
        }
    }
}
