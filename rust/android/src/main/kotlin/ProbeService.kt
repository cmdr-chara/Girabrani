package dev.cmdrchara.girabrani

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import java.util.concurrent.Executors
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.analytics.AnalyticsListener
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import java.nio.ByteBuffer
import java.io.File

@OptIn(UnstableApi::class)
private class StudyProcessor : BaseAudioProcessor() {
    private var resetHistory = true
    private external fun filter(buffer: ByteBuffer, bytes: Int, reset: Boolean, rate: Int, index: Int)

    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        if (inputAudioFormat.encoding != C.ENCODING_PCM_16BIT || inputAudioFormat.channelCount !in 1..2) {
            return AudioProcessor.AudioFormat.NOT_SET
        }
        return AudioProcessor.AudioFormat(inputAudioFormat.sampleRate, 2, C.ENCODING_PCM_16BIT)
    }

    override fun onFlush() {
        resetHistory = true
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val size = inputBuffer.remaining()
        if (size == 0) return
        val mono = inputAudioFormat.channelCount == 1
        val output = replaceOutputBuffer(if (mono) size * 2 else size)
        if (mono) {
            while (inputBuffer.hasRemaining()) {
                val sample = inputBuffer.short
                output.putShort(sample).putShort(sample)
            }
        } else {
            output.put(inputBuffer)
        }
        filter(output, output.position(), resetHistory, inputAudioFormat.sampleRate, PlaybackOptions.trackIndex)
        resetHistory = false
        output.flip()
    }
}

/** Runs on the service player's looper, independently of controller binding. */
@OptIn(UnstableApi::class)
internal object PlaybackOptions : Player.Listener {
    @Volatile var trackIndex = 0
        private set
    private val main = Handler(Looper.getMainLooper())
    private var player: ExoPlayer? = null
    private var stopAt = -1
    private var speed = 1f
    private var repeatMode = Player.REPEAT_MODE_OFF
    private val pause = Runnable { player?.pause() }
    private val covers = Executors.newSingleThreadExecutor()
    private var artworkRevision = 0L
    private var illustratedSlot = C.INDEX_UNSET

    fun bind(active: ExoPlayer?) {
        artworkRevision++
        illustratedSlot = C.INDEX_UNSET
        player?.removeListener(this)
        player = active
        active?.addListener(this)
        active?.repeatMode = repeatMode
        active?.setPlaybackSpeed(speed)
    }

    fun tempo(percent: Int) {
        main.post {
            speed = percent.coerceIn(50, 200) / 100f
            player?.setPlaybackSpeed(speed)
        }
    }

    fun pauseAfter(index: Int) {
        main.post {
            stopAt = index
            updatePause()
        }
    }

    private fun updatePause() {
        val active = player ?: return
        active.setPauseAtEndOfMediaItems(stopAt >= 0 && active.currentMediaItem?.trackIndex() == stopAt)
    }

    override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
        trackIndex = mediaItem?.trackIndex() ?: 0
        updatePause()
        // Defer playlist edits until Media3 has finished notifying listeners.
        main.post { refreshArtwork() }
    }

    fun refreshArtwork() {
        val active = player ?: return
        val revision = ++artworkRevision
        val slot = active.currentMediaItemIndex
        // Retain only the current thumbnail, even after playing a long queue.
        if (illustratedSlot != slot && illustratedSlot in 0 until active.mediaItemCount) {
            val old = active.getMediaItemAt(illustratedSlot)
            if (old.mediaMetadata.artworkData != null) {
                val metadata = old.mediaMetadata.buildUpon().setArtworkData(null, null).build()
                active.replaceMediaItem(illustratedSlot, old.buildUpon().setMediaMetadata(metadata).build())
            }
            illustratedSlot = C.INDEX_UNSET
        }
        val item = active.currentMediaItem ?: return
        val index = item.trackIndex() ?: return
        covers.execute {
            val data = AudioHost.artwork(index, item.mediaId.startsWith(LOCAL_PREFIX)) ?: return@execute
            main.post {
                if (revision != artworkRevision || active.currentMediaItemIndex != slot) return@post
                val current = active.currentMediaItem ?: return@post
                if (current.mediaId != item.mediaId || current.mediaMetadata.artworkData.contentEquals(data)) return@post
                val metadata = current.mediaMetadata.buildUpon()
                    .setArtworkData(data, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
                    .build()
                illustratedSlot = slot
                active.replaceMediaItem(slot, current.buildUpon().setMediaMetadata(metadata).build())
            }
        }
    }

    override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
        if (reason != Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM || stopAt < 0) return
        stopAt = -1
        updatePause()
        val active = player ?: return
        if (active.hasNextMediaItem()) active.seekToNextMediaItem() else active.seekTo(0L)
    }

    fun repeat(mode: Int) {
        main.post {
            repeatMode = when (mode) {
                1 -> Player.REPEAT_MODE_ALL
                2 -> Player.REPEAT_MODE_ONE
                else -> Player.REPEAT_MODE_OFF
            }
            player?.repeatMode = repeatMode
        }
    }

    fun sleepTimer(seconds: Int) {
        main.post {
            main.removeCallbacks(pause)
            if (seconds > 0) main.postDelayed(pause, seconds * 1000L)
        }
    }
}

@OptIn(UnstableApi::class)
class ProbeService : MediaSessionService(), AnalyticsListener {
    private fun localItem(id: String): MediaItem? {
        val index = id.removePrefix(LOCAL_PREFIX).toIntOrNull() ?: return null
        val (path, title, artist, album) = AudioHost.localTrack(index) ?: return null
        return MediaItem.Builder()
            .setMediaId(id)
            .setUri(Uri.fromFile(File(path)))
            .setMediaMetadata(MediaMetadata.Builder().setTitle(title).setArtist(artist).setAlbumTitle(album).build())
            .build()
    }

    private lateinit var session: MediaSession

    override fun onCreate() {
        super.onCreate()
        val renderers = object : DefaultRenderersFactory(this) {
            override fun buildAudioSink(
                context: Context,
                enableFloatOutput: Boolean,
                enableAudioTrackPlaybackParams: Boolean,
            ): AudioSink = DefaultAudioSink.Builder(context)
                .setEnableFloatOutput(enableFloatOutput)
                .setEnableAudioTrackPlaybackParams(enableAudioTrackPlaybackParams)
                .setAudioProcessors(arrayOf(StudyProcessor()))
                .build()
        }
        val player = ExoPlayer.Builder(this, renderers)
            .setAudioAttributes(AudioAttributes.DEFAULT, true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_LOCAL)
            .build()
        player.addAnalyticsListener(this)
        val clips = intArrayOf(
            R.raw.study_0, R.raw.study_1, R.raw.study_2, R.raw.study_3,
            R.raw.study_4, R.raw.study_5, R.raw.study_6, R.raw.study_7,
        )
        val album = resources.openRawResource(R.raw.album).bufferedReader().use { it.readLines() }
        PlaybackOptions.bind(player)
        val tracks = album.mapIndexed { index, line ->
            val (title, artist) = line.split('\t')
            MediaItem.Builder()
                .setMediaId(index.toString())
                .setUri(Uri.parse("android.resource://$packageName/${clips[index]}"))
                .setMediaMetadata(MediaMetadata.Builder().setTitle(title).setArtist(artist).build())
                .build()
        }
        player.setMediaItems(tracks)
        // The controller sends stable catalog IDs. Only the service resolves playable URIs.
        session = MediaSession.Builder(this, player).setCallback(object : MediaSession.Callback {
            override fun onAddMediaItems(
                mediaSession: MediaSession,
                controller: MediaSession.ControllerInfo,
                mediaItems: List<MediaItem>,
            ): ListenableFuture<List<MediaItem>> {
                val resolved = mediaItems.map { item ->
                    val track = if (item.mediaId.startsWith(LOCAL_PREFIX)) localItem(item.mediaId)
                        else item.mediaId.toIntOrNull()?.let(tracks::getOrNull)
                    track ?: return Futures.immediateFailedFuture(IllegalArgumentException("Unknown track"))
                }
                return Futures.immediateFuture(resolved)
            }
        }).build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession = session

    override fun onAudioUnderrun(
        eventTime: AnalyticsListener.EventTime,
        bufferSize: Int,
        bufferSizeMs: Long,
        elapsedSinceLastFeedMs: Long,
    ) {
        Log.w("Girabrani", "underrun at ${eventTime.realtimeMs} ms, gap $elapsedSinceLastFeedMs ms")
    }

    override fun onDestroy() {
        PlaybackOptions.bind(null)
        session.player.release()
        session.release()
        super.onDestroy()
    }
}
