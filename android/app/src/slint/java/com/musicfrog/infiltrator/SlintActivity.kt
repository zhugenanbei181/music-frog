package com.musicfrog.infiltrator

import android.app.NativeActivity
import android.view.SurfaceHolder

typealias PlatformActivity = NativeActivity

/** NativeActivity owns Slint's ANativeWindow; the shared host observes it. */
class SlintActivity : NativeSurfaceActivity() {
    override fun surfaceCreated(holder: SurfaceHolder) {
        super.surfaceCreated(holder)
        nativeHost?.onSurfaceCreated()
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        super.surfaceChanged(holder, format, width, height)
        nativeHost?.onSurfaceChanged(width, height)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        super.surfaceDestroyed(holder)
        nativeHost?.onSurfaceDestroyed()
    }
}
