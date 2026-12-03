package com.musicfrog.infiltrator.ui.settings.version

import org.json.JSONArray
import org.json.JSONObject

internal const val CORE_VERSION_RELEASE_LIMIT = 20u

internal enum class CoreVersionEngine(val wireValue: String) {
    Mihomo("mihomo"),
    SingBox("sing-box"),
}

internal enum class CoreVersionReleaseChannel(val wireValue: String) {
    Stable("Stable"),
    Alpha("Alpha"),
}

internal sealed interface CoreVersionCommand {
    data class ListInstalled(val engine: CoreVersionEngine) : CoreVersionCommand
    data class ListReleases(val engine: CoreVersionEngine, val limit: UInt) : CoreVersionCommand
    data class Latest(val engine: CoreVersionEngine, val channel: CoreVersionReleaseChannel) : CoreVersionCommand
    data class Install(val engine: CoreVersionEngine, val version: String) : CoreVersionCommand
    data class Activate(val engine: CoreVersionEngine, val version: String) : CoreVersionCommand
    data class Uninstall(val engine: CoreVersionEngine, val version: String) : CoreVersionCommand
    data class Rollback(val engine: CoreVersionEngine) : CoreVersionCommand
    data class ObserveInstall(val installId: ULong) : CoreVersionCommand
    data class CancelInstall(val installId: ULong) : CoreVersionCommand
}

internal fun coreVersionCommandJson(command: CoreVersionCommand): String {
    val operation = when (command) {
        is CoreVersionCommand.ListInstalled -> taggedOperation("ListInstalled") {
            put("engine_id", command.engine.wireValue)
        }

        is CoreVersionCommand.ListReleases -> taggedOperation("ListReleases") {
            put("engine_id", command.engine.wireValue)
            put("limit", command.limit.toLong())
        }

        is CoreVersionCommand.Latest -> taggedOperation("Latest") {
            put("engine_id", command.engine.wireValue)
            put("channel", command.channel.wireValue)
        }

        is CoreVersionCommand.Install -> versionOperation("Install", command.engine, command.version)

        is CoreVersionCommand.Activate -> versionOperation("Activate", command.engine, command.version)

        is CoreVersionCommand.Uninstall -> versionOperation("Uninstall", command.engine, command.version)

        is CoreVersionCommand.Rollback -> taggedOperation("Rollback") {
            put("engine_id", command.engine.wireValue)
        }

        is CoreVersionCommand.ObserveInstall -> installIdOperation("ObserveInstall", command.installId)

        is CoreVersionCommand.CancelInstall -> installIdOperation("CancelInstall", command.installId)
    }
    return JSONObject()
        .put("protocol", "V6")
        .put("operation", JSONObject().put("CoreVersionManagement", JSONObject().put("operation", operation)))
        .toString()
}

internal data class CoreVersionOwnerFailure(val code: String, val message: String?) {
    val isUnsupported: Boolean get() = code == "NotSupported"
}

internal data class InstalledCoreVersion(val engineId: String, val version: String, val path: String, val isDefault: Boolean)

internal data class CoreReleaseSummary(
    val engineId: String,
    val version: String,
    val name: String,
    val publishedAt: String,
    val prerelease: Boolean,
)

internal data class CoreRelease(val engineId: String, val version: String, val releaseDate: String)

internal data class CoreVersionInstallContext(val installId: ULong, val engineId: String, val version: String, val revision: ULong)

internal data class CoreVersionDownloadProgress(val downloaded: ULong, val total: ULong?)

internal sealed interface CoreVersionInstallState {
    val context: CoreVersionInstallContext

    data class Running(override val context: CoreVersionInstallContext, val progress: CoreVersionDownloadProgress?) :
        CoreVersionInstallState

    data class CancelRequested(override val context: CoreVersionInstallContext, val progress: CoreVersionDownloadProgress?) :
        CoreVersionInstallState

    data class Completed(override val context: CoreVersionInstallContext) : CoreVersionInstallState
    data class Cancelled(override val context: CoreVersionInstallContext) : CoreVersionInstallState
    data class Failed(override val context: CoreVersionInstallContext, val failure: CoreVersionOwnerFailure) : CoreVersionInstallState

    val isActive: Boolean
        get() = this is Running || this is CancelRequested
}

internal sealed interface CoreVersionInstallObservation {
    data class Found(val state: CoreVersionInstallState) : CoreVersionInstallObservation
    data class NotFound(val installId: ULong) : CoreVersionInstallObservation
    data class Unavailable(val failure: CoreVersionOwnerFailure) : CoreVersionInstallObservation
}

internal sealed interface CoreVersionInstallCancellation {
    data class Requested(val installId: ULong) : CoreVersionInstallCancellation
    data class AlreadyRequested(val installId: ULong) : CoreVersionInstallCancellation
    data class AlreadyFinished(val installId: ULong) : CoreVersionInstallCancellation
    data class NotFound(val installId: ULong) : CoreVersionInstallCancellation
    data class Unavailable(val failure: CoreVersionOwnerFailure) : CoreVersionInstallCancellation
}

internal sealed interface CoreVersionReadback {
    data class InstalledVersions(val engineId: String, val versions: List<InstalledCoreVersion>) : CoreVersionReadback
    data class Releases(val engineId: String, val releases: List<CoreReleaseSummary>) : CoreVersionReadback
    data class Latest(val engineId: String, val release: CoreRelease) : CoreVersionReadback
    data class InstallAccepted(val installId: ULong, val state: CoreVersionInstallState) : CoreVersionReadback
    data class Activated(val engineId: String, val version: String) : CoreVersionReadback
    data class Uninstalled(val engineId: String, val version: String) : CoreVersionReadback
    data class RolledBack(val engineId: String, val selectedVersion: String) : CoreVersionReadback
    data class InstallObservation(val observation: CoreVersionInstallObservation) : CoreVersionReadback
    data class InstallCancellation(val outcome: CoreVersionInstallCancellation) : CoreVersionReadback
    data class Failed(val failure: CoreVersionOwnerFailure) : CoreVersionReadback
}

internal sealed interface CoreVersionReply {
    data class Completed(val readback: CoreVersionReadback, val revision: ULong) : CoreVersionReply
    data class Rejected(val failure: CoreVersionOwnerFailure) : CoreVersionReply
}

internal fun parseCoreVersionReply(json: String): CoreVersionReply {
    val root = JSONObject(json)
    require(root.optString("protocol") == "V6") { "Unsupported owner operation protocol" }
    val readback = root.optJSONObject("readback") ?: throw IllegalArgumentException("Owner reply has no readback")
    val variant = readback.keys().asSequence().single()
    if (variant == "Rejected") {
        return CoreVersionReply.Rejected(parseFailure(readback.getJSONObject("Rejected")))
    }
    require(variant == "CoreVersionManagement") { "Owner reply is not a core version readback" }
    val value = readback.getJSONObject("CoreVersionManagement")
    val revision = parseUlong(root.get("data_revision"), "data_revision")
    val result = parseCoreVersionReadback(value)
    if (result is CoreVersionReadback.Failed) return CoreVersionReply.Rejected(result.failure)
    return CoreVersionReply.Completed(result, revision)
}

private fun parseCoreVersionReadback(value: JSONObject): CoreVersionReadback {
    val variant = value.keys().asSequence().single()
    val payload = value.getJSONObject(variant)
    return when (variant) {
        "InstalledVersions" -> CoreVersionReadback.InstalledVersions(
            engineId = payload.getString("engine_id"),
            versions = payload.getJSONArray("versions").mapObject(::parseInstalledVersion),
        )

        "Releases" -> CoreVersionReadback.Releases(
            engineId = payload.getString("engine_id"),
            releases = payload.getJSONArray("releases").mapObject(::parseReleaseSummary),
        )

        "Latest" -> CoreVersionReadback.Latest(
            engineId = payload.getString("engine_id"),
            release = parseRelease(payload.getJSONObject("release")),
        )

        "InstallAccepted" -> CoreVersionReadback.InstallAccepted(
            installId = parseUlong(payload.get("install_id"), "install_id"),
            state = parseInstallState(payload.getJSONObject("state")),
        )

        "Activated" -> CoreVersionReadback.Activated(
            engineId = payload.getString("engine_id"),
            version = payload.getString("version"),
        )

        "Uninstalled" -> CoreVersionReadback.Uninstalled(
            engineId = payload.getString("engine_id"),
            version = payload.getString("version"),
        )

        "RolledBack" -> CoreVersionReadback.RolledBack(
            engineId = payload.getString("engine_id"),
            selectedVersion = payload.getString("selected_version"),
        )

        "InstallObservation" -> CoreVersionReadback.InstallObservation(
            parseInstallObservation(payload.getJSONObject("observation")),
        )

        "InstallCancellation" -> CoreVersionReadback.InstallCancellation(
            parseInstallCancellation(payload.getJSONObject("outcome")),
        )

        "Failed" -> CoreVersionReadback.Failed(parseFailure(payload.getJSONObject("failure")))

        else -> throw IllegalArgumentException("Unknown core version readback: $variant")
    }
}

private fun parseInstallState(value: JSONObject): CoreVersionInstallState {
    val variant = value.keys().asSequence().single()
    val payload = value.getJSONObject(variant)
    return when (variant) {
        "Running", "CancelRequested" -> {
            val context = parseInstallContext(payload.getJSONObject("context"))
            val progress = payload.optJSONObject("progress")?.let(::parseProgress)
            if (variant == "Running") {
                CoreVersionInstallState.Running(context, progress)
            } else {
                CoreVersionInstallState.CancelRequested(context, progress)
            }
        }

        "Completed" -> CoreVersionInstallState.Completed(parseInstallContext(payload.getJSONObject("context")))

        "Cancelled" -> CoreVersionInstallState.Cancelled(parseInstallContext(payload.getJSONObject("context")))

        "Failed" -> CoreVersionInstallState.Failed(
            context = parseInstallContext(payload.getJSONObject("context")),
            failure = parseFailure(payload.getJSONObject("failure")),
        )

        else -> throw IllegalArgumentException("Unknown core version install state: $variant")
    }
}

private fun parseInstallObservation(value: JSONObject): CoreVersionInstallObservation {
    val variant = value.keys().asSequence().single()
    val payload = value.getJSONObject(variant)
    return when (variant) {
        "Found" -> CoreVersionInstallObservation.Found(parseInstallState(payload.getJSONObject("state")))
        "NotFound" -> CoreVersionInstallObservation.NotFound(parseUlong(payload.get("install_id"), "install_id"))
        "Unavailable" -> CoreVersionInstallObservation.Unavailable(parseFailure(payload.getJSONObject("failure")))
        else -> throw IllegalArgumentException("Unknown core version install observation: $variant")
    }
}

private fun parseInstallCancellation(value: JSONObject): CoreVersionInstallCancellation {
    val variant = value.keys().asSequence().single()
    val payload = value.getJSONObject(variant)
    return when (variant) {
        "Requested" -> CoreVersionInstallCancellation.Requested(parseUlong(payload.get("install_id"), "install_id"))

        "AlreadyRequested" ->
            CoreVersionInstallCancellation.AlreadyRequested(parseUlong(payload.get("install_id"), "install_id"))

        "AlreadyFinished" ->
            CoreVersionInstallCancellation.AlreadyFinished(parseUlong(payload.get("install_id"), "install_id"))

        "NotFound" -> CoreVersionInstallCancellation.NotFound(parseUlong(payload.get("install_id"), "install_id"))

        "Unavailable" -> CoreVersionInstallCancellation.Unavailable(parseFailure(payload.getJSONObject("failure")))

        else -> throw IllegalArgumentException("Unknown core version install cancellation: $variant")
    }
}

private fun parseInstalledVersion(value: JSONObject) = InstalledCoreVersion(
    engineId = value.getString("engine_id"),
    version = value.getString("version"),
    path = value.getString("path"),
    isDefault = value.getBoolean("is_default"),
)

private fun parseReleaseSummary(value: JSONObject) = CoreReleaseSummary(
    engineId = value.getString("engine_id"),
    version = value.getString("version"),
    name = value.getString("name"),
    publishedAt = value.getString("published_at"),
    prerelease = value.getBoolean("prerelease"),
)

private fun parseRelease(value: JSONObject) = CoreRelease(
    engineId = value.getString("engine_id"),
    version = value.getString("version"),
    releaseDate = value.getString("release_date"),
)

private fun parseInstallContext(value: JSONObject) = CoreVersionInstallContext(
    installId = parseUlong(value.get("install_id"), "install_id"),
    engineId = value.getString("engine_id"),
    version = value.getString("version"),
    revision = parseUlong(value.get("revision"), "revision"),
)

private fun parseProgress(value: JSONObject) = CoreVersionDownloadProgress(
    downloaded = parseUlong(value.get("downloaded"), "downloaded"),
    total = value.opt("total")?.takeIf { it !== JSONObject.NULL }?.let { parseUlong(it, "total") },
)

private fun parseFailure(value: JSONObject): CoreVersionOwnerFailure {
    val code = when (val rawCode = value.get("code")) {
        is String -> rawCode

        is Number -> when (rawCode.toInt()) {
            4 -> "NotSupported"
            else -> "Unknown"
        }

        else -> "Unknown"
    }
    val message = value.opt("message")?.takeIf { it !== JSONObject.NULL }?.toString()
    return CoreVersionOwnerFailure(code = code, message = message)
}

private fun parseUlong(value: Any?, field: String): ULong = when (value) {
    is Number -> value.toString().toULongOrNull()
    is String -> value.toULongOrNull()
    else -> null
} ?: throw IllegalArgumentException("Owner reply has an invalid $field")

private fun <T> JSONArray.mapObject(transform: (JSONObject) -> T): List<T> = (0 until length()).map { index ->
    transform(getJSONObject(index))
}

private fun taggedOperation(name: String, body: JSONObject.() -> Unit): JSONObject =
    JSONObject().apply(body).let { JSONObject().put(name, it) }

private fun versionOperation(name: String, engine: CoreVersionEngine, version: String): JSONObject = taggedOperation(name) {
    put("engine_id", engine.wireValue)
    put("version", version)
}

private fun installIdOperation(name: String, installId: ULong): JSONObject = taggedOperation(name) {
    put("install_id", installId.toString())
}
