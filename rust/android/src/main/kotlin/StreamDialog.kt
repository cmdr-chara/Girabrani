package dev.cmdrchara.girabrani

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.view.Gravity
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.LinearLayout

internal class StreamDialog(activity: Activity) :
    Dialog(activity, android.R.style.Theme_DeviceDefault_NoActionBar) {
    private var player: WebView? = null

    fun open(html: String, autoplay: Boolean) {
        val content = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setOnApplyWindowInsetsListener { view, insets ->
                val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                insets
            }
        }
        val close = Button(context, null, android.R.attr.borderlessButtonStyle).apply {
            setText(R.string.stream_close)
            setOnClickListener { dismiss() }
        }
        content.addView(close, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply {
            gravity = Gravity.END
        })
        setContentView(content)
        show()

        val view = WebView(context)
        player = view
        content.addView(view, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        view.loadStream(html, autoplay) { dismiss() }
    }

    override fun onStop() {
        player?.let { view ->
            (view.parent as? ViewGroup)?.removeView(view)
            view.destroy()
        }
        player = null
        super.onStop()
    }
}

@SuppressLint("SetJavaScriptEnabled") // Official iframe players require JS. No native bridge.
internal fun WebView.loadStream(html: String, autoplay: Boolean, onGone: () -> Unit) {
    val view = this
    view.settings.apply {
        allowFileAccess = false
        allowContentAccess = false
        mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        mediaPlaybackRequiresUserGesture = !autoplay
        javaScriptCanOpenWindowsAutomatically = false
        // Without a WebChromeClient, new windows are rejected instead of replacing the player.
        setSupportMultipleWindows(true)
        domStorageEnabled = true
        javaScriptEnabled = true
    }
    view.setDownloadListener { _, _, _, _, _ -> }
    view.webViewClient = object : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (request.isForMainFrame || request.url.scheme != "https") return true
            return when (request.url.encodedAuthority) {
                "www.youtube.com", "www.youtube-nocookie.com",
                "embed.music.apple.com", "embed.tidal.com" -> false
                else -> true
            }
        }

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            // Form POSTs bypass shouldOverrideUrlLoading.
            if (request.isForMainFrame && request.method != "GET") {
                return WebResourceResponse("text/plain", "UTF-8", 403, "Forbidden", emptyMap(), null)
            }
            return null
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            onGone()
            return true
        }
    }
    // YouTube identifies the embedding app by the HTTPS Referer of the local document.
    view.loadDataWithBaseURL("https://${context.packageName}/", html, "text/html", "UTF-8", null)
}
