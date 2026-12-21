package dev.ytmrs.ytm_android

import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.util.Log
import android.webkit.CookieManager
import java.nio.charset.StandardCharsets
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Rust <-> Kotlin bridge for YouTube Music Google sign-in and Keystore-backed
 * session persistence.
 *
 * Captured cookies and serialized sessions are never logged.
 */
object SignInBridge {
    private const val TAG = "YtmSignInBridge"
    private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
    private const val KEY_ALIAS = "dev.ytmrs.ytm_android.session_key"
    private const val PREFS_NAME = "ytm_session_vault"
    private const val PREF_SESSION = "session_blob"
    private const val GCM_TAG_BITS = 128

    const val OK = 0
    const val ERROR_START_FAILED = -1

    const val KIND_COOKIE = 0
    const val KIND_CANCELLED = 1
    const val KIND_FAILED = 2

    private val mainHandler = Handler(Looper.getMainLooper())

    @JvmStatic
    external fun nativeOnSignInResult(kind: Int, payload: String)

    @JvmStatic
    fun startSignIn(context: Context): Int {
        return try {
            val intent = Intent(context, SignInActivity::class.java)
            if (context !is android.app.Activity) {
                intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
            OK
        } catch (error: Exception) {
            Log.w(TAG, "Failed to launch SignInActivity: ${error.javaClass.simpleName}")
            ERROR_START_FAILED
        }
    }

    @JvmStatic
    fun clearWebCookies(context: Context) {
        mainHandler.post {
            try {
                val manager = CookieManager.getInstance()
                manager.removeAllCookies(null)
                manager.flush()
            } catch (error: Exception) {
                Log.w(TAG, "Failed to clear WebView cookies: ${error.javaClass.simpleName}")
            }
        }
    }

    @JvmStatic
    fun saveSession(context: Context, json: String): Boolean {
        if (json.isEmpty()) {
            clearSession(context)
            return true
        }
        return try {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
            val iv = cipher.iv
            val ciphertext = cipher.doFinal(json.toByteArray(StandardCharsets.UTF_8))
            val encoded =
                Base64.encodeToString(iv, Base64.NO_WRAP) +
                    ":" +
                    Base64.encodeToString(ciphertext, Base64.NO_WRAP)
            context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                .edit()
                .putString(PREF_SESSION, encoded)
                .apply()
            true
        } catch (error: Exception) {
            Log.w(TAG, "Failed to seal session: ${error.javaClass.simpleName}")
            false
        }
    }

    @JvmStatic
    fun loadSession(context: Context): String? {
        val encoded = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getString(PREF_SESSION, null)
            ?: return null
        val parts = encoded.split(':', limit = 2)
        if (parts.size != 2) {
            clearSession(context)
            return null
        }
        return try {
            val iv = Base64.decode(parts[0], Base64.NO_WRAP)
            val ciphertext = Base64.decode(parts[1], Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateKey(), GCMParameterSpec(GCM_TAG_BITS, iv))
            String(cipher.doFinal(ciphertext), StandardCharsets.UTF_8)
        } catch (error: Exception) {
            Log.w(TAG, "Failed to unseal session; clearing vault: ${error.javaClass.simpleName}")
            clearSession(context)
            null
        }
    }

    @JvmStatic
    fun clearSession(context: Context) {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .remove(PREF_SESSION)
            .apply()
    }

    internal fun reportCookie(cookie: String) {
        mainHandler.post { nativeOnSignInResult(KIND_COOKIE, cookie) }
    }

    internal fun reportCancelled() {
        mainHandler.post { nativeOnSignInResult(KIND_CANCELLED, "") }
    }

    internal fun reportFailed(message: String) {
        mainHandler.post { nativeOnSignInResult(KIND_FAILED, message) }
    }

    private fun getOrCreateKey(): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
        val existing = keyStore.getKey(KEY_ALIAS, null) as? SecretKey
        if (existing != null) {
            return existing
        }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        generator.init(spec)
        return generator.generateKey()
    }
}
