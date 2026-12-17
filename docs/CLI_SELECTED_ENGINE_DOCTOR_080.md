# CLI: the selected engine, not an unrelated Mihomo file, supplies binary evidence

The actual `doctor run --only version.binary_available --json` was exercised against temporary homes with invalid JSON, an unsupported active-reference schema, a valid unrecognized engine, an active sing-box, no selection, and the existing Mihomo/Concord controls. All five new cases used only non-executable (0644) inert data; the temporary filesystem was noexec, network sockets were denied, and no kernel or service was run. With read-only probes registered only for Mihomo and Concord, a selected sing-box or other unmatched engine produces `skip`, not an installation failure or a Mihomo repair hint. A broken selection is a structured `fail` without raw document text. When no profile is selected the CLI retains the default Mihomo probe. Under the existing report exit convention, skip-only returns 0; read the check status, not just the exit code.

| Same three integration-test executables | Observed |
| --- | --- |
| Test-only source `6c60d6de2c5d3ac04a098777e1d70405731621ef`, unchanged prior product binary `4b692a082e089d26ddbc031f059c7ba448462544ccc7b56640040f4772dce1c2` | 15/19, zero skipped, run `37042e82-31f0-4a46-abfd-137c709ae62d`. Four new checks failed: three cases incorrectly pointed at the non-executable Mihomo file, and the old explanation did not describe the selected-engine scope. |
| Fixed source `92db48e08bb712fff189e515acb4e39bbe3f993a`, CLI `52e4d228c20f0c4c11eb775aade9bdc7b55e5ad9ea76af45d9688c2e21880e48` | 19/19, zero skipped, run `699f445b-1d4e-481e-9b79-7cb0c376d657`. Separately, the file-backed stale profile reader passed 1/1 (`ed7d627d-8325-4f5f-a2d7-bb1b5751306b`, 85 unrelated unit cases unselected). |

```sh
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features --build-jobs 1 \
  --test doctor_active_engine --test doctor_read_only --test profile_read_engine
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features --build-jobs 1 \
  --bin infiltrator -E 'test(=context::profile_read::tests::a_catalog_read_rejects_a_changed_owner_or_new_revision_of_the_same_choice)'
```

This is a Linux CLI scope/diagnostic result, not a GUI, live-core, network, mobile, or CI receipt.
