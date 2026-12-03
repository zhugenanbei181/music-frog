package com.musicfrog.infiltrator.ui.settings.version

import android.app.Application
import android.os.SystemClock
import com.musicfrog.infiltrator.MihomoApplication
import com.musicfrog.infiltrator.VpnOwnerRequestDeadline
import com.musicfrog.infiltrator.ui.common.AppFailure
import com.musicfrog.infiltrator.ui.common.AppFailureCode
import com.musicfrog.infiltrator.ui.common.FailureTextKey
import com.musicfrog.infiltrator.ui.common.LONG_FFI_TIMEOUT_MS
import com.musicfrog.infiltrator.ui.common.localizedFailure
import com.musicfrog.infiltrator.ui.common.toAppFailure
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal sealed interface CoreVersionExchange {
    data class Completed(val reply: CoreVersionReply) : CoreVersionExchange
    data class Failed(val failure: AppFailure) : CoreVersionExchange
}

internal interface CoreVersionOwnerGateway {
    fun execute(operationJson: String, timeoutMs: Long): String?
}

/**
 * Send one typed owner operation through the Application-owned Core host, which is
 * the only Kotlin route to `MihomoControlClient.executeOwnerOperationJson`.
 */
internal class ControlClientCoreVersionOwnerGateway(private val application: Application) : CoreVersionOwnerGateway {
    override fun execute(operationJson: String, timeoutMs: Long): String? {
        val host = (application as? MihomoApplication)?.coreHost ?: return null
        val deadline = VpnOwnerRequestDeadline.after(SystemClock.elapsedRealtime(), timeoutMs)
        return host.executeOwnerOperationJson(operationJson, deadline)
    }
}

internal interface CoreVersionRepository {
    suspend fun execute(command: CoreVersionCommand, timeoutMs: Long = LONG_FFI_TIMEOUT_MS): CoreVersionExchange
}

internal class OwnerJsonCoreVersionRepository(private val gateway: CoreVersionOwnerGateway) : CoreVersionRepository {
    override suspend fun execute(command: CoreVersionCommand, timeoutMs: Long): CoreVersionExchange = withContext(Dispatchers.IO) {
        try {
            val json = gateway.execute(coreVersionCommandJson(command), timeoutMs)
                ?: return@withContext CoreVersionExchange.Failed(notReady())
            CoreVersionExchange.Completed(parseCoreVersionReply(json))
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            CoreVersionExchange.Failed(
                AppFailure(
                    code = AppFailureCode.Internal,
                    localization = FailureTextKey.Internal,
                    diagnostic = error.message?.takeIf(String::isNotBlank),
                ),
            )
        }
    }
}

private fun notReady(): AppFailure = localizedFailure(FailureTextKey.NotReady).toAppFailure()
