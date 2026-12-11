//! The Dns page: the active profile's DNS facts from the host's DNS
//! snapshot — mapping mode, the six core switches, cache size, fake-IP
//! range and the resolver list. The six switches and the mapping /
//! filter mode pills edit through the shared DNS settings patch,
//! each press carrying only the field it changes over the latest
//! readback. The primary nameserver list edits through the same
//! patch over a draft seeded from the readback servers; the
//! fallback list edits through the same patch shape. Latency
//! probing, the STUN egress probe and the self-heal readback are
//! rendered from the snapshot reports; hosts editing is not
//! wired yet and is deliberately absent.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::dns::{
    DnsCoreSwitches, DnsEnhancedMode, DnsFakeIpFilterMode, DnsSettingsPatch, DnsSwitchField,
    join_server_list, parse_server_list,
};
use infiltrator_contract::dns_latency::DnsLatencyReport;
use infiltrator_contract::dns_self_heal::DnsSelfHealSnapshot;
use infiltrator_contract::stun_probe::StunProbeReport;
use infiltrator_contract::surface_snapshot::{DnsPageSnapshot, DnsServerSnapshot, SurfaceSnapshot};
use infiltrator_presentation::dns_health_projection::project_dns_health;
use infiltrator_presentation::dns_latency_projection::project_dns_latency;
use infiltrator_presentation::stun_projection::project_stun;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn dns() -> NavPage {
    let heading = store::tr("nav_dns");
    let nameserver_draft = signal(String::new());
    let seeded_servers = signal(String::new());
    let fallback_draft = signal(String::new());
    let seeded_fallback = signal(String::new());
    // Seed the nameserver draft from the primary readback servers
    // exactly when that list changes: a refresh carrying the same
    // list never clobbers an in-flight edit, and an applied change
    // reseeds from the new readback.
    effect(move || {
        let Some(snapshot) = store::snapshot() else {
            return;
        };
        let Some(data) = snapshot.pages.dns.data.as_ref() else {
            return;
        };
        let joined = servers_text(data, false);
        if seeded_servers.get() != joined {
            seeded_servers.set(joined.clone());
            nameserver_draft.set(joined);
        }
        let joined_fallback = servers_text(data, true);
        if seeded_fallback.get() != joined_fallback {
            seeded_fallback.set(joined_fallback.clone());
            fallback_draft.set(joined_fallback);
        }
    });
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
                    text(move || store::tr("nav_dns"))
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
                        summary_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    when(
                        move || {
                            store::snapshot()
                                .is_some_and(|snapshot| snapshot.pages.dns.data.is_some())
                        },
                        dns_controls,
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || {
                            store::snapshot()
                                .is_some_and(|snapshot| snapshot.pages.dns.data.is_some())
                        },
                        move || {
                            server_list_editor("dns_nameservers_title", nameserver_draft, false)
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || {
                            store::snapshot()
                                .is_some_and(|snapshot| snapshot.pages.dns.data.is_some())
                        },
                        move || server_list_editor("dns_fallback", fallback_draft, true),
                    )
                    .otherwise(view),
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
                        Row::Switch {
                            field,
                            label,
                            enabled,
                        } => view().child(switch_row(field, label, enabled)),
                    },
                )),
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
            Self::Switch { field, label, .. } => format!("switch:{field:?}:{label}"),
        }
    }
}

fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.pages.dns;
    let Some(data) = page.data.as_ref() else {
        return match &page.status {
            PageStatus::Failed { failure } => {
                format!(
                    "{}: {}",
                    lang.text("shell_readout_unknown"),
                    failure.message
                )
            }
            _ => lang.text("shell_readout_unknown").into_owned(),
        };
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
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.dns.data.as_ref() else {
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

/// The readback servers of one family (primary or fallback)
/// joined into the canonical editor string its draft seeds from.
fn servers_text(data: &DnsPageSnapshot, fallback: bool) -> String {
    join_server_list(
        &data
            .servers
            .iter()
            .filter(|server| server.is_fallback == fallback)
            .map(|server| server.address.clone())
            .collect::<Vec<_>>(),
    )
}

/// The typed patch that applies one server-list draft (primary
/// or fallback): the shared parser splits it into normalised
/// entries, and only that family's field rides along.
fn list_patch_intent(draft: &str, fallback: bool) -> CommandIntent {
    let entries = parse_server_list(draft);
    let patch = if fallback {
        DnsSettingsPatch {
            fallback: Some(entries),
            ..DnsSettingsPatch::default()
        }
    } else {
        DnsSettingsPatch {
            nameserver: Some(entries),
            ..DnsSettingsPatch::default()
        }
    };
    CommandIntent::ApplyDnsSettings { patch }
}

/// One server-list editor row (primary or fallback): the draft
/// input plus the apply button dispatching that family's patch.
fn server_list_editor(
    title_key: &'static str,
    draft: Signal<String>,
    fallback: bool,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(text(move || store::tr(title_key)).text_color(move || theme().muted_foreground))
        .child(
            input()
                .value(move || draft.get())
                .on_change(move |text: &str| draft.set(text.to_owned()))
                .px_3()
                .py_2(),
        )
        .child(
            button()
                .on_press(move || dispatch_intent(list_patch_intent(&draft.get(), fallback)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr("dns_apply_form_action"))
                        .text_color(move || theme().foreground),
                ),
        )
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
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
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(text(label).text_color(move || theme().foreground))
        .child(
            button()
                .on_press(move || {
                    let Some(snapshot) = store::snapshot() else {
                        return;
                    };
                    let Some(data) = snapshot.pages.dns.data.as_ref() else {
                        return;
                    };
                    dispatch_intent(switch_patch_intent(data.switches, field));
                })
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(move || store::tr(word)).text_color(move || theme().foreground)),
        )
}

/// The mapping-mode and filter-mode pill rows. Selected state is
/// the snapshot readback; a press patches only that one field.
fn dns_controls() -> impl IntoElement {
    let Some(snapshot) = store::snapshot() else {
        return view();
    };
    let Some(data) = snapshot.pages.dns.data.as_ref() else {
        return view();
    };
    let current_mode = data.enhanced_mode;
    let current_filter = data.filter_mode;
    let controls = view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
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
                )),
        )
        .child(
            view()
                .flex_row()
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
        );
    controls.child(probe_section(data))
}

/// One selectable pill: selected exactly when the readback already
/// names it; the press itself is a no-op for the owner then.
fn pill(label_key: &'static str, selected: bool, intent: CommandIntent) -> impl IntoElement {
    button()
        .selected(selected)
        .on_press(move || dispatch_intent(intent.clone()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(move || store::tr(label_key)).text_color(move || theme().foreground))
}

/// The typed intent that probes every configured nameserver's
/// latency now; the per-server results land in the snapshot's
/// latency report.
fn latency_test_intent() -> CommandIntent {
    CommandIntent::TestDnsLatency
}

/// The typed intent that runs the STUN egress probe now; the
/// observation and its egress comparison land in the snapshot's
/// STUN report.
fn stun_probe_intent() -> CommandIntent {
    CommandIntent::RunStunProbe
}

/// The latency report as display lines: the shared summary first,
/// then one line per probed server, or the shared empty line when
/// nothing was probed yet.
fn latency_display_lines(locale: &str, report: &DnsLatencyReport) -> Vec<String> {
    let display = project_dns_latency(report, &Lang(locale));
    let mut lines = vec![display.summary];
    if display.rows.is_empty() {
        lines.push(display.empty);
    } else {
        lines.extend(
            display
                .rows
                .iter()
                .map(|row| format!("{} [{}] {}", row.address, row.tier, row.outcome)),
        );
    }
    lines
}

/// The STUN report as display lines: the shared status first,
/// then each non-empty fact line (server, egress comparison,
/// boundary note) the projection published.
fn stun_display_lines(locale: &str, report: &StunProbeReport) -> Vec<String> {
    let display = project_stun(report, &Lang(locale));
    let mut lines = vec![display.status];
    for part in [display.server, display.comparison, display.boundary] {
        if !part.is_empty() {
            lines.push(part);
        }
    }
    lines
}

/// The probe row and the latest probe readback lines: latency
/// test and STUN egress buttons over their shared projections.
fn probe_section(data: &DnsPageSnapshot) -> impl IntoElement {
    let mut section = view().flex_col().gap_2().child(
        view()
            .flex_row()
            .gap_2()
            .child(
                button()
                    .on_press(move || dispatch_intent(latency_test_intent()))
                    .px_3()
                    .py_1()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(
                        text(move || store::tr("runtime_delay_test_one"))
                            .text_color(move || theme().foreground),
                    ),
            )
            .child(
                button()
                    .on_press(move || dispatch_intent(stun_probe_intent()))
                    .px_3()
                    .py_1()
                    .rounded(move || theme().radius)
                    .child(
                        text(move || store::tr("dns_stun_egress_action"))
                            .text_color(move || theme().foreground),
                    ),
            ),
    );
    for line in latency_display_lines(&store::locale(), &data.latency) {
        section = section.child(text(line).text_color(move || theme().muted_foreground));
    }
    for line in stun_display_lines(&store::locale(), &data.stun) {
        section = section.child(text(line).text_color(move || theme().muted_foreground));
    }
    section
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
    use super::*;
    use infiltrator_contract::dns::{DnsCoreSwitches, DnsFakeIpFilterMode};
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::DnsPageSnapshot;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    fn fixture_snapshot() -> SurfaceSnapshot {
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
        assert_eq!(
            servers_text(data, false),
            "https://dns.example/dns-query",
            "fallback servers stay out of the primary draft"
        );
        let mut with_fallback = data.clone();
        with_fallback.servers.push(DnsServerSnapshot {
            address: "9.9.9.9".to_owned(),
            protocol: "udp".to_owned(),
            latency_ms: None,
            is_fallback: true,
            tags: Vec::new(),
        });
        assert_eq!(
            servers_text(&with_fallback, false),
            "https://dns.example/dns-query",
            "a fallback readback never enters the primary draft"
        );
        assert_eq!(
            servers_text(&with_fallback, true),
            "9.9.9.9",
            "the fallback draft seeds from fallback readbacks only"
        );
        match list_patch_intent(" 1.1.1.1, https://dns.example/dns-query\n8.8.8.8,, ", false) {
            CommandIntent::ApplyDnsSettings { patch } => {
                assert_eq!(
                    patch.nameserver,
                    Some(vec![
                        "1.1.1.1".to_owned(),
                        "https://dns.example/dns-query".to_owned(),
                        "8.8.8.8".to_owned(),
                    ]),
                    "the shared parser drops whitespace and empty tokens"
                );
                assert!(patch.switches.is_none() && patch.enhanced_mode.is_none());
            }
            other => panic!("expected a dns settings patch: {other:?}"),
        }
        match list_patch_intent("9.9.9.9, 8.8.4.4", true) {
            CommandIntent::ApplyDnsSettings { patch } => {
                assert_eq!(
                    patch.fallback,
                    Some(vec!["9.9.9.9".to_owned(), "8.8.4.4".to_owned()]),
                    "the fallback patch carries only the fallback field"
                );
                assert!(patch.nameserver.is_none() && patch.switches.is_none());
            }
            other => panic!("expected a dns settings patch: {other:?}"),
        }
    }
}
