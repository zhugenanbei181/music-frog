package com.musicfrog.infiltrator.ui.settings.version

import com.musicfrog.infiltrator.ui.common.AppFailure

internal enum class CoreVersionEngineSelection(val engine: CoreVersionEngine) {
    Mihomo(CoreVersionEngine.Mihomo),
    SingBox(CoreVersionEngine.SingBox),
}

internal data class CoreVersionInventory(
    val revision: ULong,
    val installed: List<InstalledCoreVersion> = emptyList(),
    val releases: List<CoreReleaseSummary> = emptyList(),
    val latest: CoreRelease? = null,
)

internal sealed interface CoreVersionCatalogState {
    data class Loading(val lastAccepted: CoreVersionInventory?) : CoreVersionCatalogState
    data class Observed(val inventory: CoreVersionInventory) : CoreVersionCatalogState
    data class Unavailable(val lastAccepted: CoreVersionInventory?, val failure: AppFailure) : CoreVersionCatalogState
}

internal enum class CoreVersionInstallPhase {
    Running,
    CancelRequested,
    Completed,
    Cancelled,
    Failed,
}

internal data class CoreVersionInstallProgress(val downloaded: ULong, val total: ULong?)

internal data class CoreVersionInstallSnapshot(
    val installId: ULong,
    val engineId: String,
    val version: String,
    val phase: CoreVersionInstallPhase,
    val progress: CoreVersionInstallProgress?,
    val failure: CoreVersionOwnerFailure?,
)

internal sealed interface CoreVersionInstallUiState {
    data object Absent : CoreVersionInstallUiState
    data class Observed(val observation: CoreVersionInstallSnapshot) : CoreVersionInstallUiState
    data class Unavailable(val failure: AppFailure) : CoreVersionInstallUiState
}

internal sealed interface CoreVersionCommandState {
    data object Idle : CoreVersionCommandState
    data object Working : CoreVersionCommandState
    data class Succeeded(val messageRes: Int) : CoreVersionCommandState
    data class Failed(val failure: AppFailure) : CoreVersionCommandState
}

internal sealed interface CoreVersionEvent {
    data class Reload(val engine: CoreVersionEngine) : CoreVersionEvent
    data class Install(val engine: CoreVersionEngine, val version: String) : CoreVersionEvent
    data class ObserveInstall(val installId: ULong) : CoreVersionEvent
    data class CancelInstall(val installId: ULong) : CoreVersionEvent
    data class Activate(val engine: CoreVersionEngine, val version: String) : CoreVersionEvent
    data class Uninstall(val engine: CoreVersionEngine, val version: String) : CoreVersionEvent
    data class Rollback(val engine: CoreVersionEngine) : CoreVersionEvent
    data object DismissFailure : CoreVersionEvent
}
