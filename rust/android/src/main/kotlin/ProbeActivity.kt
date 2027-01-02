package dev.cmdrchara.girabrani

import android.Manifest
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.MediaRouter2
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import android.view.View
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import dev.rune.RuneActivity
import java.lang.ref.WeakReference
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

class ProbeActivity : RuneActivity() {
    private var dismissSplash: (() -> Unit)? = null
    internal val youtube = YouTubeAuthorization(this)
    private var stream: StreamDialog? = null
    internal var inlineVideo: InlineVideo? = null
    internal var resumed = false
        private set
    private var windowRefreshHz = 0f

    override fun onCreate(savedInstanceState: Bundle?) {
        // Rune starts restoring the catalog while constructing its view.
        System.loadLibrary(nativeLibraryName())
        AudioHost.initialize(applicationContext)
        super.onCreate(savedInstanceState)
        // A SurfaceView frame can be just the launch surface. Wait for the
        // first restored screen as well, regardless of which signal arrives first.
        splashScreen.setOnExitAnimationListener { splash ->
            dismissSplash = { splash.remove() }
            if (!runeView.hasPresentedFirstFrame) {
                runeView.onFirstFrameInternal = { revealContent() }
            }
            revealContent()
            // Never strand a diagnostic behind the system splash.
            if (dismissSplash != null) runeView.postDelayed({ removeSplash() }, 2000L)
        }
        ExitReport.offer(this)
    }

    internal fun revealContent() {
        if (runeView.renderError != null || isFinishing || isDestroyed ||
            (runeView.hasPresentedFirstFrame && AudioHost.contentDrawn)
        ) removeSplash()
    }

    private fun removeSplash() {
        dismissSplash?.invoke()
        dismissSplash = null
    }

    override fun onStart() {
        super.onStart()
        AudioHost.activity = WeakReference(this)
        AudioHost.attach(applicationContext)
    }

    override fun onResume() {
        super.onResume()
        resumed = true
        // The generic HIGH category can mean 90 Hz even on a 120 Hz
        // panel. Match Rune's same-resolution Surface vote on both layers.
        val hz = runeView.targetRefreshHz()
        if (Build.VERSION.SDK_INT >= 35) {
            runeView.requestedFrameRate = if (hz >= 100f) hz else View.REQUESTED_FRAME_RATE_CATEGORY_HIGH
        }
        val params = window.attributes
        if (hz >= 100f && params.preferredDisplayModeId == 0 && params.preferredRefreshRate == 0f) {
            params.preferredRefreshRate = hz
            window.attributes = params
            windowRefreshHz = hz
        }
    }

    internal fun showStream(html: String, autoplay: Boolean): Boolean {
        if (!resumed || isFinishing || !hasWindowFocus() || stream != null) return false
        return runCatching {
            val dialog = StreamDialog(this)
            stream = dialog
            dialog.setOnDismissListener { if (stream === dialog) stream = null }
            dialog.open(html, autoplay)
        }.onFailure {
            stream?.dismiss()
            stream = null
            Log.w("Girabrani", "Could not open embedded player", it)
        }.isSuccess
    }

    override fun onPause() {
        resumed = false
        if (windowRefreshHz > 0f) {
            val params = window.attributes
            if (params.preferredRefreshRate == windowRefreshHz) {
                params.preferredRefreshRate = 0f
                window.attributes = params
            }
            windowRefreshHz = 0f
        }
        closeStream()
        super.onPause()
    }

    internal fun closeStream() {
        inlineVideo?.close()
        stream?.dismiss()
        stream = null
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        if (requestCode !in FOLDER_REQUESTS) {
            super.onRequestPermissionsResult(requestCode, permissions, grantResults)
            return
        }
        when {
            grantResults.isEmpty() -> AudioHost.deviceResult(requestCode, DEVICE_CANCELLED)
            permissions.singleOrNull() == Manifest.permission.READ_MEDIA_AUDIO &&
                grantResults.singleOrNull() == PackageManager.PERMISSION_GRANTED ->
                scanDeviceMusic(applicationContext, requestCode)
            else -> AudioHost.deviceResult(requestCode, DEVICE_DENIED)
        }
    }

    @Deprecated("RuneActivity routes document results by request code")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode in YOUTUBE_REQUESTS) {
            youtube.onResult(requestCode, resultCode, data)
            return
        }
        if (requestCode !in FOLDER_REQUESTS) {
            super.onActivityResult(requestCode, resultCode, data)
            return
        }
        // Refresh the timer before Rune resumes after a long picker session.
        if (!AudioHost.folderActive(requestCode)) return
        val tree = data?.data
        if (resultCode != RESULT_OK || tree == null) {
            AudioHost.folderResult(requestCode, null, false)
            return
        }
        val resolver = applicationContext.contentResolver
        Thread({
            val files = runCatching { scanTree(resolver, tree, requestCode) }.getOrNull()
            val linked = files != null && files.isNotEmpty() &&
                AudioHost.linkRequest == requestCode && AudioHost.folderActive(requestCode) &&
                runCatching {
                    resolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }.isSuccess
            AudioHost.folderResult(requestCode, files, files == null, linked)
        }, "Girabrani folder scan").start()
    }

    override fun onStop() {
        youtube.onStop()
        if (AudioHost.activity.get() === this) {
            AudioHost.activity.clear()
            AudioHost.detach()
        }
        super.onStop()
    }

    override fun onDestroy() {
        removeSplash()
        youtube.cancel()
        super.onDestroy()
    }
}

internal const val LOCAL_PREFIX = "local:"
internal fun MediaItem.trackIndex() = mediaId.removePrefix(LOCAL_PREFIX).toIntOrNull()

// Only the process singleton crosses JNI. Rebinding recovers the service's current state.
object AudioHost : Player.Listener {
    @Volatile internal var activity = WeakReference<ProbeActivity>(null)
    internal var contentDrawn = false
        private set

    // Called once by the native UI on its first non-placeholder frame.
    fun contentReady(): Boolean = main.post {
        contentDrawn = true
        activity.get()?.revealContent()
    }
    external fun folderResult(requestCode: Int, files: Array<String>?, failed: Boolean, linked: Boolean = false)
    external fun folderActive(requestCode: Int): Boolean
    external fun devicePending(requestCode: Int): Boolean
    external fun deviceMatches(stamp: ByteArray): Boolean
    external fun deviceBatch(requestCode: Int, bytes: ByteArray): Boolean
    external fun deviceResult(requestCode: Int, status: Int, stamp: ByteArray? = null)

    @Volatile internal var linkRequest = -1
        private set

    // JNI enters on the import worker. Only the main looper touches the Activity.
    fun authorizeYouTube(manage: Boolean): YouTubeGrant? {
        if (Looper.myLooper() == main.looper) return null
        val result = CompletableFuture<YouTubeGrant?>()
        val posted = main.post {
            val host = activity.get()
            if (host == null) result.complete(null) else host.youtube.begin(result, manage)
        }
        if (!posted) return null
        return try {
            result.get(2, TimeUnit.MINUTES)
        } catch (_: TimeoutException) {
            null
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            null
        } finally {
            result.cancel(false)
        }
    }

    fun createVideo(html: String): InlineVideo? {
        val host = activity.get() ?: return null
        return InlineVideo(host, html)
    }

    fun openStream(html: String, autoplay: Boolean): Boolean {
        val host = activity.get() ?: return false
        if (html.isBlank()) return false
        fun present(): Boolean {
            if (binding == null && PlaybackOptions.player == null) return host.showStream(html, autoplay)
            val player = controller?.takeIf { it.isConnected } ?: return false
            if (player.playWhenReady) player.pause()
            return !player.playWhenReady && host.showStream(html, autoplay)
        }
        if (Looper.myLooper() == main.looper) return present()
        return main.post {
            if (activity.get() === host) present()
        }
    }

    fun chooseDevice(requestCode: Int): Boolean = main.post {
        // Check the request identity without starting the read timeout while
        // the system permission dialog is on screen.
        if (!devicePending(requestCode)) return@post
        runCatching {
            val host = checkNotNull(activity.get())
            val permission = Manifest.permission.READ_MEDIA_AUDIO
            if (host.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) {
                scanDeviceMusic(host.applicationContext, requestCode)
            } else {
                host.requestPermissions(arrayOf(permission), requestCode)
            }
        }.onFailure { deviceResult(requestCode, DEVICE_FAILED) }
    }

    fun chooseFolder(requestCode: Int, link: Boolean): Boolean = main.post {
        runCatching {
            val host = checkNotNull(activity.get())
            linkRequest = if (link) requestCode else -1
            val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
            if (link) intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
            host.startActivityForResult(intent, requestCode)
        }.onFailure { folderResult(requestCode, null, true) }
    }

    // Catalog restore can start before onStart and continue while the Activity is detached.
    @Volatile private var documentContext: Context? = null

    fun devicePermitted(): Boolean =
        documentContext?.checkSelfPermission(Manifest.permission.READ_MEDIA_AUDIO) == PackageManager.PERMISSION_GRANTED

    fun openDocument(uri: String): Int = runCatching {
        documentContext?.contentResolver?.openFileDescriptor(Uri.parse(uri), "r")?.detachFd() ?: -1
    }.getOrDefault(-1)

    private val main = Handler(Looper.getMainLooper())
    private var binding: ListenableFuture<MediaController>? = null
    private var controller: MediaController? = null
    // Media3 timelines are immutable. Cache only an order verified against
    // the controller, since the service can reject or replace submitted items.
    private var verifiedTimeline: Timeline? = null
    private var verifiedOrder: IntArray? = null
    private var verifiedLocal = false
    private data class Command(
        val index: Int, val play: Boolean, val seekMs: Int, val order: IntArray, val restore: Boolean,
        val local: Boolean,
    ) {
        fun mediaId(id: Int) = if (local) LOCAL_PREFIX + id else id.toString()
    }
    private var localCatalog = false
    external fun localTrack(index: Int): Array<String>?
    external fun artwork(index: Int, local: Boolean, chosen: Boolean): ByteArray?
    @Volatile private var appContext: Context? = null
    private var pending: Command? = null
    private var checkpoint: Command? = null
    private val commandLock = Any()
    private var posted: Command? = null
    private external fun connect(): Boolean
    private external fun changed(index: Int, status: Int, positionMs: Int, local: Boolean)

    // The activity releases its controller on stop. The service can keep playing.
    fun repeat(mode: Int) = PlaybackOptions.repeat(mode)
    fun tempo(percent: Int) = PlaybackOptions.tempo(percent)
    fun sleepTimer(seconds: Int) = PlaybackOptions.sleepTimer(seconds)
    fun pauseAfter(index: Int) = PlaybackOptions.pauseAfter(index)

    fun lockScreen(on: Boolean, ask: Boolean): Boolean {
        val app = appContext ?: return false
        LockScreen.enable(app, on)
        if (!on || !ask || Settings.canDrawOverlays(app)) return true
        return main.post {
            val page = Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${app.packageName}"))
            runCatching { app.startActivity(page.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                .onFailure { Log.w("Girabrani", "No overlay permission page", it) }
        }
    }

    fun refreshArtwork() = main.post { PlaybackOptions.refreshArtwork() }

    fun showOutputSwitcher(): Boolean {
        val app = appContext ?: return false
        if (Build.VERSION.SDK_INT >= 34 && runCatching {
            MediaRouter2.getInstance(app).showSystemOutputSwitcher()
        }.getOrDefault(false)) return true
        return runCatching {
            app.startActivity(Intent(Settings.Panel.ACTION_VOLUME).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }.isSuccess
    }

    fun initialize(app: Context) {
        documentContext = app.applicationContext
        check(connect())
    }

    fun attach(app: Context) {
        appContext = app.applicationContext
        bindIfNeeded()
    }

    // The paused cursor is already in Rune. Start Media3 for playback, or reconnect
    // to an existing service when returning from the background.
    private fun bindIfNeeded() {
        val app = appContext ?: return
        if (binding != null || (pending?.play != true && PlaybackOptions.player == null)) return
        val token = SessionToken(app, ComponentName(app, ProbeService::class.java))
        val future = MediaController.Builder(app, token).buildAsync()
        binding = future
        future.addListener({
            if (binding !== future) return@addListener
            val player = runCatching { future.get() }.getOrElse {
                Log.e("Girabrani", "Controller connection failed", it)
                binding = null
                pending = null
                changed(-1, 2, 0, localCatalog)
                return@addListener
            }
            controller = player
            player.addListener(this)
            pending?.let { applyCommand(player, it) }
            pending = null
            report(player)
        }, app.mainExecutor)
    }

    fun detach() {
        appContext = null
        controller?.removeListener(this)
        binding?.let(MediaController::releaseFuture)
        binding = null
        controller = null
        verifiedTimeline = null
        verifiedOrder = null
    }

    private fun Command.after(earlier: Command?): Command {
        val previous = earlier?.takeIf { it.local == local } ?: return this
        return when {
            index < 0 -> previous.copy(order = order)
            seekMs < 0 && previous.index == index -> copy(seekMs = previous.seekMs)
            else -> this
        }
    }

    // Rust advances its cursor immediately. Keep at most one order array waiting
    // for the controller looper, including while it is binding to the service.
    fun request(index: Int, play: Boolean, seekMs: Int, order: IntArray, restore: Boolean, local: Boolean) {
        synchronized(commandLock) {
            val previous = posted
            posted = Command(index, play, seekMs, order, restore, local).after(previous)
            if (previous != null) return
        }
        main.post {
            val command = synchronized(commandLock) {
                posted.also { posted = null }
            } ?: return@post
            localCatalog = command.local
            val player = controller
            if (player != null && player.isConnected) {
                applyCommand(player, command)
            } else {
                pending = command.after(pending)
                bindIfNeeded()
            }
        }
    }

    private fun sameOrder(player: Player, command: Command): Boolean {
        val timeline = player.currentTimeline
        if (timeline === verifiedTimeline && command.local == verifiedLocal) {
            return command.order.contentEquals(verifiedOrder)
        }
        if (command.order.size != player.mediaItemCount) return false
        for (slot in command.order.indices) {
            if (player.getMediaItemAt(slot).mediaId != command.mediaId(command.order[slot])) return false
        }
        verifiedTimeline = timeline
        verifiedLocal = command.local
        verifiedOrder = command.order
        return true
    }

    private fun applyCommand(player: Player, request: Command) {
        // On a cold launch the paused session is already visible in Rune.
        // Resolve the playlist in Media3 when playback is actually requested.
        if (request.restore && player.mediaItemCount == 0) {
            checkpoint = request
            return
        }
        if (request.index < 0 && player.mediaItemCount == 0) return
        val command = request.after(checkpoint)
        checkpoint = null
        // A live background session takes precedence over a checkpoint on disk.
        val sameCatalog = player.currentMediaItem?.mediaId?.startsWith(LOCAL_PREFIX) == command.local
        if (command.restore && sameCatalog && (player.playbackState != Player.STATE_IDLE || player.playWhenReady)) {
            report(player)
            return
        }
        val current = player.currentMediaItem?.takeIf { sameCatalog }?.trackIndex()
        val target = if (command.index < 0) current ?: return else command.index
        val slot = command.order.indexOf(target)
        if (slot < 0) {
            changed(-1, 2, 0, command.local)
            return
        }
        if (!sameOrder(player, command)) {
            val items = command.order.map { MediaItem.Builder().setMediaId(command.mediaId(it)).build() }
            val position = when {
                command.seekMs >= 0 -> command.seekMs.toLong()
                target == current -> player.currentPosition
                else -> 0L
            }
            if (!sameCatalog) player.pause()
            player.setMediaItems(items, slot, position)
        } else if (command.seekMs >= 0) {
            player.seekTo(slot, command.seekMs.toLong())
        } else if (current != target) {
            player.seekToDefaultPosition(slot)
        }
        if (command.index < 0) return
        if (command.play) {
            activity.get()?.closeStream()
            if (player.playbackState == Player.STATE_ENDED) player.seekToDefaultPosition(slot)
            if (player.playbackState == Player.STATE_IDLE) player.prepare()
            player.play()
        } else {
            player.pause()
        }
        report(player)
    }

    override fun onEvents(player: Player, events: Player.Events) {
        if (player.playWhenReady && events.contains(Player.EVENT_PLAY_WHEN_READY_CHANGED)) {
            activity.get()?.closeStream()
        }
        report(player)
    }

    private fun report(player: Player) {
        if (synchronized(commandLock) { (posted?.index ?: -1) >= 0 }) return
        if (player.playbackState == Player.STATE_IDLE && !player.playWhenReady && player.playerError == null) return
        val item = player.currentMediaItem ?: return
        if (item.mediaId.startsWith(LOCAL_PREFIX) != localCatalog) return
        changed(item.trackIndex() ?: return, when {
            player.playerError != null -> 2
            player.playbackState == Player.STATE_ENDED -> 0
            player.isPlaying -> 1
            player.playWhenReady -> 3
            else -> 0
        }, player.currentPosition.toInt(), localCatalog)
    }
}
