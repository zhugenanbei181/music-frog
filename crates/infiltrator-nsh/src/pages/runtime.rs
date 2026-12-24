//! Engine-neutral metadata, checks and journal-backed rollback.
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::core_capabilities::{CapabilityAccess, CoreOperation, VersionOperation};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::version::CoreChannelStatus;
use infiltrator_presentation::settings_status_projection::{
    CoreResourceFacts, OfflineStartupFacts, format_integrity, format_rollback_target,
    project_core_resources, project_offline_startup,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use super::overview::{lifecycle_line, version_line};
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::{nav, route::Route, store};
use infiltrator_contract::design_resources::{IconSemantic, TextRole};

#[path = "runtime_speedtest.rs"]
mod speedtest;

/// Compact pill entry for the Overview hero header so runtime stays one tap away
/// without expanding vertical chrome above the fold.
pub(super) fn compact_entry() -> impl IntoElement {
    let opener = element_ref();
    button()
        .test_id("workspace-open-runtime")
        .element_ref(&opener)
        .on_press(move || {
            nav::push_from(Route::Runtime, opener);
        })
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py(px(3.0))
        .rounded(px(999.0))
        .bg(|| theme().background)
        .border_1()
        .border_color(|| theme().border)
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        })
        .child(ui_widgets::icon_svg(IconSemantic::Server, 12.0, || {
            ui::tone_ink(Tone::Accent)
        }))
        .child(
            text(|| store::tr("settings_kernel_mgmt"))
                .text_size(ui::role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(|| theme().foreground),
        )
        .child(ui_widgets::icon_svg(
            IconSemantic::ChevronRight,
            12.0,
            || theme().muted_foreground,
        ))
}

pub(super) fn entry() -> impl IntoElement {
    let opener = element_ref();
    ui_widgets::nav_row(
        "workspace-open-runtime",
        opener,
        IconSemantic::Server,
        Tone::Accent,
        || store::tr("settings_kernel_mgmt"),
        || store::tr("settings_sub_runtime"),
        move || {
            nav::push_from(Route::Runtime, opener);
        },
    )
}

pub(crate) fn runtime() -> NavPage {
    let rows = computed(|| store::read(|s| rows_for(&store::locale(), s)));
    nav_page().title(store::tr("settings_kernel_mgmt")).child(
        scroll().test_id("runtime-viewport").flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p_4()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            text(|| store::read(|s| lifecycle_line(&store::locale(), s)))
                                .text_color(|| theme().foreground),
                        )
                        .child(version_actions()),
                )
                .child(speedtest::section())
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    // The row's content is built inside `dynamic`, so a fact
                    // the owner changes is read again when the row's item
                    // signal changes: the row keeps its identity and its
                    // place in the list, and only the text it shows moves.
                    move |row, _| {
                        dynamic(move || match row.get() {
                            Row::Section { title } => view().child(
                                text(title)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(|| theme().foreground),
                            ),
                            Row::Facts { items } => {
                                let mut grid = view().flex_row().flex_wrap().gap_2();
                                for fact in items {
                                    let mut card = ui::row_card()
                                        .flex_col()
                                        .flex_1()
                                        .min_w(px(180.0))
                                        .gap_1()
                                        .px_3()
                                        .py_2()
                                        .child(
                                            text(fact.label)
                                                .text_size(ui::role_size(TextRole::Micro))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(|| theme().muted_foreground),
                                        );
                                    if let Some(context) = fact.context {
                                        card = card.child(
                                            text(context)
                                                .text_size(ui::role_size(TextRole::Micro))
                                                .text_color(|| theme().muted_foreground),
                                        );
                                    }
                                    grid = grid.child(
                                        card.child(
                                            text(fact.detail)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .tabular_nums()
                                                .text_color(|| theme().foreground),
                                        ),
                                    );
                                }
                                grid
                            }
                            Row::Offline { label, facts } => ui::row_card()
                                .flex_col()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .child(text(label).text_color(|| theme().foreground))
                                .child(
                                    view()
                                        .grid()
                                        .grid_cols(3u16)
                                        .gap_2()
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Shield,
                                            Tone::Accent,
                                            "core_offline_policy_label",
                                            move || facts.policy.clone(),
                                        ))
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Activity,
                                            Tone::Success,
                                            "core_offline_state_title",
                                            move || facts.state.clone(),
                                        ))
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::FileText,
                                            Tone::Neutral,
                                            "core_offline_config_title",
                                            move || facts.config.clone(),
                                        ))
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Server,
                                            Tone::Warning,
                                            "core_offline_binary_title",
                                            move || facts.binary.clone(),
                                        ))
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Globe,
                                            Tone::Neutral,
                                            "core_offline_geoip_title",
                                            move || facts.geoip.clone(),
                                        ))
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Network,
                                            Tone::Neutral,
                                            "core_offline_remote_title",
                                            move || facts.remote.clone(),
                                        )),
                                ),
                            Row::Resources { label, facts } => ui::row_card()
                                .flex_col()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .child(text(label).text_color(|| theme().foreground))
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Server,
                                            Tone::Accent,
                                            "settings_core_memory_title",
                                            move || facts.memory.clone(),
                                        ))
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Activity,
                                            Tone::Success,
                                            "settings_core_cpu_title",
                                            move || facts.cpu.clone(),
                                        ))
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Target,
                                            Tone::Neutral,
                                            "settings_core_memory_limit_title",
                                            move || facts.memory_limit.clone(),
                                        ))
                                        .child(ui_widgets::metric_card(
                                            IconSemantic::Refresh,
                                            Tone::Warning,
                                            "settings_core_gc_title",
                                            move || facts.gc.clone(),
                                        )),
                                ),
                        })
                    },
                )),
        ),
    )
}

/// A second press must refer to exactly the version pair the user saw.
/// A poll can change the journal even without changing the Core session.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rollback {
    scope: CoreScope,
    revision: u64,
    current: Option<String>,
    target: String,
}

fn rollback(snapshot: &SurfaceSnapshot) -> Option<Rollback> {
    let scope = snapshot.core.scope()?;
    let versions = &snapshot.versions;
    let journal = &versions.rollback;
    if scope.identity.engine != versions.engine_id || scope.identity.engine != journal.engine_id {
        return None;
    }
    Some(Rollback {
        scope,
        revision: versions.revision,
        current: journal.current.clone(),
        target: journal.target.clone().filter(|v| !v.trim().is_empty())?,
    })
}

fn available_rollback(snapshot: Option<&SurfaceSnapshot>) -> Option<Rollback> {
    let s = snapshot?;
    if store::capability(s, CoreOperation::Version(VersionOperation::Rollback))
        != Some(CapabilityAccess::Supported)
    {
        return None;
    }
    rollback(s)
}

fn version_actions() -> impl IntoElement {
    let busy = signal(false);
    let armed = signal(None::<Rollback>);
    let candidate = computed(|| store::read(available_rollback));
    let inspect = computed(|| {
        store::read(|s| {
            s.is_some_and(|s| {
                store::capability(s, CoreOperation::Version(VersionOperation::Inspect)).is_some()
            })
        })
    });
    effect(move || {
        let latest = candidate.get();
        if armed.get_untracked() != latest {
            armed.set(None);
        }
    });
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            button()
                .test_id("runtime-check")
                .disabled(move || busy.get() || !inspect.get())
                .on_press(move || {
                    if inspect.get() {
                        armed.set(None);
                        store::run_once(busy, CommandIntent::CheckUpdates);
                    }
                })
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .child(ui_widgets::action_label(
                    IconSemantic::Refresh,
                    TextRole::Body,
                    move || {
                        if inspect.get() {
                            theme().foreground
                        } else {
                            theme().muted_foreground
                        }
                    },
                    || store::tr("settings_check_update"),
                )),
        )
        .child(
            button()
                .test_id("runtime-rollback")
                .disabled(move || {
                    busy.get() || candidate.with(Option::is_none) || armed.with(Option::is_some)
                })
                .on_press(move || armed.set(candidate.get()))
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .child(ui_widgets::action_label(
                    IconSemantic::Refresh,
                    TextRole::Body,
                    move || {
                        if candidate.with(Option::is_some) {
                            theme().foreground
                        } else {
                            theme().muted_foreground
                        }
                    },
                    || store::tr("settings_core_rollback_title"),
                )),
        )
        .child(
            button()
                .test_id("runtime-confirm")
                .disabled(move || {
                    busy.get() || armed.with(Option::is_none) || armed.get() != candidate.get()
                })
                .on_press(move || {
                    if armed.with(Option::is_some) && armed.get() == store::read(available_rollback)
                    {
                        armed.set(None);
                        store::run_once(busy, CommandIntent::RollbackCore);
                    }
                })
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .child(
                            text(move || {
                                armed.with(|a| {
                                    a.as_ref().map_or_else(String::new, |_| {
                                        store::tr("core_rollback_action")
                                    })
                                })
                            })
                            .text_color(|| theme().destructive),
                        )
                        .child(
                            text(move || {
                                armed.with(|a| {
                                    a.as_ref().map_or_else(String::new, |a| {
                                        format!(
                                            "{} → {}",
                                            a.current.as_deref().unwrap_or("—"),
                                            a.target
                                        )
                                    })
                                })
                            })
                            .text_color(|| theme().destructive),
                        ),
                ),
        )
        .child(
            when(
                move || armed.with(Option::is_some),
                move || {
                    button()
                        .px_3()
                        .py_2()
                        .on_press(move || armed.set(None))
                        .child(text(|| store::tr("btn_cancel")).text_color(|| theme().foreground))
                },
            )
            .otherwise(view),
        )
}

/// One label/value fact. Consecutive facts render in a wrapped tile grid
/// so a page of single-line readbacks does not become a column of
/// full-width cards.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Fact {
    label: String,
    /// A second named fact qualifying the row (a release channel beside its
    /// engine), rendered between the label and the detail.
    context: Option<String>,
    detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Section {
        title: String,
    },
    /// Consecutive facts share one tile grid; a section or a metric block
    /// starts a new one.
    Facts {
        items: Vec<Fact>,
    },
    /// The observed core resources, each fact in its own metric card.
    Resources {
        label: String,
        facts: CoreResourceFacts,
    },
    /// The offline-startup facts, each in its own metric card.
    Offline {
        label: String,
        facts: OfflineStartupFacts,
    },
}

impl Row {
    /// The key names the row, not its facts: a keyed list keeps the element
    /// that holds the keyboard focus, and a fact that changes while the row
    /// stays mounted is read again at render time (the row's content is
    /// built inside `dynamic`), so the row need not be remade to show it.
    ///
    /// A key that carried the values would remake the row on every
    /// readback, and a remade row drops the focus and retires whatever the
    /// user had open in it.
    fn key(&self) -> String {
        match self {
            Self::Section { title } => format!("section:{title}"),
            // The facts of one grid share a tile grid, so the grid is one
            // row: its identity is the set of labels it shows, and each
            // label's value is read again when the owner publishes it.
            Self::Facts { items } => format!(
                "facts:{}",
                items
                    .iter()
                    .map(|fact| fact.label.as_str())
                    .collect::<Vec<_>>()
                    .join("|")
            ),
            Self::Resources { label, .. } => format!("resources:{label}"),
            Self::Offline { label, .. } => format!("offline:{label}"),
        }
    }
}

/// Append one fact to the trailing grid, or open a new one when the last
/// row is not a fact grid.
fn push_fact(rows: &mut Vec<Row>, label: String, detail: String) {
    push_item(
        rows,
        Fact {
            label,
            context: None,
            detail,
        },
    );
}

/// Append one already-assembled fact, keeping the trailing grid together.
fn push_item(rows: &mut Vec<Row>, fact: Fact) {
    if let Some(Row::Facts { items }) = rows.last_mut() {
        items.push(fact);
    } else {
        rows.push(Row::Facts { items: vec![fact] });
    }
}

fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(s) = snapshot else {
        return Vec::new();
    };
    let entry = |rows: &mut Vec<Row>, key: &str, detail: String| {
        push_fact(rows, lang.text(key).into_owned(), detail);
    };
    let mut rows = Vec::new();
    entry(&mut rows, "overview_core", version_line(locale, Some(s)));
    if let Some(settings) = s
        .pages
        .settings
        .data
        .as_ref()
        .filter(|data| !data.core_channel.trim().is_empty())
    {
        entry(
            &mut rows,
            "settings_core_channel_title",
            settings.core_channel.clone(),
        );
    }
    let versions = &s.versions;
    let same_engine = s
        .core
        .identity
        .as_ref()
        .is_none_or(|id| id.engine == versions.engine_id);
    if same_engine && !versions.channels.is_empty() {
        rows.push(Row::Section {
            title: lang.text("settings_kernel_mgmt").into_owned(),
        });
        for channel in &versions.channels {
            let detail = match &channel.status {
                CoreChannelStatus::Ready { release } => release.version.clone(),
                CoreChannelStatus::Failed { failure } => redact_line(&failure.message, &[]),
            };
            push_item(
                &mut rows,
                Fact {
                    label: channel.engine_id.as_str().to_owned(),
                    context: Some(channel.channel.channel_id.as_str().to_owned()),
                    detail,
                },
            );
        }
    }
    if same_engine {
        if let Some(failure) = &versions.channel_failure {
            entry(
                &mut rows,
                "settings_check_update",
                redact_line(&failure.message, &[]),
            );
        }
        if versions.rollback.engine_id == versions.engine_id {
            entry(
                &mut rows,
                "settings_core_rollback_title",
                format_rollback_target(versions, &lang),
            );
        }
        entry(
            &mut rows,
            "settings_artifact_integrity_title",
            format_integrity(&versions.verification, &lang),
        );
    }
    rows.push(Row::Resources {
        label: lang.text("settings_core_resources_title").into_owned(),
        facts: project_core_resources(&s.resources, &lang),
    });
    rows.push(Row::Offline {
        label: lang.text("settings_offline_startup_title").into_owned(),
        facts: project_offline_startup(&s.offline_startup, &lang),
    });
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
        assert!(rows.len() >= 5);
        match &rows[0] {
            Row::Facts { items } => {
                assert!(items[0].detail.contains("1.19.0"), "{}", items[0].detail);
            }
            other => panic!("first row must be the version facts: {other:?}"),
        }
        match &rows[2] {
            Row::Facts { items } => {
                assert_eq!(items[0].label, "mihomo");
                assert!(items[0].detail.contains("1.19.1"), "{}", items[0].detail);
            }
            other => panic!("last row must be the channel: {other:?}"),
        }
        assert!(!lifecycle_line("zh-CN", Some(&snapshot)).is_empty());
    }

    #[test]
    fn a_replaced_engine_cannot_inherit_the_previous_rollback_or_version() {
        use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreVersion};
        let mut s = fixture_snapshot();
        s.versions.rollback.target = Some("1.18.0".into());
        s.core.identity = Some(CoreIdentity::new(
            s.versions.engine_id.clone(),
            CoreInstanceId::new("local").unwrap(),
            None,
        ));
        let first = rollback(&s).expect("journal matches");
        s.versions.revision += 1;
        assert_ne!(Some(first), rollback(&s));
        s.core.core_version = None;
        s.core.identity = Some(CoreIdentity::new(
            EngineId::new("concord").unwrap(),
            CoreInstanceId::new("rust").unwrap(),
            Some(CoreVersion::new("0.80").unwrap()),
        ));
        assert!(rollback(&s).is_none());
        let rendered = rows_for("zh-CN", Some(&s));
        let Row::Facts { items } = &rendered[0] else {
            panic!()
        };
        let detail = &items[0].detail;
        assert!(
            detail.contains("concord") && detail.contains("0.80"),
            "{detail}"
        );
        assert!(!rendered.iter().any(|row| row.key().contains("mihomo")));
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
