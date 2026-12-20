package dev.ytmrs.ytm_android

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import dev.frust.FrustActivity

// Override `nativeLibraryName` / `translucentSurface` to customise the host.
class MainActivity : FrustActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Android 13+ needs runtime permission to show the Media3 playback
        // notification. Playback itself still works when denied; only the
        // notification/lock-screen controls are hidden by the platform.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(
                arrayOf(Manifest.permission.POST_NOTIFICATIONS),
                NOTIFICATION_PERMISSION_REQUEST,
            )
        }
    }

    companion object {
        private const val NOTIFICATION_PERMISSION_REQUEST = 1001
    }
}
