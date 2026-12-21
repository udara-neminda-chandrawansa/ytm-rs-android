package dev.ytmrs.ytm_android

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView

/**
 * In-app WebView sign-in for Google / YouTube Music.
 *
 * Loads Google's standard YouTube sign-in page, waits until the flow lands on
 * `music.youtube.com` with a `SAPISID` / `__Secure-1PAPISID` cookie, hands the
 * cookie header back to Rust through [SignInBridge], and finishes.
 */
class SignInActivity : Activity() {
    private lateinit var webView: WebView
    private lateinit var progressBar: ProgressBar
    private var finished = false

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#121212"))
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#1E1E1E"))
            val padH = dp(16)
            val padV = dp(10)
            setPadding(padH, padV, padH, padV)
        }

        val title = TextView(this).apply {
            text = "Sign in with Google"
            textSize = 18f
            setTextColor(Color.WHITE)
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }

        val cancelBtn = Button(this).apply {
            text = "Cancel"
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.TRANSPARENT)
            setOnClickListener { cancelAndFinish() }
        }

        topBar.addView(title)
        topBar.addView(cancelBtn)

        progressBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(3))
        }

        webView = WebView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            // Google blocks sign-in in WebViews whose UA includes the "; wv" token.
            settings.userAgentString = settings.userAgentString.replace("; wv)", ")")
        }

        val cookieManager = CookieManager.getInstance()
        cookieManager.setAcceptCookie(true)
        cookieManager.setAcceptThirdPartyCookies(webView, true)

        webView.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                progressBar.progress = newProgress
                progressBar.visibility = if (newProgress in 1..99) View.VISIBLE else View.GONE
            }
        }

        webView.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView?, url: String?) {
                super.onPageFinished(view, url)
                checkSignedIn(url)
            }

            override fun doUpdateVisitedHistory(view: WebView?, url: String?, isReload: Boolean) {
                super.doUpdateVisitedHistory(view, url, isReload)
                checkSignedIn(url)
            }

            override fun onReceivedError(
                view: WebView?,
                request: WebResourceRequest?,
                error: WebResourceError?,
            ) {
                super.onReceivedError(view, request, error)
                if (request?.isForMainFrame == true && !finished) {
                    finished = true
                    SignInBridge.reportFailed("Could not load Google sign-in page")
                    finish()
                }
            }
        }

        root.addView(topBar)
        root.addView(progressBar)
        root.addView(webView)
        setContentView(root)

        webView.loadUrl(SIGN_IN_URL)
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (this::webView.isInitialized && webView.canGoBack()) {
            webView.goBack()
        } else {
            cancelAndFinish()
        }
    }

    override fun onDestroy() {
        if (this::webView.isInitialized) {
            webView.destroy()
        }
        if (!finished && isFinishing) {
            finished = true
            SignInBridge.reportCancelled()
        }
        super.onDestroy()
    }

    private fun cancelAndFinish() {
        if (!finished) {
            finished = true
            SignInBridge.reportCancelled()
        }
        finish()
    }

    private fun checkSignedIn(url: String?) {
        if (finished || url.isNullOrEmpty()) return
        val host = Uri.parse(url).host ?: return
        if (!host.equals("music.youtube.com", ignoreCase = true)) return

        val cookieManager = CookieManager.getInstance()
        val cookies = cookieManager.getCookie("https://music.youtube.com") ?: return
        if (!hasAuthCookie(cookies)) return

        finished = true
        cookieManager.flush()
        SignInBridge.reportCookie(cookies)
        finish()
    }

    private fun hasAuthCookie(cookies: String): Boolean =
        cookies.split(';').any { part ->
            val trimmed = part.trim()
            trimmed.startsWith("SAPISID=") || trimmed.startsWith("__Secure-1PAPISID=")
        }

    private fun dp(value: Int): Int =
        (value * resources.displayMetrics.density).toInt()

    companion object {
        private const val SIGN_IN_URL =
            "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F"
    }
}
