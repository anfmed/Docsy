package app.docsy

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.view.Gravity
import android.widget.*
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

object Brand {
    private const val AUS = "https://aus-update-server.anfat-ahmed.workers.dev"
    private val developers = listOf("Md. Shakil Hossain")
    private val categories = arrayOf("general", "bug", "idea", "praise", "other")

    private fun prefs(c: Context) = c.getSharedPreferences("docsy", Context.MODE_PRIVATE)

    private fun safe(url: String): Boolean {
        val u = Uri.parse(url)
        val host = u.host ?: return false
        return u.scheme == "https" && u.userInfo == null && host.contains('.') &&
            host.any { it.isLetter() } && !host.endsWith(".local") && !host.endsWith(".localhost")
    }

    /** Returns (version, get in touch, support) only if the whole document is valid. */
    private fun parse(body: String?): Triple<Int, String, String>? = try {
        val v = JSONObject(body!!)
        val l = v.getJSONObject("links")
        val t = Triple(v.getInt("config_version"), l.getString("get_in_touch_url"), l.getString("support_url"))
        t.takeIf { v.getInt("schema_version") == 1 && t.first >= 1 && safe(t.second) && safe(t.third) }
    } catch (e: Exception) {
        null
    }

    fun getInTouchUrl(c: Context) = parse(prefs(c).getString("links", null))?.second
        ?: "https://aethryon-labs.sh010.workers.dev/"

    fun supportUrl(c: Context) = parse(prefs(c).getString("links", null))?.third
        ?: "https://aethryon-labs.sh010.workers.dev/support/"

    fun open(a: Activity, url: String) {
        try {
            a.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        } catch (e: Exception) {
            Toast.makeText(a, "No browser found", Toast.LENGTH_SHORT).show()
        }
    }

    private fun connect(path: String) = (URL(AUS + path).openConnection() as HttpURLConnection).apply {
        connectTimeout = 10000
        readTimeout = 10000
    }

    fun refresh(c: Context) {
        val p = prefs(c)
        if (System.currentTimeMillis() - p.getLong("checked", 0) < 6 * 3600_000L) return
        Thread {
            try {
                val h = connect("/v1/links")
                val cached = parse(p.getString("links", null))
                if (cached != null) p.getString("etag", null)?.let { h.setRequestProperty("If-None-Match", it) }
                val code = h.responseCode
                p.edit().putLong("checked", System.currentTimeMillis()).apply()
                if (code == 200) {
                    val buffer = CharArray(8193)
                    var size = 0
                    h.inputStream.reader().use { r ->
                        while (size < buffer.size) {
                            val n = r.read(buffer, size, buffer.size - size)
                            if (n < 0) break
                            size += n
                        }
                    }
                    val body = String(buffer, 0, size)
                    val new = if (size <= 8192) parse(body) else null
                    if (new != null && new.first >= (cached?.first ?: 0)) {
                        p.edit().putString("links", body).putString("etag", h.getHeaderField("ETag")).apply()
                    }
                }
            } catch (e: Exception) {
                // Offline: keep the previous links.
            }
        }.start()
    }

    private fun column(c: Context) = LinearLayout(c).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER_HORIZONTAL
    }

    private fun label(c: Context, value: String, size: Float = 14f, color: Int = 0xFFB8BECC.toInt()) = TextView(c).apply {
        text = value
        textSize = size
        setTextColor(color)
        gravity = Gravity.CENTER
    }

    private fun credits(a: Activity, box: LinearLayout) {
        box.addView(ImageView(a).apply {
            setImageResource(R.drawable.logo)
            contentDescription = "Aethryon Labs logo"
            adjustViewBounds = true
            background = android.graphics.drawable.GradientDrawable().apply { setColor(-1); cornerRadius = Ui.dp(a, 16).toFloat() }
        }, LinearLayout.LayoutParams(Ui.dp(a, 112), Ui.dp(a, 112)).apply { setMargins(0, Ui.dp(a, 12), 0, Ui.dp(a, 12)) })
        box.addView(label(a, "DEVELOPED BY", 11f))
        box.addView(label(a, "Aethryon Labs", 17f, -1))
        box.addView(label(a, "DEVELOPER", 11f).apply { setPadding(0, Ui.dp(a, 10), 0, 0) })
        developers.forEach { box.addView(label(a, it, 17f, -1)) }
        val version = a.packageManager.getPackageInfo(a.packageName, 0).versionName
        box.addView(label(a, "Version $version", 12f).apply { setPadding(0, Ui.dp(a, 10), 0, 0) })
    }

    fun welcome(a: Activity) {
        if (prefs(a).getBoolean("welcomed", false)) return
        val box = column(a)
        box.addView(label(a, "Thank You for Choosing Our App", 16f, -1))
        box.addView(label(a, "We're delighted to have you here! We hope you enjoy using the app and find it helpful. Your experience matters to us, and we'd love to hear your thoughts after you've had a chance to explore it."))
        credits(a, box)
        val dialog = Ui.sheet(a, "Welcome!", box)
        dialog.setCancelable(false)
        Ui.action(box, "Get Started", Ui.ACCENT) {
            prefs(a).edit().putBoolean("welcomed", true).apply()
            dialog.dismiss()
        }
    }

    fun about(a: Activity) {
        val box = column(a)
        credits(a, box)
        val dialog = Ui.sheet(a, "About Docsy", box)
        Ui.action(box, "\u2665 Support", Ui.ACCENT) { open(a, supportUrl(a)) }
        Ui.action(box, "Get In Touch", Ui.BG) { open(a, getInTouchUrl(a)) }
        Ui.action(box, "Close", 0) { dialog.dismiss() }
    }

    fun feedback(a: Activity) {
        val box = column(a)
        val category = Spinner(a).apply {
            adapter = ArrayAdapter(a, android.R.layout.simple_spinner_dropdown_item, categories)
        }
        val message = EditText(a).apply { hint = "Your message (3 to 2000 characters)"; minLines = 4; gravity = Gravity.TOP }
        val contact = EditText(a).apply { hint = "Contact (optional)" }
        listOf<android.view.View>(category, message, contact).forEach {
            it.background = android.graphics.drawable.GradientDrawable().apply { setColor(Ui.BG); cornerRadius = Ui.dp(a, 12).toFloat() }
            val p = Ui.dp(a, 12)
            it.setPadding(p, p, p, p)
            box.addView(it, LinearLayout.LayoutParams(-1, -2).apply { topMargin = p })
        }
        val dialog = Ui.sheet(a, "Feedback", box)
        lateinit var send: Button
        send = Ui.action(box, "Send", Ui.ACCENT) {
            val text = message.text.toString()
            if (text.length !in 3..2000) {
                message.error = "3 to 2000 characters"
                return@action
            }
            send.isEnabled = false
            val body = JSONObject().put("source", "app.docsy").put("message", text)
                .put("category", category.selectedItem.toString()).put("platform", "android").put("website", "")
                .put("appVersion", a.packageManager.getPackageInfo(a.packageName, 0).versionName)
            if (contact.text.isNotBlank()) body.put("contact", contact.text.toString())
            Thread {
                val code = try {
                    val h = connect("/v1/feedback")
                    h.requestMethod = "POST"
                    h.doOutput = true
                    h.setRequestProperty("Content-Type", "application/json")
                    h.outputStream.use { it.write(body.toString().toByteArray()) }
                    h.responseCode
                } catch (e: Exception) {
                    0
                }
                a.runOnUiThread {
                    send.isEnabled = true
                    if (code == 202) message.setText("")
                    val reply = when (code) {
                        202 -> "Thank you!"
                        429 -> "Too many messages. Wait a minute"
                        else -> "Could not send. Try again"
                    }
                    Toast.makeText(a, reply, Toast.LENGTH_LONG).show()
                }
            }.start()
        }
        Ui.action(box, "Close", 0) { dialog.dismiss() }
    }
}
