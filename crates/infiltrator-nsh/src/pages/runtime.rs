//! The Runtime page (surface-local): the running core's lifecycle,
//! selected version and release-channel observations from the host's
//! snapshot. Lifecycle copy uses the same shared projection as the
//! Overview page. Kernel install/rollback actions are not wired yet.

use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::version::CoreChannelStatus;
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::TextCatalog;
use lurker_ui_presentation::core_status_projection::{failure_copy, lifecycle_copy};
use nsh_base::{nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn runtime() -> NavPage {
    let heading = store::tr("nav_runtime");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_runtime"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            view()
                .flex_1()
                .gap_2()
                .p_4()
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        lifecycle_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().foreground),
                )
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| match row.get_untracked() {
                        Row::Section { title } => view().child(
                            text(title)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        ),
                        Row::Entry { label, detail } => view()
                            .flex_col()
                            .gap_1()
                            .px_3()
                            .py_1()
                            .child(text(label).text_color(move || theme().foreground))
                            .child(text(detail).text_color(move || theme().muted_foreground)),
                    },
                )),
        )
}

/// One rendered line: a section header or one runtime fact.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Section { title: String },
    Entry { label: String, detail: String },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Section { title } => format!("section:{title}"),
            Self::Entry { label, detail } => format!("entry:{label}:{detail}"),
        }
    }
}

/// Lifecycle copy plus any observed failure reason, through the same
/// shared projection the Overview hero renders. No snapshot reads as
/// unobserved, never as stopped.
fn lifecycle_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let lifecycle = &snapshot.core.lifecycle;
    let state = lifecycle_copy(lifecycle, &lang);
    let reason = failure_copy(
        lifecycle,
        snapshot
            .core
            .failure
            .as_ref()
            .map(|failure| failure.message.as_str()),
        &lang,
    );
    if reason.is_empty() {
        state
    } else {
        format!("{state}: {reason}")
    }
}

/// Version entry plus one row per observed release channel. The
/// selected version falls back to the rollback journal's current
/// version, both owner facts, before reporting unobserved.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let version = snapshot
        .core
        .core_version
        .clone()
        .or_else(|| snapshot.versions.rollback.current.clone());
    let version_detail = match version {
        Some(version) => format!("{} {version}", lang.text("core_version")),
        None => lang.text("core_source_live_unknown_version").into_owned(),
    };
    let mut rows = vec![Row::Entry {
        label: lang.text("overview_core").into_owned(),
        detail: version_detail,
    }];
    if !snapshot.versions.channels.is_empty() {
        rows.push(Row::Section {
            title: lang.text("settings_kernel_mgmt").into_owned(),
        });
        for channel in &snapshot.versions.channels {
            let detail = match &channel.status {
                CoreChannelStatus::Ready { release } => {
                    format!(
                        "{} · {}",
                        channel.channel.channel_id.as_str(),
                        release.version
                    )
                }
                CoreChannelStatus::Failed { failure } => {
                    format!(
                        "{} · {}",
                        channel.channel.channel_id.as_str(),
                        failure.message
                    )
                }
            };
            rows.push(Row::Entry {
                label: channel.engine_id.as_str().to_owned(),
                detail,
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::version::{
        CoreChannelSnapshot, CoreRelease, EngineNeutralReleaseChannel, EngineReleaseChannel,
    };
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::EngineId;

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.core.core_version = Some("1.19.0".to_owned());
        let engine = EngineId::new("mihomo").unwrap();
        snapshot.versions.channels = vec![CoreChannelSnapshot {
            engine_id: engine.clone(),
            channel: EngineReleaseChannel::common(
                engine.clone(),
                EngineNeutralReleaseChannel::Stable,
            ),
            status: CoreChannelStatus::Ready {
                release: CoreRelease {
                    engine_id: engine,
                    version: "1.19.1".to_owned(),
                    release_date: "2026-12-01".to_owned(),
                },
            },
        }];
        snapshot
    }

    #[test]
    fn rows_carry_version_and_channel_facts() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 3);
        match &rows[0] {
            Row::Entry { detail, .. } => {
                assert!(detail.contains("1.19.0"), "{detail}");
            }
            other => panic!("first row must be the version entry: {other:?}"),
        }
        match &rows[2] {
            Row::Entry { label, detail } => {
                assert_eq!(label, "mihomo");
                assert!(detail.contains("1.19.1"), "{detail}");
            }
            other => panic!("last row must be the channel: {other:?}"),
        }
        assert!(!lifecycle_line("zh-CN", Some(&snapshot)).is_empty());
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            lifecycle_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
