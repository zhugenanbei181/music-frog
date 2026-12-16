package com.musicfrog.infiltrator

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Configuration
import android.net.VpnService
import android.os.Bundle
import android.util.Log
import android.widget.Toast
import androidx.core.content.ContextCompat
import infiltrator_android.AndroidControlIntent
import infiltrator_android.FfiErrorCode
import infiltrator_android.FfiStatus
import infiltrator_android.VpnAuthorizationResult
import infiltrator_android.androidControl
import infiltrator_android.vpnAuthorizationResult
import kotlinx.coroutines.runBlocking

/**
 * Shared Android UI process. Each flavor supplies its own PlatformActivity:
 * the NSH view embeds in Activity, Slint needs the system NativeActivity.
 * Both receive the same consent callbacks and bind to the sole :vpn owner.
 */
abstract class NativeSurfaceActivity : PlatformActivity() {
    private var vpnBinding: VpnServiceBinding? = null

    protected var nativeHost: NativeHostAdapter? = null
        private set

    private var pendingControlIntent: AndroidControlIntent? = null
    private lateinit var vpnAuthorizationFlow: AndroidVpnAuthorizationFlow

    private val vpnAuthorizationReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val command = readControlIntent(intent) ?: return
            when (command) {
                AndroidControlIntent.START_PROXY -> requestControl(command)

                AndroidControlIntent.STOP_PROXY,
                AndroidControlIntent.RESUME_KERNEL,
                AndroidControlIntent.PAUSE_KERNEL,
                AndroidControlIntent.RESTART_KERNEL,
                ->
                    Log.w(TAG, "unexpected host authorization request: $command")
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        vpnAuthorizationFlow = AndroidVpnAuthorizationFlow(
            SurfaceAuthorizationHost(),
            savedVpnAuthorizationFlowState(savedInstanceState),
        )
        handleControlIntent(intent)
        // The `:vpn` process owns the service; this UI process only binds to it.
        vpnBinding = VpnServiceBinding(this, AndroidVpnServiceBindingLog).also { it.bind() }
        nativeHost = NativeHostAdapter(this).also { it.attach() }
    }

    override fun onStart() {
        super.onStart()
        ContextCompat.registerReceiver(
            this,
            vpnAuthorizationReceiver,
            IntentFilter(VpnAuthorizationBroadcast.ACTION),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
    }

    override fun onStop() {
        unregisterReceiver(vpnAuthorizationReceiver)
        super.onStop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleControlIntent(intent)
        dispatchPendingControlIntent()
    }

    override fun onPostResume() {
        super.onPostResume()
        dispatchPendingControlIntent()
    }

    // The platform result adapter for both Android launchers only
    // adapts its platform result into the shared typed authorization flow.
    @Deprecated("Platform result adapter for the shared VPN authorization flow")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != VPN_CONSENT_REQUEST) return
        vpnAuthorizationFlow.onVpnConsentPromptReturned()
    }

    // NativeActivity does not implement ComponentActivity's Activity Result
    // registry, so this platform callback forwards into the same shared flow.
    @Deprecated("Platform permission adapter for the shared VPN authorization flow")
    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode != NOTIFICATION_PERMISSION_REQUEST) return
        vpnAuthorizationFlow.onNotificationPermissionPromptReturned(
            AndroidNotificationPermission.fromPermissionResults(grantResults),
        )
    }

    private fun readControlIntent(intent: Intent): AndroidControlIntent? =
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.TIRAMISU) {
            intent.getSerializableExtra(
                AndroidControlIntentWire.EXTRA,
                AndroidControlIntent::class.java,
            )
        } else {
            @Suppress("DEPRECATION")
            intent.getSerializableExtra(AndroidControlIntentWire.EXTRA)
                as? AndroidControlIntent
        }

    private fun handleControlIntent(intent: Intent?) {
        pendingControlIntent = intent?.let(::readControlIntent)
    }

    private fun dispatchPendingControlIntent() {
        val command = pendingControlIntent ?: return
        pendingControlIntent = null
        requestControl(command)
    }

    private fun requestControl(command: AndroidControlIntent) {
        when (command) {
            AndroidControlIntent.START_PROXY -> vpnAuthorizationFlow.requestStart()

            AndroidControlIntent.STOP_PROXY,
            AndroidControlIntent.RESUME_KERNEL,
            AndroidControlIntent.PAUSE_KERNEL,
            AndroidControlIntent.RESTART_KERNEL,
            -> dispatchControl(command)
        }
    }

    private fun dispatchControl(command: AndroidControlIntent) {
        Thread({
            val status = try {
                runBlocking { androidControl(command) }
            } catch (error: Exception) {
                runOnUiThread {
                    Toast.makeText(
                        this,
                        error.message ?: "Android control command failed",
                        Toast.LENGTH_LONG,
                    ).show()
                }
                return@Thread
            }
            if (status.code != FfiErrorCode.OK) {
                runOnUiThread {
                    Toast.makeText(
                        this,
                        status.message ?: "Android control command failed",
                        Toast.LENGTH_LONG,
                    ).show()
                }
            }
        }, "musicfrog-native-control").start()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putSerializable(
            VPN_AUTHORIZATION_FLOW_STATE_KEY,
            vpnAuthorizationFlow.stateForSaving(),
        )
        super.onSaveInstanceState(outState)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        nativeHost?.onWindowFocusChanged(hasFocus)
    }

    /**
     * EFFECTS-047 (#192): the window was rotated or resized.
     *
     * The activity declares `configChanges`, so it survives the rotation and
     * publishes the new window shape itself.
     */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        nativeHost?.onConfigurationChanged()
    }

    override fun onDestroy() {
        nativeHost?.detach()
        nativeHost = null
        vpnBinding?.unbind()
        vpnBinding = null
        super.onDestroy()
    }

    private inner class SurfaceAuthorizationHost : AndroidVpnAuthorizationHost {
        override fun authorizationAvailability(): VpnAuthorizationAvailability =
            readVpnAuthorizationAvailability(this@NativeSurfaceActivity)

        override fun launchVpnConsentPrompt(): VpnConsentPromptLaunch {
            return try {
                val permissionIntent = VpnService.prepare(this@NativeSurfaceActivity)
                    ?: return VpnConsentPromptLaunch.AuthorizationAlreadyGranted
                @Suppress("DEPRECATION")
                startActivityForResult(permissionIntent, VPN_CONSENT_REQUEST)
                VpnConsentPromptLaunch.Launched
            } catch (error: Exception) {
                VpnConsentPromptLaunch.Failed(
                    error.message ?: "Failed to request VPN authorization",
                )
            }
        }

        override fun notificationPermissionStatus(): NotificationPermissionStatus = try {
            AndroidNotificationPermission.status(this@NativeSurfaceActivity)
        } catch (_: Exception) {
            NotificationPermissionStatus.NotGranted
        }

        override fun launchNotificationPermissionPrompt(): NotificationPromptLaunch {
            return try {
                if (AndroidNotificationPermission.status(this@NativeSurfaceActivity) !=
                    NotificationPermissionStatus.NotGranted
                ) {
                    return NotificationPromptLaunch.PermissionAlreadyGranted
                }
                requestPermissions(
                    arrayOf(POST_NOTIFICATIONS_PERMISSION),
                    NOTIFICATION_PERMISSION_REQUEST,
                )
                NotificationPromptLaunch.Launched
            } catch (error: Exception) {
                NotificationPromptLaunch.Failed(
                    error.message ?: "Failed to request notification permission",
                )
            }
        }

        override fun reportVpnAuthorization(result: VpnAuthorizationResult): FfiStatus = vpnAuthorizationResult(result)

        override fun onVpnAuthorizationNotGranted(status: FfiStatus) {
            val message = status.message ?: getString(R.string.status_permission_required)
            Log.w(TAG, message)
            Toast.makeText(this@NativeSurfaceActivity, message, Toast.LENGTH_LONG).show()
        }

        override fun onNotificationPermissionNotGranted(result: NotificationPermissionPromptResult) {
            Toast.makeText(
                this@NativeSurfaceActivity,
                R.string.notification_permission_denied,
                Toast.LENGTH_LONG,
            ).show()
        }

        override fun onNotificationPermissionPromptFailed(message: String) {
            Log.w(TAG, "Notification permission prompt could not be launched: $message")
            Toast.makeText(
                this@NativeSurfaceActivity,
                R.string.notification_permission_prompt_failed,
                Toast.LENGTH_LONG,
            ).show()
        }

        override fun dispatchProxyStart(completion: (VpnProxyStartReadback) -> Unit) {
            Thread({
                val result = try {
                    runBlocking {
                        executeVpnStartAndReadOwnerState(
                            (application as MihomoApplication).ownerIpcClient,
                        )
                    }
                } catch (error: Exception) {
                    VpnProxyStartReadback.OwnerStateUnavailable(
                        error.message ?: "Android VPN start request failed",
                    )
                }
                runOnUiThread { completion(result) }
            }, "musicfrog-native-vpn-start").start()
        }

        override fun reportFailure(message: String) {
            Log.e(TAG, message)
            Toast.makeText(this@NativeSurfaceActivity, message, Toast.LENGTH_LONG).show()
        }
    }

    companion object {
        private const val TAG = "NativeSurfaceActivity"
        private const val VPN_CONSENT_REQUEST = 0x4d46
        private const val NOTIFICATION_PERMISSION_REQUEST = 0x4d47
    }
}
