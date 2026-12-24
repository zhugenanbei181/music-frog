//! The DNS page's own unit tests, moved out of `dns.rs` so the page
//! module stays inside the repository's line budget.

use super::panels::{
    cache_result, latency_display_lines, latency_test_intent, stun_display_lines, stun_probe_intent,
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
        Row::Server {
            address,
            protocol,
            latency,
            fallback,
        } => {
            assert!(address.contains("dns.example"), "{address}");
            assert_eq!(protocol, "doh");
            assert_eq!(latency.as_deref(), Some("42 ms"));
            assert!(!fallback);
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
        Row::Health {
            kind,
            state,
            detail,
            fix,
        } => {
            assert!(!kind.is_empty(), "{kind}");
            assert!(!state.is_empty(), "{state}");
            assert!(detail.contains("listen port free"), "{detail}");
            assert_eq!(fix.as_deref(), None);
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
