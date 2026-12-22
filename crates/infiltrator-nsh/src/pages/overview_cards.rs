//! The Overview card band: the owner's card order, the move affordances
//! and the shared-card facts. The surface never derives the next order:
//! every press submits a typed intent and renders the owner's readback.

use infiltrator_contract::active_exit::ActiveExitStatus;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::overview_layout::{
    OverviewCardKind, OverviewCardMoveDirection, OverviewLayoutSnapshot,
};
use infiltrator_contract::public_ip::PublicIpProbeStatus;
use infiltrator_contract::resources::{CoreGcStatus, CoreResourceSnapshot, ResourceAvailability};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::settings_status_projection::format_core_gc_status;
use infiltrator_presentation::subscription_quota_projection::project_quota;
use infiltrator_presentation::traffic_topology_projection::status_label;
use infiltrator_shared::country_flags::{node_flag_code, node_plate_label};
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::dashboard::traffic_cards;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::design_resources::IconSemantic;

#[derive(Clone, Debug, PartialEq, Eq)]
struct CardSlot {
    kind: OverviewCardKind,
    can_move_up: bool,
    can_move_down: bool,
}

pub(super) fn band() -> impl IntoElement {
    let slots = computed(|| store::read(card_slots));
    let locked = computed(|| store::read(|s| s.is_none_or(|s| s.overview_layout.locked)));
    let customized =
        computed(|| store::read(|s| s.is_some_and(|s| s.overview_layout.is_customized)));
    let has_owner = computed(|| store::read(|s| s.is_some()));
    view()
        .flex_col()
        .gap_3()
        .child(toolbar(locked, customized, has_owner))
        .child(
            view()
                .test_id("overview-cards-band")
                .flex_row()
                .flex_wrap()
                .gap(ui::card_spacing)
                .child(each(
                    move || slots.get(),
                    |slot: &CardSlot| slot.kind.as_str(),
                    |slot, _| card_slot(slot),
                )),
        )
}

fn toolbar(locked: Memo<bool>, customized: Memo<bool>, has_owner: Memo<bool>) -> impl IntoElement {
    let lock_label = move || {
        if locked.get() {
            store::tr("overview_unlock_card_layout")
        } else {
            store::tr("overview_lock_card_layout")
        }
    };
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            text(|| store::tr("overview_cards_section_title"))
                .text_size(ui::role_size(TextRole::Caption))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    button()
                        .test_id("overview-layout-reset")
                        .disabled(move || !has_owner.get() || locked.get() || !customized.get())
                        .on_press(|| {
                            if store::read(|s| {
                                s.is_some_and(|s| {
                                    !s.overview_layout.locked && s.overview_layout.is_customized
                                })
                            }) {
                                dispatch_intent(CommandIntent::ResetOverviewCardOrder);
                            }
                        })
                        .px_2()
                        .py(px(4.0))
                        .rounded(|| theme().radius)
                        .bg(|| theme().card)
                        .border_1()
                        .border_color(|| theme().border)
                        .child(
                            text(|| store::tr("overview_reset_card_order"))
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(|| theme().foreground),
                        ),
                )
                .child(
                    button()
                        .test_id("overview-layout-lock")
                        .disabled(move || !has_owner.get())
                        .on_press(move || {
                            let Some(locked_now) =
                                store::read(|s| s.map(|s| s.overview_layout.locked))
                            else {
                                return;
                            };
                            dispatch_intent(CommandIntent::SetOverviewLayoutLock {
                                locked: !locked_now,
                            });
                        })
                        .px_2()
                        .py(px(4.0))
                        .rounded(|| theme().radius)
                        .bg(|| theme().card)
                        .border_1()
                        .border_color(|| theme().border)
                        .child(
                            text(lock_label)
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(|| theme().foreground),
                        ),
                ),
        )
}

fn card_slot(slot: ReadSignal<CardSlot>) -> impl IntoElement {
    let kind = slot.get_untracked().kind;
    let can_up = move || slot.get().can_move_up;
    let can_down = move || slot.get().can_move_down;
    let preferred_min_w = if kind == OverviewCardKind::Traffic {
        540.0
    } else {
        280.0
    };
    let card_icon = match kind {
        OverviewCardKind::Traffic => IconSemantic::Activity,
        OverviewCardKind::Metrics => IconSemantic::Server,
        OverviewCardKind::ActiveExit => IconSemantic::Zap,
        OverviewCardKind::PublicIp => IconSemantic::Globe,
        OverviewCardKind::Topology => IconSemantic::Network,
        OverviewCardKind::Quota => IconSemantic::FileText,
        OverviewCardKind::RoutingIntentSegment => IconSemantic::Target,
        OverviewCardKind::MasterSwitches => IconSemantic::Shield,
    };
    ui::surface_card()
        .test_id(&format!("overview-card-{}", kind.as_str()))
        .flex_1()
        .min_w(move || ui::clamped_min_w(preferred_min_w))
        .p_3()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(ui_widgets::icon_svg(card_icon, 15.0, || {
                            ui::tone_ink(Tone::Accent)
                        }))
                        .child(
                            text(move || card_title(kind))
                                .text_size(ui::role_size(TextRole::BodyStrong))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(|| theme().muted_foreground),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(move_button(kind, true, can_up))
                        .child(move_button(kind, false, can_down)),
                ),
        )
        .child(body(kind))
}

fn move_button(
    kind: OverviewCardKind,
    up: bool,
    enabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let direction = if up { "up" } else { "down" };
    let icon = if up {
        IconSemantic::ArrowUp
    } else {
        IconSemantic::ArrowDown
    };
    button()
        .test_id(&format!("overview-card-{direction}-{}", kind.as_str()))
        .disabled(move || !enabled())
        .on_press(move || {
            let direction = if up {
                OverviewCardMoveDirection::Up
            } else {
                OverviewCardMoveDirection::Down
            };
            dispatch_intent(CommandIntent::MoveOverviewCard { kind, direction });
        })
        .px_2()
        .py_1()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(ui_widgets::icon_svg(icon, 13.0, || theme().foreground))
}

fn dispatch_intent(intent: CommandIntent) {
    // Store captures host and scope synchronously, before the task can yield.
    let command = store::dispatch(intent);
    spawn(async move {
        if let Err(error) = command.await {
            log::warn!("nsh overview: dispatch failed: {error}");
        }
    });
}

fn body(kind: OverviewCardKind) -> impl IntoElement {
    match kind {
        OverviewCardKind::Traffic => traffic_cards().into_element(),
        OverviewCardKind::Metrics => metrics_body().into_element(),
        OverviewCardKind::ActiveExit => active_exit_body().into_element(),
        OverviewCardKind::PublicIp => public_ip_body().into_element(),
        OverviewCardKind::Topology => topology::body().into_element(),
        OverviewCardKind::Quota => quota_body().into_element(),
        OverviewCardKind::RoutingIntentSegment | OverviewCardKind::MasterSwitches => {
            view().into_element()
        }
    }
}

fn active_exit_body() -> impl IntoElement {
    let flag = computed(|| store::read(|s| s.and_then(|s| s.active_exit.name.clone())));
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(dynamic(move || {
            let name = flag.get().unwrap_or_default();
            ui_widgets::flag_plate(node_flag_code(&name), node_plate_label(&name), 22.0)
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(line_body("overview-active-exit", active_exit_line)),
        )
}

fn public_ip_body() -> impl IntoElement {
    let code = computed(|| {
        store::read(|s| {
            s.and_then(|s| s.public_ip.country_code.clone())
                .filter(|c| !c.trim().is_empty())
        })
    });
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(dynamic(move || {
            let code = code.get();
            let plate = code.as_deref().unwrap_or("—");
            ui_widgets::flag_plate(code.as_deref(), plate, 22.0)
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(line_body("overview-public-ip", public_ip_line)),
        )
}

fn quota_body() -> impl IntoElement {
    let frac = computed(|| {
        store::read(|s| {
            let q = &s?.subscription_quota;
            let used = q.used_bytes? as f32;
            let total = q.total_bytes.filter(|t| *t > 0)? as f32;
            Some((used / total).clamp(0.0, 1.0))
        })
    });
    view()
        .flex_col()
        .gap_2()
        .child(ui_widgets::progress_bar(
            move || frac.get().unwrap_or(0.0),
            Tone::Success,
            6.0,
        ))
        .child(line_body("overview-quota", quota_line))
}

fn line_body(
    id: &'static str,
    line: fn(&str, Option<&SurfaceSnapshot>) -> String,
) -> impl IntoElement {
    text(move || {
        let locale = store::locale();
        store::read(|s| line(&locale, s))
    })
    .test_id(id)
    .text_color(|| theme().muted_foreground)
}

fn metrics_body() -> impl IntoElement {
    let stats = computed(|| {
        store::read(|s| match s.map(|s| &s.resources) {
            Some(CoreResourceSnapshot::Observed {
                memory,
                cpu_percent,
                memory_soft_limit_bytes,
                gc,
                ..
            }) => {
                let (ram_frac, ram_label) = match memory {
                    ResourceAvailability::Available(bytes) if *memory_soft_limit_bytes > 0 => {
                        let used = *bytes as f32 / (1024.0 * 1024.0);
                        let limit = *memory_soft_limit_bytes as f32 / (1024.0 * 1024.0);
                        (
                            (*bytes as f32 / *memory_soft_limit_bytes as f32).clamp(0.0, 1.0),
                            format!("{used:.1} / {limit:.0} MiB"),
                        )
                    }
                    _ => (0.0, "—".to_owned()),
                };
                let (cpu_frac, cpu_label) = match cpu_percent {
                    ResourceAvailability::Available(pct) if pct.is_finite() => {
                        ((*pct / 100.0).clamp(0.0, 1.0), format!("{pct:.1}%"))
                    }
                    _ => (0.0, "—".to_owned()),
                };
                let lang = Lang(&store::locale());
                let gc_label = format_core_gc_status(gc, &lang);
                (
                    ram_frac,
                    ram_label,
                    cpu_frac,
                    cpu_label,
                    gc_label,
                    gc_tone(gc),
                )
            }
            Some(CoreResourceSnapshot::NotObserved) | None => (
                0.0,
                "—".to_owned(),
                0.0,
                "—".to_owned(),
                Lang(&store::locale())
                    .text("shell_readout_unknown")
                    .into_owned(),
                Tone::Neutral,
            ),
        })
    });
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .grid()
                .grid_cols(2u16)
                .gap_2()
                .child(
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .px_3()
                        .py_2()
                        .rounded(px(11.0))
                        .bg(|| theme().card)
                        .border_1()
                        .border_color(|| theme().border)
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text(|| store::tr("overview_memory"))
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .text_color(|| theme().muted_foreground),
                                )
                                .child(
                                    text(move || stats.with(|s| s.1.clone()))
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .font_weight(FontWeight::MEDIUM)
                                        .tabular_nums()
                                        .text_color(|| theme().foreground),
                                ),
                        )
                        .child(ui_widgets::progress_bar(
                            move || stats.with(|s| s.0),
                            Tone::Accent,
                            6.0,
                        )),
                )
                .child(
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .px_3()
                        .py_2()
                        .rounded(px(11.0))
                        .bg(|| theme().card)
                        .border_1()
                        .border_color(|| theme().border)
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text(|| store::tr("overview_cpu"))
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .text_color(|| theme().muted_foreground),
                                )
                                .child(
                                    text(move || stats.with(|s| s.3.clone()))
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .font_weight(FontWeight::MEDIUM)
                                        .tabular_nums()
                                        .text_color(|| theme().foreground),
                                ),
                        )
                        .child(ui_widgets::progress_bar(
                            move || stats.with(|s| s.2),
                            Tone::Success,
                            4.0,
                        )),
                ),
        )
        .child(
            view()
                .test_id("overview-metrics-resources")
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(ui::status_dot(move || stats.with(|s| s.5)))
                        .child(
                            text(|| store::tr("overview_gc"))
                                .text_size(ui::role_size(TextRole::Micro))
                                .text_color(|| theme().muted_foreground),
                        ),
                )
                .child(
                    text(move || stats.with(|s| s.4.clone()))
                        .text_size(ui::role_size(TextRole::Micro))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || ui::tone_ink(stats.with(|s| s.5))),
                ),
        )
}

fn gc_tone(status: &CoreGcStatus) -> Tone {
    match status {
        CoreGcStatus::NotAttempted | CoreGcStatus::NotNeeded => Tone::Neutral,
        CoreGcStatus::Collecting => Tone::Accent,
        CoreGcStatus::Collected { .. } => Tone::Success,
        CoreGcStatus::Failed { .. } => Tone::Danger,
        CoreGcStatus::Unsupported => Tone::Warning,
    }
}

/// The shared card title of one Overview card, as the product catalog names it.
fn card_title(kind: OverviewCardKind) -> String {
    let locale = store::locale();
    let lang = Lang(&locale);
    match kind {
        OverviewCardKind::Traffic => lang.tr("实时流量").into_owned(),
        OverviewCardKind::Metrics => lang.tr("运行概况").into_owned(),
        OverviewCardKind::ActiveExit => lang.tr("当前节点").into_owned(),
        OverviewCardKind::PublicIp => lang.tr("出口 IP").into_owned(),
        OverviewCardKind::Topology => lang.tr("代理链路").into_owned(),
        OverviewCardKind::Quota => lang.tr("订阅信息").into_owned(),
        OverviewCardKind::RoutingIntentSegment => lang.tr("代理模式").into_owned(),
        OverviewCardKind::MasterSwitches => lang.tr("网络接管").into_owned(),
    }
}

/// The order the owner published, with any card the owner did not list
/// appended in the contract's default order so no card disappears.
fn published_order(layout: &OverviewLayoutSnapshot) -> Vec<OverviewCardKind> {
    let mut order = Vec::with_capacity(OverviewCardKind::DEFAULT_ORDER.len());
    for kind in &layout.order {
        if kind.is_overview_card() && !order.contains(kind) {
            order.push(*kind);
        }
    }
    for kind in OverviewCardKind::DEFAULT_ORDER {
        if !order.contains(&kind) {
            order.push(kind);
        }
    }
    order
}

fn card_slots(snapshot: Option<&SurfaceSnapshot>) -> Vec<CardSlot> {
    let (order, locked, has_owner) = match snapshot {
        Some(s) => (
            published_order(&s.overview_layout),
            s.overview_layout.locked,
            true,
        ),
        None => (OverviewCardKind::DEFAULT_ORDER.to_vec(), true, false),
    };
    let total = order.len();
    order
        .into_iter()
        .enumerate()
        .map(|(index, kind)| CardSlot {
            kind,
            can_move_up: has_owner && !locked && index > 0,
            can_move_down: has_owner && !locked && index + 1 < total,
        })
        .collect()
}

fn active_exit_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let exit = &snapshot.active_exit;
    match &exit.status {
        ActiveExitStatus::Ready { .. } if exit.is_drawable() => {
            let mut parts = Vec::new();
            if let Some(name) = exit.name.as_deref().filter(|name| !name.is_empty()) {
                parts.push(name.to_owned());
            }
            if let Some(group) = exit.group.as_deref().filter(|group| !group.is_empty()) {
                parts.push(format!("{} {group}", lang.tr("overview_active_exit_group")));
            }
            if let Some(protocol) = exit.protocol.as_deref().filter(|p| !p.is_empty()) {
                parts.push(protocol.to_owned());
            }
            if let Some(delay) = exit.delay_ms {
                parts.push(format!("{delay} ms"));
            }
            parts.join(" · ")
        }
        ActiveExitStatus::Ready { .. } | ActiveExitStatus::Unknown => {
            lang.text("overview_active_exit_unknown").into_owned()
        }
        ActiveExitStatus::Empty => lang.text("overview_active_exit_empty").into_owned(),
        ActiveExitStatus::Unsupported => lang.text("overview_active_exit_unavailable").into_owned(),
        ActiveExitStatus::Failed => match exit.failure.as_deref().filter(|f| !f.is_empty()) {
            Some(reason) => format!(
                "{}: {}",
                lang.text("overview_active_exit_unavailable"),
                redact_line(reason, &[])
            ),
            None => lang.text("overview_active_exit_unavailable").into_owned(),
        },
    }
}

fn public_ip_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let probe = &snapshot.public_ip;
    match probe.status {
        PublicIpProbeStatus::Unknown => lang.text("public_ip_unobserved").into_owned(),
        PublicIpProbeStatus::Ready if probe.is_drawable() => {
            let mut parts = Vec::new();
            if let Some(ip) = probe.ip.as_deref().filter(|ip| !ip.is_empty()) {
                parts.push(ip.to_owned());
            }
            if let Some(country) = probe.country_code.as_deref().filter(|c| !c.is_empty()) {
                parts.push(country.to_owned());
            }
            if let Some(city) = probe.city.as_deref().filter(|c| !c.is_empty()) {
                parts.push(city.to_owned());
            }
            if let Some(isp) = probe.isp.as_deref().filter(|i| !i.is_empty()) {
                parts.push(isp.to_owned());
            }
            format!("{}{}", lang.text("public_ip_ready"), {
                if parts.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", parts.join(" · "))
                }
            })
        }
        PublicIpProbeStatus::Ready | PublicIpProbeStatus::Empty => {
            lang.text("public_ip_empty").into_owned()
        }
        PublicIpProbeStatus::Probing => lang.text("public_ip_probing").into_owned(),
        PublicIpProbeStatus::Unsupported => lang.text("public_ip_unsupported").into_owned(),
        PublicIpProbeStatus::Failed => match probe.failure.as_deref().filter(|f| !f.is_empty()) {
            Some(reason) => format!(
                "{}: {}",
                lang.text("public_ip_failed"),
                redact_line(reason, &[])
            ),
            None => lang.text("public_ip_failed").into_owned(),
        },
    }
}

fn topology_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let topology = &snapshot.traffic_topology;
    let status = status_label(topology, &lang);
    let summary = lang.tr("overview_topology_summary_pattern");
    let summary = interpolate(
        &summary,
        &[
            ("nodes", &topology.nodes.len().to_string()),
            ("links", &topology.links.len().to_string()),
        ],
    );
    format!("{status} · {summary}")
}

fn quota_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let quota = project_quota(&snapshot.subscription_quota, &lang);
    format!("{} · {} · {}", quota.profile, quota.status, quota.metrics)
}

#[path = "overview_topology.rs"]
mod topology;
#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use lurker_core_contract::error::Failure;

    fn unavailable() -> SurfaceSnapshot {
        SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        )
    }

    #[test]
    fn unobserved_cards_read_as_unobserved_not_as_zero() {
        let lang = Lang("zh-CN");
        let snapshot = unavailable();
        assert_eq!(
            active_exit_line("zh-CN", Some(&snapshot)),
            lang.text("overview_active_exit_unknown")
        );
        assert_eq!(
            public_ip_line("zh-CN", Some(&snapshot)),
            lang.text("public_ip_unobserved")
        );
        assert!(
            topology_line("zh-CN", Some(&snapshot))
                .starts_with(&*lang.text("overview_topology_unknown"))
        );
        assert!(
            quota_line("zh-CN", Some(&snapshot)).contains(&*lang.text("quota_status_unobserved"))
        );
    }

    #[test]
    fn owner_order_keeps_missing_cards_in_default_order() {
        let mut layout =
            OverviewLayoutSnapshot::new(vec![OverviewCardKind::Quota, OverviewCardKind::Traffic]);
        layout.locked = false;
        let order = published_order(&layout);
        assert_eq!(order[0], OverviewCardKind::Quota);
        assert_eq!(order[1], OverviewCardKind::Traffic);
        assert_eq!(order.len(), 6);
        let slots = card_slots(Some(&{
            let mut s = unavailable();
            s.overview_layout = layout;
            s
        }));
        assert!(!slots[0].can_move_up);
        assert!(slots[0].can_move_down);
        assert!(!slots[5].can_move_down);
    }

    #[test]
    fn locked_layout_offers_no_move_and_no_host_offers_no_owner_action() {
        let mut locked = unavailable();
        locked.overview_layout.locked = true;
        assert!(
            card_slots(Some(&locked))
                .iter()
                .all(|slot| !slot.can_move_up && !slot.can_move_down)
        );
        assert!(
            card_slots(None)
                .iter()
                .all(|slot| !slot.can_move_up && !slot.can_move_down)
        );
    }
}
