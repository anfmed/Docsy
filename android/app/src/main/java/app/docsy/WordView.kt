package app.docsy

import android.app.Activity
import android.net.Uri
import android.util.Base64
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient

/** Shows a DOCX with its Word layout, using the bundled docx-preview library. */
object WordView {
    private const val LIMIT = 15 * 1024 * 1024

    fun create(a: Activity, uri: Uri): WebView {
        val file = a.contentResolver.openInputStream(uri)!!.use { it.readBytes() }
        require(file.size <= LIMIT) { "This document is too large to show" }
        fun bytes(name: String) = a.assets.open("word/$name").use { it.readBytes() }
        fun base64(data: ByteArray) = Base64.encodeToString(data, Base64.NO_WRAP)
        fun script(name: String) = "<script nonce=\"docsy\">${bytes(name).decodeToString()}</script>"

        // Carlito and Caladea have the same letter widths as Calibri and Cambria, so lines break alike.
        val fonts = StringBuilder()
        for ((word, ours) in listOf("Calibri" to "Carlito", "Cambria" to "Caladea")) {
            for ((style, weight, slant) in listOf(Triple("Regular", "normal", "normal"), Triple("Bold", "bold", "normal"),
                Triple("Italic", "normal", "italic"), Triple("BoldItalic", "bold", "italic"))) {
                fonts.append("@font-face{font-family:'$word';font-weight:$weight;font-style:$slant;" +
                    "src:local('$word'),url(data:font/ttf;base64,${base64(bytes("$ours-$style.ttf"))})}")
            }
        }
        // The nonce lets only our own scripts run, never a link inside the document.
        val html = "<!doctype html><meta charset=\"utf-8\">" +
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none';script-src 'nonce-docsy';" +
            "style-src 'unsafe-inline';img-src data:;font-src data:\">" +
            "<meta name=\"viewport\" content=\"width=850\"><style>$fonts body{margin:0}" +
            ".docx-wrapper{padding:8px!important}</style><body><div id=\"page\"></div>" +
            script("jszip.min.js") + script("docx-preview.min.js") +
            "<script nonce=\"docsy\">var data=Uint8Array.from(atob('${base64(file)}'),function(c){return c.charCodeAt(0)});" +
            "docx.renderAsync(data,document.getElementById('page'),null,{inWrapper:true,breakPages:true," +
            "ignoreLastRenderedPageBreak:false,renderHeaders:true,renderFooters:true,renderFootnotes:true," +
            "experimental:true,useBase64URL:true}).catch(function(e){document.body.textContent='Cannot show this document: '+e.message})</script>"

        return WebView(a).apply {
            settings.javaScriptEnabled = true
            settings.blockNetworkLoads = true
            settings.allowFileAccess = false
            settings.builtInZoomControls = true
            settings.displayZoomControls = false
            settings.useWideViewPort = true
            settings.loadWithOverviewMode = true
            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
            }
            loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
        }
    }
}
