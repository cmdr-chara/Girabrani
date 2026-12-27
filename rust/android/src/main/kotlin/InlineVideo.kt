package dev.cmdrchara.girabrani

import android.graphics.Color
import android.graphics.Outline
import android.graphics.Rect
import android.view.View
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import android.webkit.WebView
import android.widget.FrameLayout
import org.json.JSONArray
import java.lang.ref.WeakReference

// Each Rune player owns one instance. A late callback for an old track must
// never update the new track or remove its WebView.
class InlineVideo internal constructor(activity: ProbeActivity, private val html: String) {
    private val owner = WeakReference(activity)
    private var view: WebView? = null
    private val clip = Rect()
    private var cornerRadius = 0
    private var reading = false
    @Volatile private var progress = intArrayOf(-1, 0, 0)
    @Volatile private var metadata: String? = null

    private fun install(host: ProbeActivity): WebView {
        host.closeStream()
        host.inlineVideo = this
        val video = WebView(host)
        view = video
        video.setBackgroundColor(Color.BLACK)
        // Android refreshes the outline on resize. Moving the sheet leaves it intact.
        video.outlineProvider = object : ViewOutlineProvider() {
            override fun getOutline(view: View, outline: Outline) {
                outline.setRoundRect(0, 0, view.width, view.height, cornerRadius.toFloat())
            }
        }
        video.clipToOutline = true
        host.addContentView(video, FrameLayout.LayoutParams(1, 1))
        video.loadStream(html, true) { fail() }
        return video
    }

    fun place(x: Int, y: Int, width: Int, height: Int, radius: Int, top: Int, bottom: Int) {
        val host = owner.get() ?: return
        host.runOnUiThread {
            if (progress[0] < -1 || width <= 0 || height <= 0) return@runOnUiThread
            if (!host.resumed || host.isFinishing) {
                close()
                return@runOnUiThread
            }
            val video = view ?: runCatching { install(host) }.getOrElse {
                fail()
                return@runOnUiThread
            }
            // WebView computes its visible tiles from the layout bounds. A
            // translation alone can leave stale tiles when the queue opens.
            val bounds = video.layoutParams as FrameLayout.LayoutParams
            if (bounds.width != width || bounds.height != height || bounds.leftMargin != x || bounds.topMargin != y) {
                bounds.width = width
                bounds.height = height
                bounds.leftMargin = x
                bounds.topMargin = y
                video.layoutParams = bounds
            }
            val clipTop = (top - y).coerceIn(0, height)
            val clipBottom = (bottom - y).coerceIn(0, height)
            if (clip.top != clipTop || clip.right != width || clip.bottom != clipBottom) {
                clip.set(0, clipTop, width, clipBottom)
                video.clipBounds = clip
            }
            if (cornerRadius != radius) {
                cornerRadius = radius
                video.invalidateOutline()
            }
        }
    }

    fun read(): IntArray {
        owner.get()?.runOnUiThread {
            val video = view ?: return@runOnUiThread
            if (reading) return@runOnUiThread
            reading = true
            video.evaluateJavascript("typeof progress === 'function' ? progress() : null") { result ->
                if (view !== video) return@evaluateJavascript
                reading = false
                if (result == null || result == "null") return@evaluateJavascript
                val data = runCatching { JSONArray(result) }.getOrNull() ?: return@evaluateJavascript
                progress = intArrayOf(
                    data.optInt(0, -1),
                    (data.optDouble(1, 0.0) * 1000).toInt(),
                    (data.optDouble(2, 0.0) * 1000).toInt(),
                )
                if (metadata == null && progress[2] > 0) {
                    video.evaluateJavascript(
                        "(() => { const v = player.getVideoData?.(); return v?.title ? [v.title, v.author || ''] : null; })()"
                    ) { value ->
                        if (view === video && value != "null") metadata = value
                    }
                }
            }
        }
        return progress
    }

    fun metadata(): String? = metadata

    fun play(playing: Boolean) {
        val method = if (playing) "playVideo" else "pauseVideo"
        owner.get()?.runOnUiThread { view?.evaluateJavascript("ready && player.$method()", null) }
    }

    fun seek(ms: Int) {
        owner.get()?.runOnUiThread {
            view?.evaluateJavascript("ready && player.seekTo(${ms / 1000.0}, true)", null)
        }
    }

    private fun fail() {
        release()
        progress = intArrayOf(-2, 0, 0)
    }

    fun close() {
        owner.get()?.runOnUiThread {
            release()
            progress = intArrayOf(-3, 0, 0)
        }
    }

    private fun release() {
        val host = owner.get()
        if (host?.inlineVideo === this) host.inlineVideo = null
        val video = view ?: return
        view = null
        (video.parent as? ViewGroup)?.removeView(video)
        video.destroy()
    }
}
