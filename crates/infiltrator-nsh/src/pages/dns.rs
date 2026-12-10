//! The Dns page: the active profile's DNS facts from the host's DNS
//! snapshot — mapping mode, the six core switches, cache size, fake-IP
//! range and the resolver list. Read-only in this slice: editing,
//! latency probing and self-heal actions are not wired yet and are
//! deliberately absent.

use infiltrator_contract::dns::{DnsEnhancedMode, DnsSwitchField};
use infiltrator_contract::surface_snapshot::{DnsServerSnapshot, SurfaceSnapshot};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn dns() -> NavPage {
    let heading = store::tr("nav_dns");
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

/// One rendered line: a section header or one observed DNS fact.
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
        let word = if data.switches.value(field) {
            lang.text("enabled")
        } else {
            lang.text("disabled")
        };
        rows.push(Row::Entry {
            label: lang.text(switch_label_key(field)).into_owned(),
            detail: word.into_owned(),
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
    rows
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
        assert_eq!(rows.len(), 10);
        match &rows[0] {
            Row::Entry { label, detail } => {
                assert!(label.contains("enable"), "{label}");
                assert_eq!(detail, "已开启");
            }
            other => panic!("first row must be the enable switch: {other:?}"),
        }
        match &rows[1] {
            Row::Entry { detail, .. } => assert_eq!(detail, "已关闭"),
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
            other => panic!("last row must be the server: {other:?}"),
        }
        assert!(summary_line("zh-CN", Some(&snapshot)).contains("fake-ip"));
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
