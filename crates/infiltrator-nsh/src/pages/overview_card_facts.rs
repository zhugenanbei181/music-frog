//! The Overview card facts: the owner-published active exit, public-IP
//! probe and quota fields rendered as separate chips, badges and rows.
//! `SurfaceSnapshot` is the single owner of every fact here; the card
//! never derives a second business truth or glues two facts into one line.

use infiltrator_contract::active_exit::ActiveExitStatus;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::public_ip::PublicIpProbeStatus;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::subscription_quota_projection::{QuotaPresentation, project_quota};
use infiltrator_shared::country_flags::{node_flag_code, node_plate_label};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::theme;
use nsh_core::prelude::*;

use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;

/// One card fact as an icon chip: the typed glyph names the field and the
/// text keeps its value, so no two facts share a node.
fn icon_fact(icon: IconSemantic, value: String) -> impl IntoElement {
    ui_widgets::action_label(
        icon,
        TextRole::Micro,
        || theme().muted_foreground,
        move || value.clone(),
    )
}

fn fact_row() -> View {
    view().flex_row().flex_wrap().items_center().gap_2()
}

/// One honest state word when a card has no observed facts to lay out.
fn state_text(copy: String) -> AnyElement {
    text(copy)
        .text_size(ui::role_size(TextRole::Caption))
        .text_color(|| theme().muted_foreground)
        .into_element()
}

/// A labelled failure: the state badge and the redacted reason are two
/// fields, never one sentence.
fn failure_facts(label: String, reason: String) -> AnyElement {
    view()
        .flex_col()
        .gap_1()
        .child(ui::badge(label, Tone::Danger))
        .child(
            text(reason)
                .text_size(ui::role_size(TextRole::Micro))
                .text_color(|| theme().destructive),
        )
        .into_element()
}

pub(super) fn active_exit_body() -> impl IntoElement {
    let flag = computed(|| store::read(|s| s.and_then(|s| s.active_exit.name.clone())));
    let readout = computed(|| store::read(active_exit_readout));
    view()
        .flex_row()
        .items_start()
        .gap_2()
        .child(dynamic(move || {
            let name = flag.get().unwrap_or_default();
            ui_widgets::flag_plate(node_flag_code(&name), node_plate_label(&name), 22.0)
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .test_id("overview-active-exit")
                .child(dynamic(move || active_exit_view(readout.get()))),
        )
}

pub(super) fn public_ip_body() -> impl IntoElement {
    let code = computed(|| {
        store::read(|s| {
            s.and_then(|s| s.public_ip.country_code.clone())
                .filter(|c| !c.trim().is_empty())
        })
    });
    let readout = computed(|| store::read(public_ip_readout));
    view()
        .flex_row()
        .items_start()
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
                .test_id("overview-public-ip")
                .child(dynamic(move || public_ip_view(readout.get()))),
        )
}

pub(super) fn quota_body() -> impl IntoElement {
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
        .child(
            view()
                .test_id("overview-quota")
                .flex_col()
                .gap_1()
                .child(dynamic(move || {
                    let locale = store::locale();
                    quota_view(store::read(|s| quota_readout(&locale, s)))
                })),
        )
}

/// The active exit's published facts, each in its own field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ActiveExitFacts {
    name: Option<String>,
    group: Option<String>,
    protocol: Option<String>,
    delay: Option<String>,
}

/// What the active-exit card has to say: one honest state or the owner's
/// observed facts.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ActiveExitReadout {
    Missing,
    Unknown,
    Empty,
    Unavailable,
    Failed(String),
    Ready(ActiveExitFacts),
}

fn active_exit_readout(snapshot: Option<&SurfaceSnapshot>) -> ActiveExitReadout {
    let Some(snapshot) = snapshot else {
        return ActiveExitReadout::Missing;
    };
    let exit = &snapshot.active_exit;
    match &exit.status {
        ActiveExitStatus::Ready { .. } if exit.is_drawable() => {
            ActiveExitReadout::Ready(ActiveExitFacts {
                name: exit.name.clone().filter(|name| !name.is_empty()),
                group: exit.group.clone().filter(|group| !group.is_empty()),
                protocol: exit
                    .protocol
                    .clone()
                    .filter(|protocol| !protocol.is_empty()),
                delay: exit.delay_ms.map(|delay| format!("{delay} ms")),
            })
        }
        ActiveExitStatus::Ready { .. } | ActiveExitStatus::Unknown => ActiveExitReadout::Unknown,
        ActiveExitStatus::Empty => ActiveExitReadout::Empty,
        ActiveExitStatus::Unsupported => ActiveExitReadout::Unavailable,
        ActiveExitStatus::Failed => ActiveExitReadout::Failed(
            exit.failure
                .as_deref()
                .filter(|failure| !failure.is_empty())
                .map(|failure| redact_line(failure, &[]))
                .unwrap_or_default(),
        ),
    }
}

fn active_exit_view(readout: ActiveExitReadout) -> AnyElement {
    let lang = Lang(&store::locale());
    match readout {
        ActiveExitReadout::Missing => state_text(lang.text("shell_readout_unknown").into_owned()),
        ActiveExitReadout::Unknown => {
            state_text(lang.text("overview_active_exit_unknown").into_owned())
        }
        ActiveExitReadout::Empty => {
            state_text(lang.text("overview_active_exit_empty").into_owned())
        }
        ActiveExitReadout::Unavailable => {
            state_text(lang.text("overview_active_exit_unavailable").into_owned())
        }
        ActiveExitReadout::Failed(reason) => {
            let label = lang.text("overview_active_exit_unavailable").into_owned();
            if reason.is_empty() {
                state_text(label)
            } else {
                failure_facts(label, reason)
            }
        }
        ActiveExitReadout::Ready(facts) => {
            let mut row = fact_row();
            if let Some(name) = facts.name {
                row = row.child(
                    text(name)
                        .text_size(ui::role_size(TextRole::Body))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(|| theme().foreground),
                );
            }
            if let Some(group) = facts.group {
                row = row.child(icon_fact(
                    IconSemantic::LayoutGrid,
                    format!("{} {group}", lang.text("overview_active_exit_group")),
                ));
            }
            if let Some(protocol) = facts.protocol {
                row = row.child(icon_fact(IconSemantic::Plug, protocol));
            }
            if let Some(delay) = facts.delay {
                row = row.child(icon_fact(IconSemantic::Zap, delay));
            }
            row.into_element()
        }
    }
}

/// The public-IP probe's published facts, each in its own field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PublicIpFacts {
    ip: Option<String>,
    country: Option<String>,
    city: Option<String>,
    isp: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PublicIpReadout {
    Missing,
    Unobserved,
    Empty,
    Probing,
    Unsupported,
    Failed(String),
    Ready(PublicIpFacts),
}

fn public_ip_readout(snapshot: Option<&SurfaceSnapshot>) -> PublicIpReadout {
    let Some(snapshot) = snapshot else {
        return PublicIpReadout::Missing;
    };
    let probe = &snapshot.public_ip;
    match probe.status {
        PublicIpProbeStatus::Unknown => PublicIpReadout::Unobserved,
        PublicIpProbeStatus::Ready if probe.is_drawable() => {
            PublicIpReadout::Ready(PublicIpFacts {
                ip: probe.ip.clone().filter(|ip| !ip.is_empty()),
                country: probe.country_code.clone().filter(|code| !code.is_empty()),
                city: probe.city.clone().filter(|city| !city.is_empty()),
                isp: probe.isp.clone().filter(|isp| !isp.is_empty()),
            })
        }
        PublicIpProbeStatus::Ready | PublicIpProbeStatus::Empty => PublicIpReadout::Empty,
        PublicIpProbeStatus::Probing => PublicIpReadout::Probing,
        PublicIpProbeStatus::Unsupported => PublicIpReadout::Unsupported,
        PublicIpProbeStatus::Failed => PublicIpReadout::Failed(
            probe
                .failure
                .as_deref()
                .filter(|failure| !failure.is_empty())
                .map(|failure| redact_line(failure, &[]))
                .unwrap_or_default(),
        ),
    }
}

fn public_ip_view(readout: PublicIpReadout) -> AnyElement {
    let lang = Lang(&store::locale());
    match readout {
        PublicIpReadout::Missing => state_text(lang.text("shell_readout_unknown").into_owned()),
        PublicIpReadout::Unobserved => state_text(lang.text("public_ip_unobserved").into_owned()),
        PublicIpReadout::Empty => state_text(lang.text("public_ip_empty").into_owned()),
        PublicIpReadout::Probing => state_text(lang.text("public_ip_probing").into_owned()),
        PublicIpReadout::Unsupported => state_text(lang.text("public_ip_unsupported").into_owned()),
        PublicIpReadout::Failed(reason) => {
            let label = lang.text("public_ip_failed").into_owned();
            if reason.is_empty() {
                state_text(label)
            } else {
                failure_facts(label, reason)
            }
        }
        PublicIpReadout::Ready(facts) => {
            let mut row = fact_row().child(ui::badge(
                lang.text("public_ip_ready").into_owned(),
                Tone::Success,
            ));
            if let Some(ip) = facts.ip {
                row = row.child(icon_fact(IconSemantic::Globe, ip));
            }
            if let Some(country) = facts.country {
                row = row.child(ui::badge(country, Tone::Neutral));
            }
            if let Some(city) = facts.city {
                row = row.child(icon_fact(IconSemantic::Pin, city));
            }
            if let Some(isp) = facts.isp {
                row = row.child(icon_fact(IconSemantic::Server, isp));
            }
            row.into_element()
        }
    }
}

fn quota_readout(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Option<QuotaPresentation> {
    let snapshot = snapshot?;
    Some(project_quota(&snapshot.subscription_quota, &Lang(locale)))
}

fn quota_view(quota: Option<QuotaPresentation>) -> AnyElement {
    let Some(quota) = quota else {
        return state_text(store::tr("shell_readout_unknown"));
    };
    view()
        .flex_col()
        .gap_1()
        .child(icon_fact(IconSemantic::FileText, quota.profile))
        .child(ui::badge(quota.status, Tone::Neutral))
        .child(icon_fact(IconSemantic::Activity, quota.metrics))
        .into_element()
}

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
            active_exit_readout(Some(&snapshot)),
            ActiveExitReadout::Unknown
        );
        assert_eq!(
            public_ip_readout(Some(&snapshot)),
            PublicIpReadout::Unobserved
        );
        assert_eq!(
            quota_readout("zh-CN", Some(&snapshot)).map(|quota| quota.status),
            Some(lang.text("quota_status_unobserved").into_owned())
        );
        assert_eq!(active_exit_readout(None), ActiveExitReadout::Missing);
        assert_eq!(public_ip_readout(None), PublicIpReadout::Missing);
        assert!(quota_readout("zh-CN", None).is_none());
    }
}
