package dev.ytmrs.ytm_android

import android.content.Context
import android.content.Intent
import android.util.Log
import org.json.JSONArray

/**
 * Thin, non-blocking Rust -> Kotlin command bridge.
 *
 * Every command posts an explicit [Intent] to [PlaybackService]; the service
 * owns the ExoPlayer and MediaSession, so commands coming from the Rust UI and
 * transport controls from the notification/lock screen/headset all drive the
 * same authoritative player. Commands return immediately and state changes are
 * reported back to Rust through [nativeOnState] with a JSON snapshot.
 *
 * Resolved stream URLs are passed only inside [playQueue]'s command payload
 * and are never logged.
 */
object PlaybackBridge {
    private const val TAG = "YtmPlaybackBridge"

    /** Command accepted; the service will apply it on the main looper. */
    const val OK = 0

    /** The host context could not start the service (for example, a platform restriction). */
    const val ERROR_START_FAILED = -1

    /** The service is not running; only [playQueue] may start it. */
    const val ERROR_NOT_RUNNING = -2

    /** The queue payload was empty or malformed. */
    const val ERROR_INVALID_QUEUE = -3

    /** Kotlin -> Rust snapshot callback, implemented by the Rust JNI export. */
    @JvmStatic
    external fun nativeOnState(snapshotJson: String)

    @JvmStatic
    fun playQueue(context: Context, itemsJson: String): Int {
        val count = try {
            JSONArray(itemsJson).length()
        } catch (error: Exception) {
            0
        }
        if (count <= 0) {
            return ERROR_INVALID_QUEUE
        }
        return send(
            context,
            PlaybackService.ACTION_PLAY_QUEUE,
            startService = true,
            queueJson = itemsJson,
        )
    }

    @JvmStatic
    fun insertNext(context: Context, itemsJson: String): Int {
        if (invalidQueue(itemsJson)) return ERROR_INVALID_QUEUE
        return send(
            context,
            PlaybackService.ACTION_INSERT_NEXT,
            startService = false,
            queueJson = itemsJson,
        )
    }

    @JvmStatic
    fun appendToQueue(context: Context, itemsJson: String): Int {
        if (invalidQueue(itemsJson)) return ERROR_INVALID_QUEUE
        return send(
            context,
            PlaybackService.ACTION_APPEND_TO_QUEUE,
            startService = false,
            queueJson = itemsJson,
        )
    }

    @JvmStatic
    fun jumpTo(context: Context, index: Int): Int {
        if (index < 0) return ERROR_INVALID_QUEUE
        return send(
            context,
            PlaybackService.ACTION_JUMP_TO,
            startService = false,
            queueIndex = index,
        )
    }

    @JvmStatic
    fun play(context: Context): Int =
        send(context, PlaybackService.ACTION_PLAY, startService = false)

    @JvmStatic
    fun pause(context: Context): Int =
        send(context, PlaybackService.ACTION_PAUSE, startService = false)

    @JvmStatic
    fun seekTo(context: Context, positionMs: Long): Int =
        send(
            context,
            PlaybackService.ACTION_SEEK,
            startService = false,
            positionMs = positionMs.coerceAtLeast(0L),
        )

    @JvmStatic
    fun next(context: Context): Int =
        send(context, PlaybackService.ACTION_NEXT, startService = false)

    @JvmStatic
    fun previous(context: Context): Int =
        send(context, PlaybackService.ACTION_PREVIOUS, startService = false)

    @JvmStatic
    fun setRepeat(context: Context, mode: Int): Int =
        send(
            context,
            PlaybackService.ACTION_SET_REPEAT,
            startService = false,
            repeatMode = mode,
        )

    @JvmStatic
    fun setShuffle(context: Context, enabled: Boolean): Int =
        send(
            context,
            PlaybackService.ACTION_SET_SHUFFLE,
            startService = false,
            shuffle = enabled,
        )

    @JvmStatic
    fun stop(context: Context): Int {
        if (!PlaybackService.isRunning) {
            return OK
        }
        return send(context, PlaybackService.ACTION_STOP, startService = false)
    }

    private fun send(
        context: Context,
        action: String,
        startService: Boolean,
        positionMs: Long = 0L,
        queueJson: String? = null,
        queueIndex: Int? = null,
        repeatMode: Int? = null,
        shuffle: Boolean? = null,
    ): Int {
        if (!startService && !PlaybackService.isRunning) {
            return ERROR_NOT_RUNNING
        }
        return try {
            val intent = Intent(context, PlaybackService::class.java).setAction(action)
            if (action == PlaybackService.ACTION_SEEK) {
                intent.putExtra(PlaybackService.EXTRA_POSITION_MS, positionMs)
            }
            if ((action == PlaybackService.ACTION_PLAY_QUEUE ||
                    action == PlaybackService.ACTION_INSERT_NEXT ||
                    action == PlaybackService.ACTION_APPEND_TO_QUEUE) && queueJson != null) {
                intent.putExtra(PlaybackService.EXTRA_QUEUE_JSON, queueJson)
            }
            if (action == PlaybackService.ACTION_JUMP_TO && queueIndex != null) {
                intent.putExtra(PlaybackService.EXTRA_QUEUE_INDEX, queueIndex)
            }
            if (action == PlaybackService.ACTION_SET_REPEAT && repeatMode != null) {
                intent.putExtra(PlaybackService.EXTRA_REPEAT_MODE, repeatMode)
            }
            if (action == PlaybackService.ACTION_SET_SHUFFLE && shuffle != null) {
                intent.putExtra(PlaybackService.EXTRA_SHUFFLE, shuffle)
            }
            // The UI is in the foreground when it issues commands; Media3 promotes
            // the service to a mediaPlayback foreground service once playback starts.
            context.startService(intent)
            OK
        } catch (error: RuntimeException) {
            Log.w(TAG, "Could not send playback command: ${error.javaClass.simpleName}")
            ERROR_START_FAILED
        }
    }

    private fun invalidQueue(itemsJson: String): Boolean {
        val count = try {
            JSONArray(itemsJson).length()
        } catch (error: Exception) {
            0
        }
        return count <= 0
    }

    /** Deliver a snapshot to Rust without letting a callback failure crash the service. */
    internal fun deliverSnapshot(snapshotJson: String) {
        try {
            nativeOnState(snapshotJson)
        } catch (error: Throwable) {
            // Never log the snapshot body; metadata is not secret, but keep the log minimal.
            Log.w(TAG, "Playback state callback failed: ${error.javaClass.simpleName}")
        }
    }
}
