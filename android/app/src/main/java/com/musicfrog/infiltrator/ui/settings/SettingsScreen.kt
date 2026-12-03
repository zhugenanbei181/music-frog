package com.musicfrog.infiltrator.ui.settings

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.musicfrog.infiltrator.R
import com.musicfrog.infiltrator.ui.common.AppIcon
import com.musicfrog.infiltrator.ui.common.AppIconSemantic
import com.musicfrog.infiltrator.ui.common.StandardListItem

@Composable
fun SettingsScreen(
    viewModel: SettingsViewModel = viewModel(),
    onNavigateToRouting: () -> Unit,
    onNavigateToTun: () -> Unit,
    onNavigateToDns: () -> Unit,
    onNavigateToFakeIp: () -> Unit,
    onNavigateToRules: () -> Unit,
    onNavigateToCoreVersions: () -> Unit,
    onNavigateToConnections: () -> Unit = {},
    onNavigateToLogs: () -> Unit = {},
    onNavigateToAbout: () -> Unit = {},
) {
    val currentLocale by viewModel.currentLocale.collectAsStateWithLifecycle()
    var showLanguageDialog by remember { mutableStateOf(false) }

    Scaffold { padding ->
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(vertical = 16.dp),
        ) {
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_language_title),
                    supporting = getLocaleLabel(currentLocale),
                    leadingIcon = AppIcon.image(AppIconSemantic.Globe),
                    onClick = { showLanguageDialog = true },
                )
                HorizontalDivider()
            }
            item {
                val context = LocalContext.current
                StandardListItem(
                    headline = stringResource(R.string.setting_battery_title),
                    supporting = stringResource(R.string.setting_battery_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.Zap),
                    onClick = { requestBatteryExemption(context) },
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_routing_title),
                    supporting = stringResource(R.string.setting_routing_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.LayoutGrid),
                    onClick = onNavigateToRouting,
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_tun_title),
                    supporting = stringResource(R.string.setting_tun_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.Network),
                    onClick = onNavigateToTun,
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_dns_title),
                    supporting = stringResource(R.string.setting_dns_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.Server),
                    onClick = onNavigateToDns,
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_fakeip_title),
                    supporting = stringResource(R.string.setting_fakeip_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.Globe),
                    onClick = onNavigateToFakeIp,
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_rules_title),
                    supporting = stringResource(R.string.setting_rules_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.ListChecks),
                    onClick = onNavigateToRules,
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_core_versions_title),
                    supporting = stringResource(R.string.setting_core_versions_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.Server),
                    onClick = onNavigateToCoreVersions,
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_connections_title),
                    supporting = stringResource(R.string.setting_connections_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.LayoutGrid),
                    onClick = onNavigateToConnections,
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_logs_title),
                    supporting = stringResource(R.string.setting_logs_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.FileText),
                    onClick = onNavigateToLogs,
                )
                HorizontalDivider()
            }
            item {
                StandardListItem(
                    headline = stringResource(R.string.setting_about_title),
                    supporting = stringResource(R.string.setting_about_desc),
                    leadingIcon = AppIcon.image(AppIconSemantic.Target),
                    onClick = onNavigateToAbout,
                )
            }
        }

        if (showLanguageDialog) {
            LanguageDialog(
                currentLocale = currentLocale,
                onDismiss = { showLanguageDialog = false },
                onSelect = { tag ->
                    viewModel.setLocale(tag)
                    showLanguageDialog = false
                },
            )
        }
    }
}

@Composable
fun LanguageDialog(currentLocale: String, onDismiss: () -> Unit, onSelect: (String) -> Unit) {
    val options = listOf(
        "system" to stringResource(R.string.setting_language_system),
        "en" to stringResource(R.string.setting_language_en),
        "zh-CN" to stringResource(R.string.setting_language_zh_cn),
        "zh-TW" to stringResource(R.string.setting_language_zh_tw),
    )

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.setting_language_title)) },
        text = {
            Column(Modifier.selectableGroup()) {
                options.forEach { (tag, label) ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .height(56.dp)
                            .selectable(
                                selected = (tag == currentLocale),
                                onClick = { onSelect(tag) },
                                role = Role.RadioButton,
                            )
                            .padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(
                            selected = (tag == currentLocale),
                            onClick = null, // handled by row
                        )
                        Text(
                            text = label,
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.padding(start = 16.dp),
                        )
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
        },
    )
}

private fun requestBatteryExemption(context: android.content.Context) {
    val pm = context.getSystemService(android.content.Context.POWER_SERVICE) as? android.os.PowerManager
    if (pm != null && !pm.isIgnoringBatteryOptimizations(context.packageName)) {
        // The Play Store content policy forbids the direct exemption request,
        // so the system battery optimisation list is opened instead and the
        // user grants the exemption there.
        val intent = android.content.Intent(
            android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS,
        )
        context.startActivity(intent)
    }
}

@Composable
private fun getLocaleLabel(tag: String): String = when (tag) {
    "en" -> stringResource(R.string.setting_language_en)
    "zh-CN" -> stringResource(R.string.setting_language_zh_cn)
    "zh-TW" -> stringResource(R.string.setting_language_zh_tw)
    else -> stringResource(R.string.setting_language_system)
}
