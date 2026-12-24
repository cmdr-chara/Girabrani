package dev.cmdrchara.girabrani

import android.app.Activity
import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.RippleDrawable
import android.graphics.drawable.ShapeDrawable
import android.graphics.drawable.shapes.OvalShape
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.text.TextUtils
import android.text.format.DateFormat
import android.util.Log
import android.view.Gravity
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.TextView
import androidx.media3.common.Player
import java.lang.ref.WeakReference
import java.util.Date
import java.util.Locale
import java.util.concurrent.Executors
import kotlin.math.abs
import kotlin.math.max

/** Opens the player when the screen turns off during a song, so it is there when it lights up. */
internal class LockScreen : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_SCREEN_OFF) return
        val listening = PlaybackOptions.player?.playWhenReady == true
        if (!listening || !enabled(context)) {
            LockActivity.shown.get()?.finish()
            return
        }
        // Android only lets a background app open a screen with this permission.
        if (!Settings.canDrawOverlays(context)) return
        val flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION or
            Intent.FLAG_ACTIVITY_NO_USER_ACTION
        runCatching { context.startActivity(Intent(context, LockActivity::class.java).addFlags(flags)) }
            .onFailure { Log.w("Girabrani", "Lock screen player did not open", it) }
    }

    companion object {
        private const val KEY = "enabled"
        private fun prefs(context: Context) = context.getSharedPreferences("lock_screen", Context.MODE_PRIVATE)

        // Kept here too: the service can outlive the interface that owns the settings.
        fun enabled(context: Context) = prefs(context).getBoolean(KEY, false)
        fun enable(context: Context, on: Boolean) = prefs(context).edit().putBoolean(KEY, on).apply()
    }
}

class LockActivity : Activity(), Player.Listener {
    internal companion object {
        var shown = WeakReference<LockActivity>(null)
        private val covers = Executors.newSingleThreadExecutor()
    }

    private val main = Handler(Looper.getMainLooper())
    private val player get() = PlaybackOptions.player
    private lateinit var scene: LockScene
    private var watched: Player? = null
    private var pictured: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (player?.currentMediaItem == null) {
            finish()
            return
        }
        shown = WeakReference(this)
        window.setDecorFitsSystemWindows(false)
        scene = LockScene(this, ::unlock)
        scene.previous.setOnClickListener { player?.seekToPrevious() }
        scene.next.setOnClickListener { player?.seekToNext() }
        scene.play.setOnClickListener {
            player?.run { if (playWhenReady) pause() else play() }
        }
        scene.seek.onSeek = { player?.seekTo(it) }
        setContentView(scene)
    }

    override fun onStart() {
        super.onStart()
        val active = player ?: return finish()
        watched = active
        active.addListener(this)
        refresh()
    }

    override fun onStop() {
        watched?.removeListener(this)
        watched = null
        main.removeCallbacks(tick)
        super.onStop()
    }

    override fun onDestroy() {
        if (shown.get() === this) shown.clear()
        super.onDestroy()
    }

    override fun onEvents(player: Player, events: Player.Events) = refresh()

    private val tick = Runnable { refresh() }

    private fun refresh() {
        val active = player ?: return finish()
        val item = active.currentMediaItem ?: return finish()
        val now = Date()
        scene.clock.show(
            DateFormat.format(if (DateFormat.is24HourFormat(this)) "HH:mm" else "h:mm", now).toString(),
            DateFormat.getTimeFormat(this).format(now),
        )
        val day = DateFormat.getBestDateTimePattern(Locale.getDefault(), "EEEEdMMMM")
        scene.date.text = DateFormat.format(day, now)
        scene.title.text = item.mediaMetadata.title
        scene.artist.text = item.mediaMetadata.artist
        scene.playing(active.playWhenReady)
        val length = active.duration.coerceAtLeast(0)
        scene.progress(active.currentPosition.coerceIn(0, max(length, 0)), length, active.isPlaying)
        scene.next.isEnabled = active.hasNextMediaItem()
        scene.next.alpha = if (scene.next.isEnabled) 1f else 0.35f
        if (pictured != item.mediaId) {
            pictured = item.mediaId
            picture(item.mediaId, item.localConfiguration?.uri)
        }
        main.removeCallbacks(tick)
        main.postDelayed(tick, 500)
    }

    private fun picture(id: String, song: Uri?) {
        val app = applicationContext
        covers.execute {
            val image = runCatching { readCover(app, id, song) }.getOrNull()
            main.post { if (pictured == id && !isDestroyed) scene.cover(image) }
        }
    }

    private fun readCover(context: Context, id: String, song: Uri?): Bitmap? {
        val index = id.removePrefix(LOCAL_PREFIX).toIntOrNull() ?: return null
        val local = id.startsWith(LOCAL_PREFIX)
        // A cover picked in the app wins. The file's own picture is larger than the thumbnail.
        val bytes = AudioHost.artwork(index, local, true)
            ?: song?.let { embedded(context, it) }
            ?: AudioHost.artwork(index, local, false)
            ?: return null
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        val options = BitmapFactory.Options().apply {
            inSampleSize = max(1, Integer.highestOneBit(max(1, minOf(size.outWidth, size.outHeight) / 1000)))
        }
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
    }

    private fun embedded(context: Context, song: Uri): ByteArray? = runCatching {
        MediaMetadataRetriever().use {
            it.setDataSource(context, song)
            it.embeddedPicture
        }
    }.getOrNull()

    private fun unlock() {
        val keyguard = getSystemService(KeyguardManager::class.java)
        if (!keyguard.isKeyguardLocked) return leave()
        keyguard.requestDismissKeyguard(this, object : KeyguardManager.KeyguardDismissCallback() {
            override fun onDismissSucceeded() = leave()
            override fun onDismissCancelled() = scene.settle()
            override fun onDismissError() = leave()
        })
    }

    private fun leave() {
        finish()
        @Suppress("DEPRECATION")
        overridePendingTransition(0, android.R.anim.fade_out)
    }
}

/** The cover, the glass clock and the glass controls. An upward swipe unlocks the phone. */
internal class LockScene(context: Context, private val unlock: () -> Unit) : FrameLayout(context) {
    private val unit = resources.displayMetrics.density
    private fun dp(value: Int) = (value * unit).toInt()
    private val paper = LockPaper(context)
    private val content = FrameLayout(context)
    private val panel = LockPanel(context, paper)
    val clock = LockClock(context, paper)
    val date = label(17f, 600)
    val title = label(20f, 700)
    val artist = label(15f, 500).apply { alpha = 0.82f }
    val seek = LockSeek(context)
    private val elapsed = label(13f, 500)
    private val remaining = label(13f, 500).apply { gravity = Gravity.END }
    val previous = button(R.drawable.lock_previous, R.string.lock_previous, 60)
    val play = button(R.drawable.lock_play, R.string.lock_play, 72)
    val next = button(R.drawable.lock_next, R.string.lock_next, 60)
    private val hint = button(R.drawable.lock_unlock, R.string.lock_unlock, 48)

    init {
        addView(paper, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(content, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        date.gravity = Gravity.CENTER_HORIZONTAL
        val top = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            addView(date, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
            addView(clock, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        content.addView(top, LayoutParams(dp(440), LayoutParams.WRAP_CONTENT, Gravity.TOP or Gravity.CENTER_HORIZONTAL))

        play.background = round(Color.WHITE)
        play.imageTintList = ColorStateList.valueOf(Color.BLACK)
        val times = LinearLayout(context).apply {
            addView(elapsed, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            addView(remaining, LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        }
        val keys = LinearLayout(context).apply {
            gravity = Gravity.CENTER
            for ((view, side) in listOf(previous to 60, play to 72, next to 60)) {
                addView(view, LinearLayout.LayoutParams(dp(side), dp(side)).apply { setMargins(dp(12), 0, dp(12), 0) })
            }
        }
        val wide = { height: Int, gap: Int ->
            LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, height).apply { topMargin = dp(gap) }
        }
        panel.orientation = LinearLayout.VERTICAL
        panel.setPadding(dp(22), dp(18), dp(22), dp(16))
        panel.addView(title, wide(LayoutParams.WRAP_CONTENT, 0))
        panel.addView(artist, wide(LayoutParams.WRAP_CONTENT, 1))
        panel.addView(seek, wide(dp(48), 2))
        panel.addView(times, wide(LayoutParams.WRAP_CONTENT, -6))
        panel.addView(keys, wide(LayoutParams.WRAP_CONTENT, 4))
        val bottom = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            addView(panel, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
            addView(hint, LinearLayout.LayoutParams(dp(64), dp(48)))
        }
        content.addView(
            bottom,
            LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL),
        )
        hint.setOnClickListener { unlock() }
        // Sideways, the clock and the controls stand next to each other.
        addOnLayoutChangeListener { _, l, t, r, b, ol, ot, or, ob ->
            if (r - l != or - ol || b - t != ob - ot) post { arrange(top, bottom, r - l, b - t) }
        }
    }

    private fun arrange(top: View, bottom: View, width: Int, height: Int) {
        val sideways = width > height
        val room = width - content.paddingLeft - content.paddingRight
        val column = if (sideways) (room - dp(24)) / 2 else room
        top.layoutParams = LayoutParams(
            minOf(column, dp(440)), LayoutParams.WRAP_CONTENT,
            if (sideways) Gravity.CENTER_VERTICAL or Gravity.LEFT else Gravity.TOP or Gravity.CENTER_HORIZONTAL,
        )
        bottom.layoutParams = LayoutParams(
            minOf(column, dp(440)), LayoutParams.WRAP_CONTENT,
            if (sideways) Gravity.CENTER_VERTICAL or Gravity.RIGHT else Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL,
        )
    }

    override fun onApplyWindowInsets(insets: WindowInsets): WindowInsets {
        val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
        content.setPadding(bars.left + dp(16), bars.top + dp(28), bars.right + dp(16), bars.bottom + dp(4))
        return insets
    }

    private fun label(size: Float, weight: Int) = TextView(context).apply {
        textSize = size
        typeface = Typeface.create(Typeface.DEFAULT, weight, false)
        setTextColor(Color.WHITE)
        setShadowLayer(8f * unit, 0f, unit, 0x55000000)
        isSingleLine = true
        ellipsize = TextUtils.TruncateAt.END
        fontFeatureSettings = "tnum"
    }

    private fun round(color: Int) = ShapeDrawable(OvalShape()).apply { paint.color = color }

    private fun button(image: Int, name: Int, side: Int) = ImageButton(context).apply {
        setImageResource(image)
        contentDescription = context.getString(name)
        background = RippleDrawable(ColorStateList.valueOf(0x33FFFFFF), null, round(Color.WHITE))
        scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
        val inset = dp(side) * 7 / 24
        setPadding(inset, inset, inset, inset)
    }

    fun playing(on: Boolean) {
        play.setImageResource(if (on) R.drawable.lock_pause else R.drawable.lock_play)
        play.contentDescription = context.getString(if (on) R.string.lock_pause else R.string.lock_play)
    }

    fun progress(position: Long, length: Long, moving: Boolean) {
        val at = seek.show(position, length)
        elapsed.text = time(at)
        remaining.text = "-" + time((length - at).coerceAtLeast(0))
        clock.fill(if (length > 0) at.toFloat() / length else 0f, moving)
    }

    private fun time(ms: Long) = "%d:%02d".format(Locale.ROOT, ms / 60_000, ms / 1000 % 60)

    fun cover(image: Bitmap?) {
        paper.show(image)
        clock.invalidate()
        panel.invalidate()
    }

    private val slop = ViewConfiguration.get(context).scaledTouchSlop
    private var speed: VelocityTracker? = null
    private var from = 0f
    private var across = 0f
    private var pulling = false

    override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
        track(event)
        if (event.actionMasked == MotionEvent.ACTION_MOVE && !pulling && !seek.isPressed) {
            val up = from - event.rawY
            pulling = up > slop && up > abs(event.rawX - across)
        }
        return pulling
    }

    @Suppress("ClickableViewAccessibility") // The arrow button unlocks without a swipe.
    override fun onTouchEvent(event: MotionEvent): Boolean {
        track(event)
        val up = (from - event.rawY).coerceAtLeast(0f)
        when (event.actionMasked) {
            MotionEvent.ACTION_MOVE -> {
                if (!pulling) pulling = up > slop && up > abs(event.rawX - across)
                if (pulling) {
                    content.translationY = -up * 0.55f
                    content.alpha = 1f - (up / (height * 0.55f)).coerceIn(0f, 0.85f)
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                speed?.computeCurrentVelocity(1000)
                val flung = -(speed?.yVelocity ?: 0f) > 900 * unit && up > 24 * unit
                val done = pulling && event.actionMasked == MotionEvent.ACTION_UP && (up > height * 0.2f || flung)
                release()
                if (done) unlock() else settle()
            }
        }
        return true
    }

    private fun track(event: MotionEvent) {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            release()
            speed = VelocityTracker.obtain()
            from = event.rawY
            across = event.rawX
        }
        // The content moves under the finger, so follow the window's coordinates.
        val still = MotionEvent.obtain(event)
        still.setLocation(event.rawX, event.rawY)
        speed?.addMovement(still)
        still.recycle()
        if (event.actionMasked == MotionEvent.ACTION_UP && !pulling) release()
    }

    private fun release() {
        speed?.recycle()
        speed = null
        pulling = false
    }

    fun settle() {
        content.animate().translationY(0f).alpha(1f).setDuration(220).start()
    }
}
