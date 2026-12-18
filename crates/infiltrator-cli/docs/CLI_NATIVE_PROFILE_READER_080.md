### CLI profile reads use the selected native engine, including a shared profile name

> 层级：L3

The production CLI fixture selects `office` in three native catalogs beneath a custom path containing a space: Mihomo and Concord YAML, and sing-box JSON. It exercises `profile list`, `profile show [name]`, and `profile current`; an unregistered engine must not fall back to a same-name Mihomo document. With no product selection, the legacy Mihomo catalog can still be browsed, but there is no current profile. List and document reads reject a different durable selection or a new revision of the same selection. A named `show` loads that document rather than loading unrelated catalog entries.

| Offline Linux x86_64 fixture | Result |
| --- | --- |
| Baseline product CLI (public `f9fa75e4` behavior; test-only source `9772764bec226c1829c9cbec7076e9bfb01023af`) | 12/14, no skips: old doctor 9/9, new reads 3/5. `sing_box_reads_its_own_native_json` actually listed Mihomo YAML instead of selected sing-box JSON, and `unknown_engine_cannot_fall_back_to_same_name_mihomo` found an unregistered selected engine could read Mihomo inventory. Run `a7623108-51e7-40d1-a5bf-c436603d4d62`. |
| Fixed source `c77e082056df88349fe5abd66343a72d6bde0e6f` | 14/14, no skips: five new command cases and nine previous diagnostics, run `b9df585b-756a-4568-a948-590229fd4de2`. Separate file-backed stale-owner/revision test: 1/1, 85 other binary tests deliberately unselected, run `1ed7c557-bf1e-4ad3-8485-0fe55441fd49`. |

Rerun from the workspace root with the locked dependencies present:

```sh
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features --build-jobs 1 \
  --test profile_read_engine --test doctor_read_only --test doctor_active_engine
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features --build-jobs 1 \
  --bin infiltrator -E 'test(=context::profile_read::tests::a_catalog_read_rejects_a_changed_owner_or_new_revision_of_the_same_choice)'
```

The three integration-test executables were byte-identical between red and green (profile-read test binary SHA-256 `c87f9b73e2ae0aa7488e20be4421eac8bd21c4981d190faeba84e0b10c6c480b`). The production CLI SHA-256 changed from `54d7cad1fd42013df7f1329d208f172bd6d8428aaf7d9f02f80c5fea023233eb` to `4b692a082e089d26ddbc031f059c7ba448462544ccc7b56640040f4772dce1c2`. Private write layers were used for Cargo and the fixtures; the underlying previously shared artifact stayed `ae0a9bf871ce7c8fd9e1681ca27ae04da34dbf93eda0fb4e2de038073692e563`. This tests Linux local CLI reads and a synthetic file-backed selection, not a live kernel, system proxy, VPN, real credentials, device, hosted CI, or CLI profile mutation commands.
