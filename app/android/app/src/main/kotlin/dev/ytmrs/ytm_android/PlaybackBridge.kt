package dev.ytmrs.ytm_android

import android.content.Context
import android.content.Intent
import android.util.Log

/**
 * Thin, non-blocking Rust -> Kotlin command bridge for the playback proof of
 * concept.
 *
 * Every command posts an explicit [Intent] to [PlaybackService]; the service
 * owns the ExoPlayer and MediaSession, so commands coming from the Rust UI and
 * transport controls from the notification/lock screen/headset all drive the
 * same authoritative player. Commands return immediately and state changes are
 * reported back to Rust through [nativeOnState] with a JSON snapshot.
 *
 * This class deliberately exposes no stream URL or credential; the proof of
 * concept only plays bundled synthesized test tones.
 */
object PlaybackBridge {
    private const val TAG = "YtmPlaybackBridge"

    /** Command accepted; the service will apply it on the main looper. */
    const val OK = 0

    /** The host context could not start the service (for example, a platform restriction). */
    const val ERROR_START_FAILED = -1

    /** The service is not running; only [startTestQueue] may start it. */
    const val ERROR_NOT_RUNNING = -2

    /** Kotlin -> Rust snapshot callback, implemented by the Rust JNI export. */
    @JvmStatic
    external fun nativeOnState(snapshotJson: String)

    @JvmStatic
    fun startTestQueue(context: Context): Int =
        send(context, PlaybackService.ACTION_START_TEST_QUEUE, startService = true)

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
    ): Int {
        if (!startService && !PlaybackService.isRunning) {
            return ERROR_NOT_RUNNING
        }
        return try {
            val intent = Intent(context, PlaybackService::class.java).setAction(action)
            if (action == PlaybackService.ACTION_SEEK) {
                intent.putExtra(PlaybackService.EXTRA_POSITION_MS, positionMs)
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
