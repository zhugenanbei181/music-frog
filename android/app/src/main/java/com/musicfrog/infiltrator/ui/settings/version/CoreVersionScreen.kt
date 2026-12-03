package com.musicfrog.infiltrator.ui.settings.version

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.musicfrog.infiltrator.R
import com.musicfrog.infiltrator.ui.common.ErrorDialog
import com.musicfrog.infiltrator.ui.common.LocalizedFailureText
import com.musicfrog.infiltrator.ui.common.StandardListItem
import com.musicfrog.infiltrator.ui.common.toLocalizedFailure

@Composable
internal fun CoreVersionScreen(viewModel: CoreVersionViewModel = viewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val failure = failureOf(state)
    Scaffold { padding ->
        if (failure != null) {
            ErrorDialog(failure = failure.toLocalizedFailure(), onDismiss = { viewModel.onEvent(CoreVersionEvent.DismissFailure) })
        }
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(padding).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item {
                Text(
                    text = stringResource(R.string.core_version_intro),
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(top = 16.dp),
                )
            }
            item {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    CoreVersionEngineSelection.entries.forEach { selection ->
                        FilterChip(
                            selected = state.engine == selection,
                            onClick = { viewModel.onEvent(CoreVersionEvent.Reload(selection.engine)) },
                            label = { Text(engineLabel(selection)) },
                        )
                    }
                }
            }
            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(stringResource(R.string.core_version_catalog), style = MaterialTheme.typography.titleMedium)
                    TextButton(onClick = { viewModel.onEvent(CoreVersionEvent.Reload(state.engine.engine)) }) {
                        Text(stringResource(R.string.action_reload))
                    }
                }
            }
            when (val catalog = state.catalog) {
                is CoreVersionCatalogState.Loading -> item {
                    if (catalog.lastAccepted == null) {
                        LoadingRow()
                    } else {
                        CatalogRows(catalog.lastAccepted, state, viewModel)
                    }
                }

                is CoreVersionCatalogState.Observed -> items(catalog.inventory.installed.size) { index ->
                    InstalledRow(catalog.inventory.installed[index], state, viewModel)
                }

                is CoreVersionCatalogState.Unavailable -> item {
                    LocalizedFailureText(failure = catalog.failure.toLocalizedFailure())
                    catalog.lastAccepted?.let { CatalogRows(it, state, viewModel) }
                }
            }
            val inventory = acceptedInventory(state.catalog)
            if (inventory != null && inventory.releases.isNotBlank()) {
                item { Text(stringResource(R.string.core_version_releases), style = MaterialTheme.typography.titleMedium) }
                items(inventory.releases.size) { index -> ReleaseRow(inventory.releases[index], state, viewModel) }
            }
            if (inventory?.latest != null) {
                item {
                    val latest = inventory.latest
                    StandardListItem(
                        headline = stringResource(R.string.core_version_latest),
                        supporting = latest.version,
                        trailingContent = {
                            TextButton(onClick = {
                                viewModel.onEvent(
                                    CoreVersionEvent.Install(state.engine.engine, latest.version),
                                )
                            }) { Text(stringResource(R.string.core_version_install)) }
                        },
                    )
                    HorizontalDivider()
                }
            }
            item { Text(stringResource(R.string.core_version_runtime_operations), style = MaterialTheme.typography.titleMedium) }
            item { InstallRow(state.install, viewModel) }
            item {
                TextButton(onClick = { viewModel.onEvent(CoreVersionEvent.Rollback(state.engine.engine)) }) {
                    Text(stringResource(R.string.core_version_rollback))
                }
            }
        }
    }
}

@Composable
private fun LoadingRow() {
    Row(
        modifier = Modifier.fillMaxWidth().padding(16.dp),
        horizontalArrangement = Arrangement.Center,
    ) {
        CircularProgressIndicator()
    }
}

@Composable
private fun CatalogRows(inventory: CoreVersionInventory, state: CoreVersionUiState, viewModel: CoreVersionViewModel) {
    inventory.installed.forEach { version -> InstalledRow(version, state, viewModel) }
}

@Composable
private fun InstalledRow(version: InstalledCoreVersion, state: CoreVersionUiState, viewModel: CoreVersionViewModel) {
    StandardListItem(
        headline = version.version,
        supporting = if (version.isDefault) {
            stringResource(R.string.core_version_active_hint)
        } else {
            version.path
        },
        trailingContent = {
            Column(horizontalAlignment = Alignment.End) {
                TextButton(onClick = {
                    viewModel.onEvent(CoreVersionEvent.Activate(state.engine.engine, version.version))
                }) { Text(stringResource(R.string.core_version_activate)) }
                TextButton(onClick = {
                    viewModel.onEvent(CoreVersionEvent.Uninstall(state.engine.engine, version.version))
                }) { Text(stringResource(R.string.core_version_uninstall)) }
            }
        },
    )
    HorizontalDivider()
}

@Composable
private fun ReleaseRow(release: CoreReleaseSummary, state: CoreVersionUiState, viewModel: CoreVersionViewModel) {
    StandardListItem(
        headline = release.version,
        supporting = release.name.ifBlank { release.publishedAt },
        trailingContent = {
            TextButton(onClick = {
                viewModel.onEvent(CoreVersionEvent.Install(state.engine.engine, release.version))
            }) { Text(stringResource(R.string.core_version_install)) }
        },
    )
    HorizontalDivider()
}

@Composable
private fun InstallRow(state: CoreVersionInstallUiState, viewModel: CoreVersionViewModel) {
    when (val install = state) {
        CoreVersionInstallUiState.Absent -> Text(stringResource(R.string.core_version_no_install))

        is CoreVersionInstallUiState.Unavailable -> LocalizedFailureText(install.failure.toLocalizedFailure())

        is CoreVersionInstallUiState.Observed -> {
            val observation = install.observation
            Column(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
                Text(stringResource(phaseLabel(observation.phase)))
                Text("${observation.engineId} ${observation.version} #${observation.installId}")
                observation.progress?.let { progress ->
                    val total = progress.total
                    Text(
                        if (total == null) {
                            stringResource(R.string.core_version_progress_unknown, progress.downloaded)
                        } else {
                            stringResource(R.string.core_version_progress, progress.downloaded, total)
                        },
                    )
                }
                observation.failure?.let { failure ->
                    Text(failure.message ?: stringResource(R.string.core_version_owner_failure))
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { viewModel.onEvent(CoreVersionEvent.ObserveInstall(observation.installId)) }) {
                        Text(stringResource(R.string.core_version_observe))
                    }
                    if (observation.phase == CoreVersionInstallPhase.Running ||
                        observation.phase == CoreVersionInstallPhase.CancelRequested
                    ) {
                        TextButton(onClick = { viewModel.onEvent(CoreVersionEvent.CancelInstall(observation.installId)) }) {
                            Text(stringResource(R.string.core_version_cancel_install))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun engineLabel(selection: CoreVersionEngineSelection): String = when (selection) {
    CoreVersionEngineSelection.Mihomo -> stringResource(R.string.core_version_engine_mihomo)
    CoreVersionEngineSelection.SingBox -> stringResource(R.string.core_version_engine_sing_box)
}

@Composable
private fun phaseLabel(phase: CoreVersionInstallPhase): Int = when (phase) {
    CoreVersionInstallPhase.Running -> R.string.core_version_phase_running
    CoreVersionInstallPhase.CancelRequested -> R.string.core_version_phase_cancel_requested
    CoreVersionInstallPhase.Completed -> R.string.core_version_phase_completed
    CoreVersionInstallPhase.Cancelled -> R.string.core_version_phase_cancelled
    CoreVersionInstallPhase.Failed -> R.string.core_version_phase_failed
}

private fun acceptedInventory(state: CoreVersionCatalogState): CoreVersionInventory? = when (state) {
    is CoreVersionCatalogState.Loading -> state.lastAccepted
    is CoreVersionCatalogState.Observed -> state.inventory
    is CoreVersionCatalogState.Unavailable -> state.lastAccepted
}

private fun failureOf(state: CoreVersionUiState) = when (val command = state.command) {
    is CoreVersionCommandState.Failed -> command.failure
    else -> null
}

private fun List<CoreReleaseSummary>.isNotBlank(): Boolean = isNotEmpty()
