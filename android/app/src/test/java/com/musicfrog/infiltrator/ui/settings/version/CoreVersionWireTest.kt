package com.musicfrog.infiltrator.ui.settings.version

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CoreVersionWireTest {
    @Test
    fun everyCommandSerializesToTheTypedOwnerEnvelope() {
        val cases = listOf(
            CoreVersionCommand.ListInstalled(CoreVersionEngine.Mihomo) to
                Pair("ListInstalled", mapOf("engine_id" to "mihomo")),
            CoreVersionCommand.ListReleases(CoreVersionEngine.SingBox, CORE_VERSION_RELEASE_LIMIT) to
                Pair("ListReleases", mapOf("engine_id" to "sing-box", "limit" to 20)),
            CoreVersionCommand.Latest(CoreVersionEngine.Mihomo, CoreVersionReleaseChannel.Alpha) to
                Pair("Latest", mapOf("engine_id" to "mihomo", "channel" to "Alpha")),
            CoreVersionCommand.Install(CoreVersionEngine.Mihomo, "v1.2.3") to
                Pair("Install", mapOf("engine_id" to "mihomo", "version" to "v1.2.3")),
            CoreVersionCommand.Activate(CoreVersionEngine.SingBox, "v2.0.0") to
                Pair("Activate", mapOf("engine_id" to "sing-box", "version" to "v2.0.0")),
            CoreVersionCommand.Uninstall(CoreVersionEngine.Mihomo, "v1.2.3") to
                Pair("Uninstall", mapOf("engine_id" to "mihomo", "version" to "v1.2.3")),
            CoreVersionCommand.Rollback(CoreVersionEngine.SingBox) to
                Pair("Rollback", mapOf("engine_id" to "sing-box")),
            CoreVersionCommand.ObserveInstall(ULong.MAX_VALUE) to
                Pair("ObserveInstall", mapOf("install_id" to ULong.MAX_VALUE.toString())),
            CoreVersionCommand.CancelInstall(7uL) to
                Pair("CancelInstall", mapOf("install_id" to "7")),
        )
        cases.forEach { (command, expected) ->
            val root = JSONObject(coreVersionCommandJson(command))
            assertEquals("V6", root.getString("protocol"))
            val operation = root.getJSONObject("operation").getJSONObject("CoreVersionManagement")
            val payload = operation.getJSONObject("operation")
            assertEquals(expected.first, payload.keys().next())
            val body = payload.getJSONObject(expected.first)
            expected.second.forEach { (key, value) -> assertEquals(value, body.get(key)) }
        }
    }

    @Test
    fun installedAndReleaseReadbacksProjectOwnerFacts() {
        val reply = parseCoreVersionReply(
            ownerReply(
                """
                {"InstalledVersions":{"engine_id":"mihomo","versions":[
                  {"engine_id":"mihomo","version":"v1.2.3","path":"/data/core/v1.2.3","is_default":true}
                ]}}
                """.trimIndent(),
            ),
        )
        val installed = (reply as CoreVersionReply.Completed).readback as CoreVersionReadback.InstalledVersions
        assertEquals(9uL, reply.revision)
        assertEquals("mihomo", installed.engineId)
        assertEquals("v1.2.3", installed.versions.single().version)
        assertTrue(installed.versions.single().isDefault)

        val releases = parseCoreVersionReply(
            ownerReply(
                """
                {"Releases":{"engine_id":"mihomo","releases":[
                  {"engine_id":"mihomo","version":"v1.3.0","name":"Release","published_at":"2026-12-01","prerelease":false}
                ]}}
                """.trimIndent(),
            ),
        )
        val value = (releases as CoreVersionReply.Completed).readback as CoreVersionReadback.Releases
        assertFalse(value.releases.single().prerelease)
    }

    @Test
    fun installProgressAndUnsupportedFailureAreShownVerbatim() {
        val running = parseCoreVersionReply(
            ownerReply(
                """
                {"InstallAccepted":{"install_id":"42","state":{"Running":{
                  "context":{"install_id":"42","engine_id":"mihomo","version":"v1.3.0","revision":"11"},
                  "progress":{"downloaded":"512","total":"1024"}
                }}}}
                """.trimIndent(),
            ),
        )
        val accepted = (running as CoreVersionReply.Completed).readback as CoreVersionReadback.InstallAccepted
        val observed = projectInstallSnapshot(accepted.state)
        assertEquals(CoreVersionInstallPhase.Running, observed.phase)
        assertEquals(512uL, observed.progress?.downloaded)
        assertEquals(1024uL, observed.progress?.total)

        val unsupported = parseCoreVersionReply(
            ownerReply(
                """
                {"Failed":{"failure":{"code":"NotSupported","message":"engine has no version backend","localization":null}}}
                """.trimIndent(),
            ),
        )
        val failure = (unsupported as CoreVersionReply.Rejected).failure
        assertTrue(failure.isUnsupported)
        assertEquals("engine has no version backend", failure.message)
    }

    @Test
    fun cancellationAndMissingInstallAreTypedOutcomes() {
        val cancelled = parseCoreVersionReply(
            ownerReply(
                """
                {"InstallCancellation":{"outcome":{"NotFound":{"install_id":"99"}}}}
                """.trimIndent(),
            ),
        )
        val outcome = ((cancelled as CoreVersionReply.Completed).readback as CoreVersionReadback.InstallCancellation).outcome
        assertTrue(outcome is CoreVersionInstallCancellation.NotFound)
        assertEquals(99uL, (outcome as CoreVersionInstallCancellation.NotFound).installId)

        val missing = parseCoreVersionReply(
            ownerReply(
                """
                {"InstallObservation":{"observation":{"NotFound":{"install_id":"99"}}}}
                """.trimIndent(),
            ),
        )
        val observation =
            ((missing as CoreVersionReply.Completed).readback as CoreVersionReadback.InstallObservation).observation
        assertTrue(projectInstallObservation(observation) is CoreVersionInstallUiState.Absent)
    }

    private fun ownerReply(readback: String): String = """
        {
          "protocol":"V6",
          "context":{
            "client_session_id":"client","expected_owner_session_id":"owner",
            "owner_session_id":"owner","expected_core_generation":"3","expected_data_revision":"8"
          },
          "observed_core_generation":"3",
          "data_revision":"9",
          "data_domain":"CoreVersions",
          "snapshot":null,
          "readback":{"CoreVersionManagement":$readback}
        }
    """.trimIndent()
}
