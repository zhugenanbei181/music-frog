package com.musicfrog.infiltrator

import android.app.Activity
import android.os.Bundle
import com.longbridge.nsh.NshView

typealias PlatformActivity = Activity

/** The official Android view runs the same Rust App as the desktop product. */
class NshActivity : NativeSurfaceActivity() {
    private lateinit var surface: NshView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        surface = NshView(this)
        surface.addOnLayoutChangeListener { _, left, top, right, bottom, _, _, _, _ ->
            if (right > left && bottom > top) {
                nativeHost?.onSurfaceChanged(right - left, bottom - top)
            }
        }
        nativeHost?.onSurfaceCreated()
        setContentView(surface)
        surface.runRustApp("shell")
    }

    @Deprecated("Forward pre-Android 13 back events to the NSH navigation stack")
    override fun onBackPressed() {
        if (!surface.handleBack()) {
            @Suppress("DEPRECATION")
            super.onBackPressed()
        }
    }

    override fun onDestroy() {
        surface.destroy()
        nativeHost?.onSurfaceDestroyed()
        super.onDestroy()
    }
}
