package dev.ytmrs.ytm_android

import android.app.PendingIntent
import android.content.Intent
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import org.json.JSONArray
import org.json.JSONObject

/**
 * Authoritative Android playback owner.
 *
 * Media3's [MediaSessionService] owns the ExoPlayer, publishes the media
 * notification / lock-screen controls, handles media-button and Bluetooth
 * transport commands, and keeps audio running while the activity is stopped
 * or the screen is locked. The service handles audio focus and noisy-device
 * events through ExoPlayer, and reports a throttled JSON snapshot to Rust.
 *
 * It plays both the bundled synthesized test tones and resolved anonymous
 * YouTube Music audio streams (progressive WebM/Opus or MP4/AAC, or HLS AAC
 * playlists when the progressive URLs are cut off). Stream URLs arrive only as
 * command input and are never included in snapshots or logs.
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private var player: ExoPlayer? = null
    private var mediaSession: MediaSession? = null
    private var playbackError: PlaybackException? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private var audioManager: AudioManager? = null

    private val positionTicker = object : Runnable {
        override fun run() {
            emitSnapshot()
            if (player?.isPlaying == true) {
                mainHandler.postDelayed(this, POSITION_INTERVAL_MS)
            }
        }
    }

    private val audioDeviceCallback = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
            emitSnapshot()
        }

        override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
            emitSnapshot()
        }
    }

    private val playerListener = object : Player.Listener {
        override fun onPlaybackStateChanged(playbackState: Int) {
            if (playbackState == Player.STATE_BUFFERING || playbackState == Player.STATE_READY) {
                playbackError = null
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            playbackError = error
        }

        override fun onEvents(player: Player, events: Player.Events) {
            if (events.containsAny(
                    Player.EVENT_PLAYBACK_STATE_CHANGED,
                    Player.EVENT_PLAY_WHEN_READY_CHANGED,
                    Player.EVENT_IS_PLAYING_CHANGED,
                    Player.EVENT_MEDIA_ITEM_TRANSITION,
                    Player.EVENT_POSITION_DISCONTINUITY,
                    Player.EVENT_PLAYER_ERROR,
                    Player.EVENT_REPEAT_MODE_CHANGED,
                    Player.EVENT_SHUFFLE_MODE_ENABLED_CHANGED,
                    Player.EVENT_TIMELINE_CHANGED,
                    Player.EVENT_MEDIA_METADATA_CHANGED,
                )
            ) {
                emitSnapshot()
                updatePositionTicker()
            }
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            updatePositionTicker()
        }
    }

    override fun onCreate() {
        super.onCreate()
        isRunning = true

        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()

        val httpDataSourceFactory = DefaultHttpDataSource.Factory()
            .setUserAgent(STREAM_USER_AGENT)
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(15_000)
            .setReadTimeoutMs(20_000)
        val dataSourceFactory = DefaultDataSource.Factory(this, httpDataSourceFactory)
        val mediaSourceFactory = DefaultMediaSourceFactory(dataSourceFactory)

        val exoPlayer = ExoPlayer.Builder(this)
            .setMediaSourceFactory(mediaSourceFactory)
            .setAudioAttributes(audioAttributes, /* handleAudioFocus = */ true)
            .setHandleAudioBecomingNoisy(true)
            // Remote streams need the CPU wake lock and the high-performance
            // Wi-Fi lock while the screen is off; otherwise Wi-Fi may sleep
            // and the stream stalls.
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        exoPlayer.addListener(playerListener)
        player = exoPlayer

        val launchIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val sessionActivity = PendingIntent.getActivity(
            this,
            0,
            launchIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val session = MediaSession.Builder(this, exoPlayer)
            .setId(SESSION_ID)
            .setSessionActivity(sessionActivity)
            .build()
        mediaSession = session
        // Register the session with the service so Media3 creates the media
        // notification and promotes playback to a foreground service even when
        // playback is started by our own Intent rather than a MediaController.
        addSession(session)

        audioManager = getSystemService(AUDIO_SERVICE) as? AudioManager
        audioManager?.registerAudioDeviceCallback(audioDeviceCallback, mainHandler)
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? =
        mediaSession

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action
        when (action) {
            ACTION_PLAY_QUEUE -> {
                playQueue(intent.getStringExtra(EXTRA_QUEUE_JSON))
                return START_NOT_STICKY
            }
            ACTION_INSERT_NEXT -> {
                insertNext(intent.getStringExtra(EXTRA_QUEUE_JSON))
                return START_NOT_STICKY
            }
            ACTION_APPEND_TO_QUEUE -> {
                appendToQueue(intent.getStringExtra(EXTRA_QUEUE_JSON))
                return START_NOT_STICKY
            }
            ACTION_JUMP_TO -> {
                val index = intent.getIntExtra(EXTRA_QUEUE_INDEX, -1)
                val exoPlayer = player
                if (exoPlayer != null && index in 0 until exoPlayer.mediaItemCount) {
                    exoPlayer.seekTo(index, 0L)
                    exoPlayer.play()
                    emitSnapshot()
                    updatePositionTicker()
                }
                return START_NOT_STICKY
            }
            ACTION_PLAY -> {
                player?.play()
                emitSnapshot()
                return START_NOT_STICKY
            }
            ACTION_PAUSE -> {
                player?.pause()
                emitSnapshot()
                return START_NOT_STICKY
            }
            ACTION_SEEK -> {
                val positionMs = intent.getLongExtra(EXTRA_POSITION_MS, 0L).coerceAtLeast(0L)
                player?.seekTo(positionMs)
                emitSnapshot()
                return START_NOT_STICKY
            }
            ACTION_NEXT -> {
                player?.seekToNext()
                emitSnapshot()
                return START_NOT_STICKY
            }
            ACTION_PREVIOUS -> {
                player?.seekToPrevious()
                emitSnapshot()
                return START_NOT_STICKY
            }
            ACTION_SET_REPEAT -> {
                val mode = when (intent.getIntExtra(EXTRA_REPEAT_MODE, 0)) {
                    1 -> Player.REPEAT_MODE_ONE
                    2 -> Player.REPEAT_MODE_ALL
                    else -> Player.REPEAT_MODE_OFF
                }
                player?.repeatMode = mode
                emitSnapshot()
                return START_NOT_STICKY
            }
            ACTION_SET_SHUFFLE -> {
                player?.shuffleModeEnabled = intent.getBooleanExtra(EXTRA_SHUFFLE, false)
                emitSnapshot()
                return START_NOT_STICKY
            }
            ACTION_STOP -> {
                stopPlayback()
                return START_NOT_STICKY
            }
        }
        return super.onStartCommand(intent, flags, startId)
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Media3's default only keeps the service when the player is
        // actively outputting audio. Keep it whenever the user still intends
        // playback, including while buffering, so dismissing the task does
        // not stop a stream that is waiting for network data. Paused or
        // finished players fall through to the default cleanup.
        val exoPlayer = player
        val keepPlayback = exoPlayer != null &&
            exoPlayer.playWhenReady &&
            exoPlayer.mediaItemCount > 0 &&
            exoPlayer.playbackState != Player.STATE_IDLE &&
            exoPlayer.playbackState != Player.STATE_ENDED
        if (!keepPlayback) {
            super.onTaskRemoved(rootIntent)
        }
    }

    override fun onDestroy() {
        mainHandler.removeCallbacks(positionTicker)
        audioManager?.unregisterAudioDeviceCallback(audioDeviceCallback)
        audioManager = null

        val session = mediaSession
        mediaSession = null
        session?.release()
        val exoPlayer = player
        player = null
        if (exoPlayer != null) {
            exoPlayer.removeListener(playerListener)
            exoPlayer.release()
        }
        isRunning = false
        emitIdleSnapshot()
        super.onDestroy()
    }

    private fun playQueue(itemsJson: String?) {
        val exoPlayer = player ?: return
        val sources = try {
            parseQueueSources(itemsJson)
        } catch (error: Exception) {
            // Never log the payload: it contains stream URLs.
            emitErrorSnapshot("Could not load track", false)
            return
        }
        if (sources.isEmpty()) {
            emitErrorSnapshot("Could not load track", false)
            return
        }
        playbackError = null
        exoPlayer.setMediaSources(sources, 0, 0L)
        exoPlayer.prepare()
        exoPlayer.play()
        emitSnapshot()
        updatePositionTicker()
    }

    /**
     * Insert resolved sources immediately after the current item. The current
     * media item and playback position are preserved.
     */
    private fun insertNext(itemsJson: String?) {
        val exoPlayer = player ?: return
        val sources = try {
            parseQueueSources(itemsJson)
        } catch (error: Exception) {
            // Never log the payload: it contains stream URLs.
            emitErrorSnapshot("Could not add to the queue", false)
            return
        }
        if (sources.isEmpty()) return
        val insertAt = if (exoPlayer.mediaItemCount == 0) {
            0
        } else {
            (exoPlayer.currentMediaItemIndex + 1).coerceIn(0, exoPlayer.mediaItemCount)
        }
        exoPlayer.addMediaSources(insertAt, sources)
        emitSnapshot()
    }

    /** Append resolved sources without interrupting the current item. */
    private fun appendToQueue(itemsJson: String?) {
        val exoPlayer = player ?: return
        val sources = try {
            parseQueueSources(itemsJson)
        } catch (error: Exception) {
            // Never log the payload: it contains stream URLs.
            emitErrorSnapshot("Could not add to the queue", false)
            return
        }
        if (sources.isEmpty()) return
        exoPlayer.addMediaSources(exoPlayer.mediaItemCount, sources)
        emitSnapshot()
    }

    private fun parseQueueSources(itemsJson: String?): List<MediaSource> {
        if (itemsJson.isNullOrBlank()) return emptyList()
        val array = JSONArray(itemsJson)
        val sources = ArrayList<MediaSource>(array.length())
        for (index in 0 until array.length()) {
            val obj = array.getJSONObject(index)
            val metadata = MediaMetadata.Builder()
                .setTitle(obj.optString("title", ""))
                .setArtist(obj.optString("artist", ""))
            if (!obj.isNull("album")) {
                val album = obj.optString("album", "")
                if (album.isNotEmpty()) metadata.setAlbumTitle(album)
            }
            if (!obj.isNull("duration_ms")) {
                val durationMs = obj.optLong("duration_ms", 0L)
                if (durationMs > 0L) metadata.setDurationMs(durationMs)
            }
            val url = obj.getString("url")
            val mimeType = if (!obj.isNull("mime_type")) obj.optString("mime_type", "") else ""
            val builder = MediaItem.Builder()
                .setMediaId(obj.getString("id"))
                .setUri(url)
                .setMediaMetadata(metadata.build())
            if (mimeType.isNotEmpty()) builder.setMimeType(mimeType)
            // Each resolved stream is fetched with the user agent of the
            // InnerTube client that produced it (visionOS normally, iOS
            // Producer for Made-for-Kids fallback).
            val userAgent = if (!obj.isNull("user_agent")) {
                obj.optString("user_agent", "").ifEmpty { STREAM_USER_AGENT }
            } else {
                STREAM_USER_AGENT
            }
            val httpFactory = DefaultHttpDataSource.Factory()
                .setUserAgent(userAgent)
                .setAllowCrossProtocolRedirects(true)
                .setConnectTimeoutMs(15_000)
                .setReadTimeoutMs(20_000)
            val dataSourceFactory = DefaultDataSource.Factory(this, httpFactory)
            val item = builder.build()
            val isHls = mimeType.equals("application/x-mpegURL", ignoreCase = true) ||
                mimeType.equals("application/vnd.apple.mpegurl", ignoreCase = true) ||
                Uri.parse(url).path?.endsWith(".m3u8", ignoreCase = true) == true
            val source = if (isHls) {
                HlsMediaSource.Factory(dataSourceFactory).createMediaSource(item)
            } else {
                ProgressiveMediaSource.Factory(dataSourceFactory).createMediaSource(item)
            }
            sources.add(source)
        }
        return sources
    }

    private fun emitErrorSnapshot(message: String, retryable: Boolean) {
        val snapshot = JSONObject()
            .put("status", "error")
            .put("current", JSONObject.NULL)
            .put("position_ms", 0L)
            .put("duration_ms", JSONObject.NULL)
            .put("buffered_ms", JSONObject.NULL)
            .put("queue", JSONArray())
            .put("current_index", JSONObject.NULL)
            .put("repeat", "off")
            .put("shuffle", false)
            .put("error", JSONObject().put("message", message).put("retryable", retryable))
            .put("audio_route", currentAudioRoute() ?: JSONObject.NULL)
        PlaybackBridge.deliverSnapshot(snapshot.toString())
    }

    private fun stopPlayback() {
        mainHandler.removeCallbacks(positionTicker)
        playbackError = null
        val exoPlayer = player
        if (exoPlayer != null) {
            exoPlayer.stop()
            exoPlayer.clearMediaItems()
        }
        val session = mediaSession
        mediaSession = null
        session?.release()
        stopForeground(STOP_FOREGROUND_REMOVE)
        emitIdleSnapshot()
        stopSelf()
    }

    private fun updatePositionTicker() {
        mainHandler.removeCallbacks(positionTicker)
        if (player?.isPlaying == true) {
            mainHandler.postDelayed(positionTicker, POSITION_INTERVAL_MS)
        }
    }

    private fun emitSnapshot() {
        val exoPlayer = player ?: return
        val error = playbackError
        val currentItem = if (exoPlayer.mediaItemCount > 0) {
            exoPlayer.getMediaItemAt(exoPlayer.currentMediaItemIndex.coerceAtLeast(0))
        } else {
            null
        }
        val status = when {
            error != null -> "error"
            exoPlayer.playbackState == Player.STATE_IDLE -> "idle"
            exoPlayer.playbackState == Player.STATE_BUFFERING ->
                if (exoPlayer.playWhenReady && exoPlayer.currentPosition > 0L) "buffering" else "loading"
            exoPlayer.playbackState == Player.STATE_READY ->
                if (exoPlayer.isPlaying) "playing" else "paused"
            exoPlayer.playbackState == Player.STATE_ENDED -> "ended"
            else -> "idle"
        }
        val durationMs = resolveDurationMs(exoPlayer, currentItem)
        val queue = JSONArray()
        for (index in 0 until exoPlayer.mediaItemCount) {
            queue.put(itemJson(exoPlayer.getMediaItemAt(index)))
        }
        val currentIndex = if (exoPlayer.mediaItemCount > 0 && exoPlayer.currentMediaItemIndex != C.INDEX_UNSET) {
            exoPlayer.currentMediaItemIndex
        } else {
            null
        }
        val snapshot = JSONObject()
            .put("status", status)
            .put("current", currentItem?.let(::itemJson) ?: JSONObject.NULL)
            .put("position_ms", exoPlayer.currentPosition.coerceAtLeast(0L))
            .put("duration_ms", durationMs ?: JSONObject.NULL)
            .put("buffered_ms", resolveBufferedMs(exoPlayer, durationMs) ?: JSONObject.NULL)
            .put("queue", queue)
            .put("current_index", currentIndex ?: JSONObject.NULL)
            .put("repeat", repeatModeName(exoPlayer.repeatMode))
            .put("shuffle", exoPlayer.shuffleModeEnabled)
            .put("error", error?.let(::errorJson) ?: JSONObject.NULL)
            .put("audio_route", currentAudioRoute() ?: JSONObject.NULL)
        PlaybackBridge.deliverSnapshot(snapshot.toString())
    }

    private fun emitIdleSnapshot() {
        val snapshot = JSONObject()
            .put("status", "idle")
            .put("current", JSONObject.NULL)
            .put("position_ms", 0L)
            .put("duration_ms", JSONObject.NULL)
            .put("buffered_ms", JSONObject.NULL)
            .put("queue", JSONArray())
            .put("current_index", JSONObject.NULL)
            .put("repeat", "off")
            .put("shuffle", false)
            .put("error", JSONObject.NULL)
            .put("audio_route", JSONObject.NULL)
        PlaybackBridge.deliverSnapshot(snapshot.toString())
    }

    private fun itemJson(item: MediaItem): JSONObject {
        val metadata = item.mediaMetadata
        return JSONObject()
            .put("id", item.mediaId)
            .put("title", metadata.title?.toString() ?: "")
            .put("artist", metadata.artist?.toString() ?: "")
            .put("album", metadata.albumTitle?.toString() ?: JSONObject.NULL)
            .put("duration_ms", metadata.durationMs?.takeIf { it > 0L } ?: JSONObject.NULL)
    }

    private fun errorJson(error: PlaybackException): JSONObject = JSONObject()
        .put("message", errorMessage(error))
        .put("retryable", isRetryable(error))

    private fun resolveDurationMs(exoPlayer: ExoPlayer, item: MediaItem?): Long? {
        val duration = exoPlayer.duration
        if (duration > 0L && duration != C.TIME_UNSET) {
            return duration
        }
        return item?.mediaMetadata?.durationMs?.takeIf { it > 0L }
    }

    private fun resolveBufferedMs(exoPlayer: ExoPlayer, durationMs: Long?): Long? {
        val buffered = exoPlayer.bufferedPosition
        if (buffered < 0L) return null
        return if (durationMs != null) buffered.coerceAtMost(durationMs) else buffered
    }

    private fun repeatModeName(mode: Int): String = when (mode) {
        Player.REPEAT_MODE_ONE -> "one"
        Player.REPEAT_MODE_ALL -> "all"
        else -> "off"
    }

    /** User-safe error text; never include an exception message or media URL. */
    private fun errorMessage(error: PlaybackException): String = when (error.errorCode) {
        PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND -> "Audio file not found"
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        -> "Network unavailable"
        PlaybackException.ERROR_CODE_DECODING_FAILED,
        PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED,
        PlaybackException.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES,
        -> "Unsupported audio format"
        PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED,
        PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED,
        -> "Audio file could not be read"
        PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS -> "Audio stream was refused"
        else -> "Playback failed"
    }

    private fun isRetryable(error: PlaybackException): Boolean = when (error.errorCode) {
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
        PlaybackException.ERROR_CODE_UNSPECIFIED,
        -> true
        else -> false
    }

    private fun currentAudioRoute(): String? {
        val manager = audioManager ?: return null
        val devices = manager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val names = devices
            .filter { it.isSink && it.type != AudioDeviceInfo.TYPE_TELEPHONY }
            .mapNotNull { routeName(it.type) }
            .distinct()
        return names.joinToString(", ").takeIf { it.isNotEmpty() }
    }

    private fun routeName(type: Int): String? = when (type) {
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> "Speaker"
        AudioDeviceInfo.TYPE_WIRED_HEADSET -> "Wired headset"
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES -> "Wired headphones"
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
        AudioDeviceInfo.TYPE_BLUETOOTH_SCO,
        -> "Bluetooth"
        AudioDeviceInfo.TYPE_USB_HEADSET,
        AudioDeviceInfo.TYPE_USB_DEVICE,
        -> "USB audio"
        AudioDeviceInfo.TYPE_BLE_HEADSET,
        AudioDeviceInfo.TYPE_BLE_SPEAKER,
        -> "Bluetooth LE"
        AudioDeviceInfo.TYPE_HEARING_AID -> "Hearing aid"
        else -> null
    }

    companion object {
        const val ACTION_PLAY_QUEUE = "dev.ytmrs.ytm_android.action.PLAY_QUEUE"
        const val ACTION_INSERT_NEXT = "dev.ytmrs.ytm_android.action.INSERT_NEXT"
        const val ACTION_APPEND_TO_QUEUE = "dev.ytmrs.ytm_android.action.APPEND_TO_QUEUE"
        const val ACTION_JUMP_TO = "dev.ytmrs.ytm_android.action.JUMP_TO"
        const val ACTION_PLAY = "dev.ytmrs.ytm_android.action.PLAY"
        const val ACTION_PAUSE = "dev.ytmrs.ytm_android.action.PAUSE"
        const val ACTION_SEEK = "dev.ytmrs.ytm_android.action.SEEK"
        const val ACTION_NEXT = "dev.ytmrs.ytm_android.action.NEXT"
        const val ACTION_PREVIOUS = "dev.ytmrs.ytm_android.action.PREVIOUS"
        const val ACTION_SET_REPEAT = "dev.ytmrs.ytm_android.action.SET_REPEAT"
        const val ACTION_SET_SHUFFLE = "dev.ytmrs.ytm_android.action.SET_SHUFFLE"
        const val ACTION_STOP = "dev.ytmrs.ytm_android.action.STOP"
        const val EXTRA_POSITION_MS = "position_ms"
        const val EXTRA_QUEUE_JSON = "queue_json"
        const val EXTRA_QUEUE_INDEX = "queue_index"
        const val EXTRA_REPEAT_MODE = "repeat_mode"
        const val EXTRA_SHUFFLE = "shuffle"

        private const val SESSION_ID = "ytm_android_playback_poc"
        private const val POSITION_INTERVAL_MS = 500L

        // visionOS client user agent from upstream ytm-rs; used for stream fetches.
        private const val STREAM_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15"

        @Volatile
        var isRunning: Boolean = false
            private set
    }
}
