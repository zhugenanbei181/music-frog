//! DNS workbench, hosts and diagnostic tools. Each operation uses
//! the shared editor or projection; only owner readbacks are displayed.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::dns::{
    DnsCoreSwitches, DnsEnhancedMode, DnsFakeIpFilterMode, DnsSettingsPatch, DnsSwitchField,
};
use infiltrator_contract::dns_self_heal::DnsSelfHealSnapshot;
use infiltrator_contract::surface_snapshot::{DnsPageSnapshot, DnsServerSnapshot, SurfaceSnapshot};
use infiltrator_presentation::dns_cache_actions::DnsCacheActions;
use infiltrator_presentation::dns_health_projection::project_dns_health;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use super::workspace_status;
use crate::components::ui;
use crate::components::ui_widgets;
use crate::store;

#[path = "dns_editors.rs"]
mod editors;
#[path = "dns_panels.rs"]
mod panels;
#[path = "dns_resolvers.rs"]
mod resolvers;

pub(crate) fn dns() -> NavPage {
    let heading = store::tr("nav_dns");
    let observed = computed(|| store::read(|s| s.map(|s| s.pages.dns.clone())));
    let config_ready =
        move || observed.with(|page| page.as_ref().and_then(workspace_status::ready).is_some());
    let cache_actions = signal(DnsCacheActions::default());
    let page = Owner::current();
    // Fold every published cache execution into the shared actions
    // model so its phase answers always describe the newest owner
    // readback, correlated by operation id.
    let cache = computed(|| store::read(|s| s.map(|s| s.dns_cache.clone())));
    effect(move || {
        if let Some(snapshot) = cache.get() {
            cache_actions.update(|actions| {
                actions.observe(&snapshot);
            });
        }
    });
    let rows = computed(|| store::read(|snapshot| rows_for(&store::locale(), snapshot)));
    nav_page().title(heading.clone()).child(
        scroll().test_id("dns-viewport").flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p_4()
                .child(workspace_status::banner(
                    "dns-settings-observation",
                    "dns_config_sec",
                    "workspace_settings_empty",
                    || store::read(|s| workspace_status::status(s.map(|s| &s.pages.dns))),
                ))
                .child(
                    when(config_ready, || {
                        ui::surface_card().p_3().child(
                            text(|| store::read(|s| summary_line(&store::locale(), s)))
                                .text_color(|| theme().muted_foreground),
                        )
                    })
                    .otherwise(view),
                )
                .child(
                    ui::surface_card()
                        .gap_3()
                        .p_3()
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    button()
                                        .on_press(move || {
                                            cache_actions.update(|actions| actions.show())
                                        })
                                        .disabled(move || cache_actions.with(|m| m.is_open()))
                                        .px_3()
                                        .py_2()
                                        .bg(|| theme().sidebar_accent)
                                        .border_1()
                                        .border_color(|| theme().border)
                                        .rounded(|| theme().radius)
                                        .child(ui_widgets::action_label(
                                            IconSemantic::Delete,
                                            TextRole::Body,
                                            || theme().foreground,
                                            || store::tr("dns_clear_cache_action"),
                                        )),
                                )
                                .child(editors::query()),
                        )
                        .child(
                            when(
                                move || cache_actions.with(|m| m.is_open()),
                                move || dynamic(move || panels::cache_panel(cache_actions, page)),
                            )
                            .otherwise(view),
                        )
                        .child(editors::hosts()),
                )
                .child(panels::leak_section())
                .child(
                    when(config_ready, move || {
                        dynamic(move || {
                            observed.with(|page| {
                                dns_controls(page.as_ref().and_then(workspace_status::ready))
                            })
                        })
                    })
                    .otherwise(view),
                )
                // An Empty runtime page may still carry independent probe observations.
                .child(dynamic(move || {
                    observed.with(|page| {
                        let mut probes = view();
                        if let Some(data) = page.as_ref().and_then(|page| {
                            matches!(page.status, PageStatus::Ready | PageStatus::Empty)
                                .then_some(page.data.as_ref())
                                .flatten()
                        }) {
                            probes = probes.child(panels::probe_section(data));
                        }
                        probes
                    })
                }))
                .child(resolvers::resolver_form())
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
                        Row::Switch {
                            field,
                            label,
                            enabled,
                        } => view().child(switch_row(field, label, enabled)),
                    },
                )),
        ),
    )
}

/// One rendered line: a section header, one observed DNS fact, or
/// one pressable core switch carrying its readback value.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Section {
        title: String,
    },
    Entry {
        label: String,
        detail: String,
    },
    Switch {
        field: DnsSwitchField,
        label: String,
        enabled: bool,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Section { title } => format!("section:{title}"),
            Self::Entry { label, detail } => format!("entry:{label}:{detail}"),
            Self::Switch {
                field,
                label,
                enabled,
            } => format!("switch:{field:?}:{label}:{enabled}"),
        }
    }
}

fn ready_configuration(snapshot: &SurfaceSnapshot) -> Option<&DnsPageSnapshot> {
    workspace_status::ready(&snapshot.pages.dns)
}

fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(data) = snapshot.and_then(ready_configuration) else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    format!(
        "{}: {}",
        lang.text("dns_field_enhanced_mode"),
        enhanced_mode_word(data.enhanced_mode)
    )
}

fn enhanced_mode_word(mode: DnsEnhancedMode) -> String {
    match mode {
        DnsEnhancedMode::FakeIp => "fake-ip".to_owned(),
        DnsEnhancedMode::RedirHost => "redir-host".to_owned(),
        // The key is cleared in the profile: an observed absence, not
        // an unobserved value, so it must not read as 未观测.
        DnsEnhancedMode::Unmapped => "—".to_owned(),
    }
}

fn switch_label_key(field: DnsSwitchField) -> &'static str {
    match field {
        DnsSwitchField::Enable => "dns_field_enable",
        DnsSwitchField::Ipv6 => "dns_field_ipv6",
        DnsSwitchField::Cache => "dns_field_cache",
        DnsSwitchField::UseHosts => "dns_field_use_hosts",
        DnsSwitchField::UseSystemHosts => "dns_field_use_system_hosts",
        DnsSwitchField::RespectRules => "dns_field_respect_rules",
    }
}

fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(data) = snapshot.and_then(ready_configuration) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for field in DnsSwitchField::ALL {
        rows.push(Row::Switch {
            field,
            label: lang.text(switch_label_key(field)).into_owned(),
            enabled: data.switches.value(field),
        });
    }
    rows.push(Row::Entry {
        label: lang.text("dns_field_cache").into_owned(),
        detail: data.cache_entries.to_string(),
    });
    if !data.fake_ip_range.trim().is_empty() {
        rows.push(Row::Entry {
            label: lang.text("dns_field_fake_range").into_owned(),
            detail: data.fake_ip_range.clone(),
        });
    }
    rows.push(Row::Section {
        title: lang.text("dns_field_nameserver").into_owned(),
    });
    if data.servers.is_empty() {
        rows.push(Row::Entry {
            label: lang.text("shell_readout_unknown").into_owned(),
            detail: String::new(),
        });
    }
    for server in &data.servers {
        rows.push(server_row(server));
    }
    rows.extend(self_heal_rows(&lang, &data.self_heal));
    rows
}

/// The self-heal readback lines through the shared health
/// projection: the overall state as the section title, then one
/// entry per observed check (kind, state word, host detail and
/// the projected suggested fix when one exists). With no checks
/// observed the projection's empty line renders instead.
fn self_heal_rows(lang: &Lang<'_>, snapshot: &DnsSelfHealSnapshot) -> Vec<Row> {
    let display = project_dns_health(snapshot, lang);
    let mut rows = vec![Row::Section {
        title: display.overall,
    }];
    if display.rows.is_empty() {
        rows.push(Row::Entry {
            label: display.empty,
            detail: String::new(),
        });
        return rows;
    }
    for row in &display.rows {
        let mut detail = format!("{} \u{00b7} {}", row.state, row.detail);
        if let Some(fix) = &row.fix {
            detail.push_str(&format!(" \u{00b7} {fix}"));
        }
        rows.push(Row::Entry {
            label: row.kind.clone(),
            detail,
        });
    }
    rows
}

/// The typed patch that flips exactly one core switch over the
/// readback switches: every other field rides along untouched
/// because the patch struct carries the whole switches block.
fn switch_patch_intent(switches: DnsCoreSwitches, field: DnsSwitchField) -> CommandIntent {
    let mut switches = switches;
    switches.set(field, !switches.value(field));
    CommandIntent::ApplyDnsSettings {
        patch: DnsSettingsPatch {
            switches: Some(switches),
            ..DnsSettingsPatch::default()
        },
    }
}

/// The typed patch that selects one mapping (enhanced) mode.
fn enhanced_patch_intent(mode: DnsEnhancedMode) -> CommandIntent {
    CommandIntent::ApplyDnsSettings {
        patch: DnsSettingsPatch {
            enhanced_mode: Some(mode),
            ..DnsSettingsPatch::default()
        },
    }
}

/// The typed patch that selects one fake-IP filter mode.
fn filter_patch_intent(mode: DnsFakeIpFilterMode) -> CommandIntent {
    CommandIntent::ApplyDnsSettings {
        patch: DnsSettingsPatch {
            filter_mode: Some(mode),
            ..DnsSettingsPatch::default()
        },
    }
}

#[derive(PartialEq, Eq)]
struct ConfigurationTarget {
    scope: Option<CoreScope>,
    profile: Option<String>,
}

fn configuration_target(snapshot: Option<&SurfaceSnapshot>) -> Option<ConfigurationTarget> {
    let snapshot = snapshot?;
    ready_configuration(snapshot)?;
    Some(ConfigurationTarget {
        scope: snapshot.core.scope(),
        profile: snapshot.dns_hosts.data.as_ref().map(|p| p.profile.clone()),
    })
}

fn dispatch_intent(mut intent: CommandIntent) {
    let target = if let CommandIntent::ApplyDnsSettings { patch } = &mut intent {
        // A delayed press must not turn an unobserved configuration into a write.
        let Some(target) = store::read(configuration_target) else {
            return;
        };
        patch.expected_profile.clone_from(&target.profile);
        Some(target)
    } else {
        None
    };
    let command = store::dispatch(intent);
    spawn(async move {
        if target.is_some() && store::read(configuration_target) != target {
            return;
        }
        if let Err(error) = command.await {
            log::warn!("nsh dns: dispatch failed: {error}");
        }
    });
}

/// One pressable core-switch row: the label plus a state-word
/// button. The press re-reads the snapshot so the flip always
/// negates the newest observed value, never the rendered one.
fn switch_row(field: DnsSwitchField, label: String, enabled: bool) -> impl IntoElement {
    let word = if enabled { "enabled" } else { "disabled" };
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text(label)
                .text_size(ui::role_size(TextRole::Body))
                .text_color(move || theme().foreground),
        )
        .child(
            button()
                .on_press(move || {
                    let Some(snapshot) = store::snapshot() else {
                        return;
                    };
                    let Some(data) = ready_configuration(&snapshot) else {
                        return;
                    };
                    dispatch_intent(switch_patch_intent(data.switches, field));
                })
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr(word))
                        .text_size(ui::role_size(TextRole::Micro))
                        .text_color(move || theme().foreground),
                ),
        )
}

/// The mapping-mode and filter-mode pill rows. Selected state is
/// the snapshot readback; a press patches only that one field.
fn dns_controls(data: Option<&DnsPageSnapshot>) -> impl IntoElement + use<> {
    let Some(data) = data else {
        return view();
    };
    let current_mode = data.enhanced_mode;
    let current_filter = data.filter_mode;
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(pill(
                    "dns_mode_fakeip",
                    current_mode == DnsEnhancedMode::FakeIp,
                    enhanced_patch_intent(DnsEnhancedMode::FakeIp),
                ))
                .child(pill(
                    "dns_mode_redirhost",
                    current_mode == DnsEnhancedMode::RedirHost,
                    enhanced_patch_intent(DnsEnhancedMode::RedirHost),
                ))
                .child(pill(
                    "dns_mode_none",
                    current_mode == DnsEnhancedMode::Unmapped,
                    enhanced_patch_intent(DnsEnhancedMode::Unmapped),
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text(move || store::tr("dns_filter_label"))
                        .text_color(move || theme().muted_foreground),
                )
                .child(pill(
                    "dns_filter_blacklist",
                    current_filter == DnsFakeIpFilterMode::Blacklist,
                    filter_patch_intent(DnsFakeIpFilterMode::Blacklist),
                ))
                .child(pill(
                    "dns_filter_whitelist",
                    current_filter == DnsFakeIpFilterMode::Whitelist,
                    filter_patch_intent(DnsFakeIpFilterMode::Whitelist),
                ))
                .child(pill(
                    "dns_filter_rules",
                    current_filter == DnsFakeIpFilterMode::Rules,
                    filter_patch_intent(DnsFakeIpFilterMode::Rules),
                )),
        )
}

/// One selectable pill: selected exactly when the readback already
/// names it; the press itself is a no-op for the owner then.
fn pill(label_key: &'static str, selected: bool, intent: CommandIntent) -> impl IntoElement {
    button()
        .selected(selected)
        .disabled(selected)
        .bg(move || {
            if selected {
                theme().primary
            } else {
                theme().sidebar_accent
            }
        })
        .on_press(move || dispatch_intent(intent.clone()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(move || store::tr(label_key)).text_color(move || {
            if selected {
                theme().primary_foreground
            } else {
                theme().foreground
            }
        }))
}

fn server_row(server: &DnsServerSnapshot) -> Row {
    let latency = match server.latency_ms {
        Some(ms) => format!("{ms} ms"),
        None => "—".to_owned(),
    };
    let role = if server.is_fallback {
        Some("fallback")
    } else {
        None
    };
    let detail = match role {
        Some(role) => format!("{} · {latency} · {role}", server.protocol),
        None => format!("{} · {latency}", server.protocol),
    };
    Row::Entry {
        label: server.address.clone(),
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::panels::{
        cache_result, latency_display_lines, latency_test_intent, stun_display_lines,
        stun_probe_intent,
    };
    use super::*;
    use infiltrator_contract::dns::{DnsCoreSwitches, DnsFakeIpFilterMode};
    use infiltrator_contract::dns_latency::DnsLatencyReport;
    use infiltrator_contract::stun_probe::StunProbeReport;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::DnsPageSnapshot;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    pub(super) fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.dns = PageData {
            status: PageStatus::Ready,
            data: Some(DnsPageSnapshot {
                enhanced_mode: DnsEnhancedMode::FakeIp,
                cache_entries: 128,
                fake_ip_range: "198.18.0.1/16".to_owned(),
                servers: vec![DnsServerSnapshot {
                    address: "https://dns.example/dns-query".to_owned(),
                    protocol: "doh".to_owned(),
                    latency_ms: Some(42),
                    is_fallback: false,
                    tags: Vec::new(),
                }],
                switches: DnsCoreSwitches {
                    enable: true,
                    ipv6: false,
                    cache: true,
                    use_hosts: false,
                    use_system_hosts: false,
                    respect_rules: true,
                },
                filter_mode: DnsFakeIpFilterMode::Blacklist,
                default_nameserver: Vec::new(),
                fallback_policy: Default::default(),
                fake_ip_filter: Vec::new(),
                proxy_server_nameserver: Vec::new(),
                direct_nameserver: Vec::new(),
                fake_ip_pool: Default::default(),
                latency: Default::default(),
                stun: Default::default(),
                self_heal: Default::default(),
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_switches_cache_range_and_servers() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        // 6 switches + cache + fake range + section + 1 server
        // + self-heal section + its empty line (no checks observed)
        assert_eq!(rows.len(), 12);
        match &rows[0] {
            Row::Switch {
                field,
                label,
                enabled,
            } => {
                assert_eq!(*field, DnsSwitchField::Enable);
                assert!(label.contains("enable"), "{label}");
                assert!(*enabled, "enable switch readback is on");
            }
            other => panic!("first row must be the enable switch: {other:?}"),
        }
        match &rows[1] {
            Row::Switch { field, enabled, .. } => {
                assert_eq!(*field, DnsSwitchField::Ipv6);
                assert!(!*enabled, "ipv6 switch readback is off");
            }
            other => panic!("second row must be the ipv6 switch: {other:?}"),
        }
        match &rows[7] {
            Row::Entry { detail, .. } => assert_eq!(detail, "198.18.0.1/16"),
            other => panic!("eighth row must be the fake-ip range: {other:?}"),
        }
        match &rows[9] {
            Row::Entry { label, detail } => {
                assert!(label.contains("dns.example"), "{label}");
                assert!(detail.contains("42 ms"), "{detail}");
            }
            other => panic!("tenth row must be the server: {other:?}"),
        }
        match &rows[10] {
            Row::Section { title } => {
                assert_eq!(
                    *title,
                    Lang("zh-CN").text("dns_self_heal_unknown"),
                    "the overall state titles the self-heal section"
                );
            }
            other => panic!("eleventh row must be the self-heal section: {other:?}"),
        }
        assert!(summary_line("zh-CN", Some(&snapshot)).contains("fake-ip"));
    }

    #[test]
    fn self_heal_rows_render_each_observed_check() {
        use infiltrator_contract::dns_self_heal::{
            DnsSelfHealCheck, DnsSelfHealKind, DnsSelfHealState,
        };
        let snapshot = DnsSelfHealSnapshot::new(vec![DnsSelfHealCheck {
            kind: DnsSelfHealKind::ListenPort,
            state: DnsSelfHealState::Healthy,
            detail: "listen port free".to_owned(),
            fix: None,
        }]);
        let rows = self_heal_rows(&Lang("zh-CN"), &snapshot);
        assert_eq!(rows.len(), 2);
        match &rows[1] {
            Row::Entry { label, detail } => {
                assert!(!label.is_empty(), "{label}");
                assert!(detail.contains("listen port free"), "{detail}");
            }
            other => panic!("second row must be the check entry: {other:?}"),
        }
    }

    #[test]
    fn patch_intents_carry_only_the_changed_field() {
        let switches = DnsCoreSwitches {
            enable: true,
            ipv6: false,
            cache: true,
            use_hosts: false,
            use_system_hosts: false,
            respect_rules: true,
        };
        match switch_patch_intent(switches, DnsSwitchField::Ipv6) {
            CommandIntent::ApplyDnsSettings { patch } => {
                let flipped = patch.switches.unwrap();
                assert!(flipped.ipv6, "only the pressed switch flips");
                assert!(flipped.enable && flipped.cache && flipped.respect_rules);
                assert!(!flipped.use_hosts && !flipped.use_system_hosts);
                assert!(patch.enhanced_mode.is_none() && patch.filter_mode.is_none());
            }
            other => panic!("expected a dns settings patch: {other:?}"),
        }
        match enhanced_patch_intent(DnsEnhancedMode::RedirHost) {
            CommandIntent::ApplyDnsSettings { patch } => {
                assert_eq!(patch.enhanced_mode, Some(DnsEnhancedMode::RedirHost));
                assert!(patch.switches.is_none() && patch.filter_mode.is_none());
            }
            other => panic!("expected a dns settings patch: {other:?}"),
        }
        match filter_patch_intent(DnsFakeIpFilterMode::Rules) {
            CommandIntent::ApplyDnsSettings { patch } => {
                assert_eq!(patch.filter_mode, Some(DnsFakeIpFilterMode::Rules));
                assert!(patch.switches.is_none() && patch.enhanced_mode.is_none());
            }
            other => panic!("expected a dns settings patch: {other:?}"),
        }
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }

    #[test]
    fn probe_intents_and_unprobed_readbacks_are_honest() {
        assert_eq!(latency_test_intent(), CommandIntent::TestDnsLatency);
        assert_eq!(stun_probe_intent(), CommandIntent::RunStunProbe);
        // The default reports are non-results: the latency summary
        // names its unsupported state and the STUN status says not
        // probed yet, instead of inventing measurements.
        let latency_lines = latency_display_lines("zh-CN", &DnsLatencyReport::default());
        assert!(latency_lines.len() >= 2, "{latency_lines:?}");
        assert!(
            latency_lines.iter().all(|line| !line.is_empty()),
            "summary and empty lines both render: {latency_lines:?}"
        );
        let stun_lines = stun_display_lines("zh-CN", &StunProbeReport::default());
        assert_eq!(
            stun_lines[0],
            Lang("zh-CN").text("dns_stun_unknown"),
            "an unprobed STUN report says so instead of inventing a mapping"
        );
    }
    #[test]
    fn nameserver_draft_seeds_from_primary_servers_and_patches_parsed() {
        let snapshot = fixture_snapshot();
        let data = snapshot.pages.dns.data.as_ref().unwrap();
        use infiltrator_contract::dns_form::DnsWorkbenchForm;
        let mut with_fallback = data.clone();
        with_fallback.servers.push(DnsServerSnapshot {
            address: "9.9.9.9".to_owned(),
            protocol: "udp".to_owned(),
            latency_ms: None,
            is_fallback: true,
            tags: Vec::new(),
        });
        let mut draft = DnsWorkbenchForm::from_snapshot(&with_fallback);
        assert_eq!(draft.nameserver, "https://dns.example/dns-query");
        assert_eq!(draft.fallback, "9.9.9.9");
        draft.nameserver = " 1.1.1.1, https://dns.example/dns-query\n8.8.8.8,, ".into();
        draft.fallback = "9.9.9.9, 8.8.4.4".into();
        let patch = draft.patch();
        assert_eq!(
            patch.nameserver,
            Some(vec![
                "1.1.1.1".into(),
                "https://dns.example/dns-query".into(),
                "8.8.8.8".into()
            ])
        );
        assert_eq!(
            patch.fallback,
            Some(vec!["9.9.9.9".into(), "8.8.4.4".into()])
        );
    }
    #[test]
    fn cache_result_folds_accepted_rejected_and_failed_dispatches() {
        use infiltrator_contract::command::{CommandResult, RequestId};
        use lurker_core_contract::error::{ErrorCode, Failure};
        use lurker_core_ports::error::PortError;
        assert!(
            cache_result(Ok(CommandResult::Accepted {
                request_id: RequestId::new(19),
            }))
            .is_ok(),
            "any produced/accepted completion is a successful finish"
        );
        let rejected = Failure::new(ErrorCode::InvalidInput, "bad flush".to_owned(), false);
        let folded = cache_result(Err(PortError::Rejected(rejected))).unwrap_err();
        assert_eq!(folded.code, ErrorCode::InvalidInput);
        assert_eq!(folded.message, "bad flush");
        assert!(
            cache_result(Err(PortError::Failed("host gone".to_owned()))).is_err(),
            "other host failures fold into an is_err failure"
        );
    }
}
