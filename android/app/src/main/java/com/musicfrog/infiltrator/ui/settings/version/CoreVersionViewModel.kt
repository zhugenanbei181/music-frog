package com.musicfrog.infiltrator.ui.settings.version

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.musicfrog.infiltrator.R
import com.musicfrog.infiltrator.ui.common.AppFailure
import com.musicfrog.infiltrator.ui.common.FailureTextKey
import com.musicfrog.infiltrator.ui.common.localizedFailure
import com.musicfrog.infiltrator.ui.common.toAppFailure
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicLong

internal data class CoreVersionUiState(
    val engine: CoreVersionEngineSelection = CoreVersionEngineSelection.Mihomo,
    val catalog: CoreVersionCatalogState = CoreVersionCatalogState.Loading(null),
    val install: CoreVersionInstallUiState = CoreVersionInstallUiState.Absent,
    val command: CoreVersionCommandState = CoreVersionCommandState.Idle,
)

internal class CoreVersionViewModel internal constructor(application: Application, private val repository: CoreVersionRepository) :
    AndroidViewModel(application) {
    constructor(application: Application) : this(
        application,
        OwnerJsonCoreVersionRepository(ControlClientCoreVersionOwnerGateway(application)),
    )

    private val _state = MutableStateFlow(CoreVersionUiState())
    val state: StateFlow<CoreVersionUiState> = _state.asStateFlow()

    private val requestSequence = AtomicLong()

    init {
        reload(_state.value.engine)
    }

    fun onEvent(event: CoreVersionEvent) {
        when (event) {
            is CoreVersionEvent.Reload -> reload(event.engine.toSelection())

            is CoreVersionEvent.Install -> dispatch(
                CoreVersionCommand.Install(event.engine, event.version),
                R.string.core_version_install_accepted,
            )

            is CoreVersionEvent.ObserveInstall -> dispatch(
                CoreVersionCommand.ObserveInstall(event.installId),
                null,
            )

            is CoreVersionEvent.CancelInstall -> dispatch(
                CoreVersionCommand.CancelInstall(event.installId),
                R.string.core_version_install_cancel_requested,
            )

            is CoreVersionEvent.Activate -> dispatch(
                CoreVersionCommand.Activate(event.engine, event.version),
                R.string.core_version_activated,
            )

            is CoreVersionEvent.Uninstall -> dispatch(
                CoreVersionCommand.Uninstall(event.engine, event.version),
                R.string.core_version_uninstalled,
            )

            is CoreVersionEvent.Rollback -> dispatch(
                CoreVersionCommand.Rollback(event.engine),
                R.string.core_version_rolled_back,
            )

            CoreVersionEvent.DismissFailure -> dismissFailure()
        }
    }

    private fun reload(engineSelection: CoreVersionEngineSelection) {
        if (_state.value.engine != engineSelection) {
            _state.value = CoreVersionUiState(engine = engineSelection)
        }
        _state.value = _state.value.copy(
            catalog = CoreVersionCatalogState.Loading(lastAcceptedInventory(_state.value.catalog)),
            install = CoreVersionInstallUiState.Absent,
            command = CoreVersionCommandState.Idle,
        )
        val request = nextRequest()
        viewModelScope.launch {
            val engine = engineSelection.engine
            val installed = repository.execute(CoreVersionCommand.ListInstalled(engine))
            if (!isCurrent(request)) return@launch
            when (installed) {
                is CoreVersionExchange.Failed -> {
                    _state.value = _state.value.copy(
                        catalog = CoreVersionCatalogState.Unavailable(
                            lastAcceptedInventory(_state.value.catalog),
                            installed.failure,
                        ),
                    )
                    return@launch
                }

                is CoreVersionExchange.Completed -> when (val readback = installed.reply) {
                    is CoreVersionReply.Rejected -> {
                        _state.value = _state.value.copy(
                            catalog = CoreVersionCatalogState.Unavailable(
                                lastAcceptedInventory(_state.value.catalog),
                                readback.failure.toOwnerFailure(),
                            ),
                        )
                        return@launch
                    }

                    is CoreVersionReply.Completed -> when (readback.readback) {
                        is CoreVersionReadback.InstalledVersions -> Unit

                        else -> {
                            _state.value = _state.value.copy(
                                catalog = CoreVersionCatalogState.Unavailable(
                                    lastAcceptedInventory(_state.value.catalog),
                                    unconfirmed(),
                                ),
                            )
                            return@launch
                        }
                    }
                }
            }
            val inventory = baseInventory(_state.value.catalog).copy(
                revision = installed.revision(),
                installed = installed.installedVersions(),
            )
            _state.value = _state.value.copy(catalog = CoreVersionCatalogState.Observed(inventory))

            val releases = repository.execute(
                CoreVersionCommand.ListReleases(engine, CORE_VERSION_RELEASE_LIMIT),
            )
            if (!isCurrent(request)) return@launch
            applyInventoryReadback(releases, request, "releases") ?: return@launch
            val latest = repository.execute(
                CoreVersionCommand.Latest(engine, CoreVersionReleaseChannel.Stable),
            )
            if (!isCurrent(request)) return@launch
            applyInventoryReadback(latest, request, "latest") ?: return@launch
        }
    }

    private fun dispatch(command: CoreVersionCommand, successMessageRes: Int?) {
        if (_state.value.command !is CoreVersionCommandState.Idle) return
        _state.value = _state.value.copy(command = CoreVersionCommandState.Working)
        val request = nextRequest()
        viewModelScope.launch {
            when (val exchange = repository.execute(command)) {
                is CoreVersionExchange.Failed -> {
                    if (isCurrent(request)) {
                        _state.value = _state.value.copy(command = CoreVersionCommandState.Failed(exchange.failure))
                    }
                }

                is CoreVersionExchange.Completed -> when (val reply = exchange.reply) {
                    is CoreVersionReply.Rejected -> {
                        if (isCurrent(request)) {
                            _state.value = _state.value.copy(
                                command = CoreVersionCommandState.Failed(reply.failure.toOwnerFailure()),
                            )
                        }
                    }

                    is CoreVersionReply.Completed -> {
                        if (!isCurrent(request)) return@launch
                        when (val readback = reply.readback) {
                            is CoreVersionReadback.InstallAccepted -> {
                                _state.value = _state.value.copy(
                                    install = CoreVersionInstallUiState.Observed(
                                        projectInstallSnapshot(readback.state),
                                    ),
                                    command = successMessageRes?.let(CoreVersionCommandState::Succeeded)
                                        ?: CoreVersionCommandState.Idle,
                                )
                            }

                            is CoreVersionReadback.InstallObservation -> {
                                _state.value = _state.value.copy(
                                    install = projectInstallObservation(readback.observation),
                                    command = CoreVersionCommandState.Idle,
                                )
                            }

                            is CoreVersionReadback.InstallCancellation -> {
                                _state.value = _state.value.copy(
                                    command = projectCancellation(readback.outcome),
                                )
                            }

                            is CoreVersionReadback.Failed -> {
                                _state.value = _state.value.copy(
                                    command = CoreVersionCommandState.Failed(readback.failure.toOwnerFailure()),
                                )
                            }

                            else -> {
                                _state.value = _state.value.copy(
                                    command = successMessageRes?.let(CoreVersionCommandState::Succeeded)
                                        ?: CoreVersionCommandState.Idle,
                                )
                            }
                        }
                        reload(_state.value.engine)
                    }
                }
            }
        }
    }

    private suspend fun applyInventoryReadback(exchange: CoreVersionExchange, request: Long, kind: String): Unit? {
        when (exchange) {
            is CoreVersionExchange.Failed -> {
                if (isCurrent(request)) {
                    _state.value = _state.value.copy(
                        catalog = CoreVersionCatalogState.Unavailable(
                            lastAcceptedInventory(_state.value.catalog),
                            exchange.failure,
                        ),
                    )
                }
                return null
            }

            is CoreVersionExchange.Completed -> when (val reply = exchange.reply) {
                is CoreVersionReply.Rejected -> {
                    if (isCurrent(request)) {
                        _state.value = _state.value.copy(
                            catalog = CoreVersionCatalogState.Unavailable(
                                lastAcceptedInventory(_state.value.catalog),
                                reply.failure.toOwnerFailure(),
                            ),
                        )
                    }
                    return null
                }

                is CoreVersionReply.Completed -> {
                    val inventory = baseInventory(_state.value.catalog).copy(revision = exchange.revision())
                    val updated = when (val readback = reply.readback) {
                        is CoreVersionReadback.Releases if kind == "releases" ->
                            inventory.copy(releases = readback.releases)

                        is CoreVersionReadback.Latest if kind == "latest" ->
                            inventory.copy(latest = readback.release)

                        else -> {
                            if (isCurrent(request)) {
                                _state.value = _state.value.copy(
                                    catalog = CoreVersionCatalogState.Unavailable(
                                        lastAcceptedInventory(_state.value.catalog),
                                        unconfirmed(),
                                    ),
                                )
                            }
                            return null
                        }
                    }
                    if (isCurrent(request)) {
                        _state.value = _state.value.copy(catalog = CoreVersionCatalogState.Observed(updated))
                    }
                    return Unit
                }
            }
        }
    }

    private fun dismissFailure() {
        _state.value = _state.value.copy(
            command = when (_state.value.command) {
                is CoreVersionCommandState.Failed -> CoreVersionCommandState.Idle
                else -> _state.value.command
            },
        )
    }

    private fun nextRequest(): Long = requestSequence.incrementAndGet()

    private fun isCurrent(request: Long): Boolean = request == requestSequence.get()

    private fun CoreVersionEngine.toSelection(): CoreVersionEngineSelection = when (this) {
        CoreVersionEngine.Mihomo -> CoreVersionEngineSelection.Mihomo
        CoreVersionEngine.SingBox -> CoreVersionEngineSelection.SingBox
    }

    private fun CoreVersionExchange.revision(): ULong = (this as CoreVersionExchange.Completed)
        .let { (it.reply as CoreVersionReply.Completed).revision }

    private fun CoreVersionExchange.installedVersions(): List<InstalledCoreVersion> = (
        ((this as CoreVersionExchange.Completed).reply as CoreVersionReply.Completed).readback
            as CoreVersionReadback.InstalledVersions
        ).versions
}

internal fun projectInstallSnapshot(state: CoreVersionInstallState): CoreVersionInstallSnapshot = CoreVersionInstallSnapshot(
    installId = state.context.installId,
    engineId = state.context.engineId,
    version = state.context.version,
    phase = when (state) {
        is CoreVersionInstallState.Running -> CoreVersionInstallPhase.Running
        is CoreVersionInstallState.CancelRequested -> CoreVersionInstallPhase.CancelRequested
        is CoreVersionInstallState.Completed -> CoreVersionInstallPhase.Completed
        is CoreVersionInstallState.Cancelled -> CoreVersionInstallPhase.Cancelled
        is CoreVersionInstallState.Failed -> CoreVersionInstallPhase.Failed
    },
    progress = when (state) {
        is CoreVersionInstallState.Running -> state.progress?.let(::projectProgress)
        is CoreVersionInstallState.CancelRequested -> state.progress?.let(::projectProgress)
        else -> null
    },
    failure = when (state) {
        is CoreVersionInstallState.Failed -> state.failure
        else -> null
    },
)

internal fun projectInstallObservation(readback: CoreVersionInstallObservation): CoreVersionInstallUiState = when (readback) {
    is CoreVersionInstallObservation.Found -> CoreVersionInstallUiState.Observed(
        projectInstallSnapshot(readback.state),
    )

    is CoreVersionInstallObservation.NotFound -> CoreVersionInstallUiState.Absent

    is CoreVersionInstallObservation.Unavailable -> CoreVersionInstallUiState.Unavailable(
        readback.failure.toOwnerFailure(),
    )
}

internal fun projectCancellation(outcome: CoreVersionInstallCancellation): CoreVersionCommandState = when (outcome) {
    is CoreVersionInstallCancellation.Requested,
    is CoreVersionInstallCancellation.AlreadyRequested,
    is CoreVersionInstallCancellation.AlreadyFinished,
    -> CoreVersionCommandState.Succeeded(R.string.core_version_install_cancel_requested)

    is CoreVersionInstallCancellation.NotFound -> CoreVersionCommandState.Failed(
        localizedFailure(FailureTextKey.NotReady).toAppFailure(),
    )

    is CoreVersionInstallCancellation.Unavailable -> CoreVersionCommandState.Failed(outcome.failure.toOwnerFailure())
}

private fun projectProgress(progress: CoreVersionDownloadProgress) = CoreVersionInstallProgress(
    downloaded = progress.downloaded,
    total = progress.total,
)

private fun CoreVersionOwnerFailure.toOwnerFailure(): AppFailure {
    val key = when (code) {
        "NotSupported" -> FailureTextKey.Unsupported
        "NotReady" -> FailureTextKey.NotReady
        "InvalidInput" -> FailureTextKey.InvalidInput
        "InvalidState" -> FailureTextKey.InvalidState
        "Canceled" -> FailureTextKey.Canceled
        "Network" -> FailureTextKey.Network
        "Auth" -> FailureTextKey.Authentication
        "Sync" -> FailureTextKey.Sync
        "Config" -> FailureTextKey.Configuration
        "Io" -> FailureTextKey.Storage
        else -> FailureTextKey.Internal
    }
    return localizedFailure(key, message).toAppFailure().copy(
        diagnostic = message,
    )
}

private fun lastAcceptedInventory(state: CoreVersionCatalogState): CoreVersionInventory? = when (state) {
    is CoreVersionCatalogState.Loading -> state.lastAccepted
    is CoreVersionCatalogState.Observed -> state.inventory
    is CoreVersionCatalogState.Unavailable -> state.lastAccepted
}

private fun baseInventory(state: CoreVersionCatalogState): CoreVersionInventory =
    lastAcceptedInventory(state) ?: CoreVersionInventory(revision = 0uL)

private fun unconfirmed(): AppFailure = localizedFailure(FailureTextKey.NotReady).toAppFailure()
