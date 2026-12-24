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
                                        .test_id("dns-fake-ip-flush-open")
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
                        Row::Server {
                            address,
                            protocol,
                            latency,
                            fallback,
                        } => {
                            let mut facts =
                                view().flex_row().flex_wrap().items_center().gap_2().child(
                                    text(protocol)
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .text_color(move || theme().muted_foreground),
                                );
                            if let Some(latency) = latency {
                                // A latency is a figure: it asks for a
                                // numeric role so its digits keep one width
                                // and its baseline matches every other
                                // numeric readout, never a hand-picked size.
                                facts = facts.child(ui_widgets::numeric_action_label(
                                    IconSemantic::Activity,
                                    TextRole::NumericSmall,
                                    || theme().muted_foreground,
                                    move || latency.clone(),
                                ));
                            }
                            if fallback {
                                facts = facts.child(ui::badge(
                                    store::tr("dns_field_fallback"),
                                    ui::Tone::Warning,
                                ));
                            }
                            view()
                                .flex_col()
                                .gap_1()
                                .px_3()
                                .py_1()
                                .child(text(address).text_color(move || theme().foreground))
                                .child(facts)
                        }
                        Row::Health {
                            kind,
                            state,
                            detail,
                            fix,
                        } => {
                            let mut facts = view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(ui::badge(state.clone(), ui::Tone::Neutral));
                            if !detail.is_empty() {
                                facts = facts.child(
                                    text(detail.clone())
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .text_color(move || theme().muted_foreground),
                                );
                            }
                            if let Some(fix) = fix {
                                facts = facts.child(
                                    text(fix.clone())
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .text_color(move || theme().muted_foreground),
                                );
                            }
                            view()
                                .flex_col()
                                .gap_1()
                                .px_3()
                                .py_1()
                                .child(text(kind).text_color(move || theme().foreground))
                                .child(facts)
                        }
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
    /// One nameserver row: its address, then the protocol, latency and
    /// fallback role as separate facts (no joined meta string).
    Server {
        address: String,
        protocol: String,
        latency: Option<String>,
        fallback: bool,
    },
    /// One self-heal observation: its kind, state word, detail and the
    /// suggested fix as separate facts.
    Health {
        kind: String,
        state: String,
        detail: String,
        fix: Option<String>,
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
            Self::Server {
                address,
                protocol,
                latency,
                fallback,
            } => format!("server:{address}:{protocol}:{latency:?}:{fallback}"),
            Self::Health {
                kind,
                state,
                detail,
                fix,
            } => format!("health:{kind}:{state}:{detail}:{fix:?}"),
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
        rows.push(Row::Health {
            kind: row.kind.clone(),
            state: row.state.clone(),
            detail: row.detail.clone(),
            fix: row.fix.clone(),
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
    Row::Server {
        address: server.address.clone(),
        protocol: server.protocol.clone(),
        latency: server.latency_ms.map(|ms| format!("{ms} ms")),
        fallback: server.is_fallback,
    }
}

#[cfg(test)]
#[path = "dns_tests.rs"]
mod tests;
