//! Overview page in the Clash-Party design language: section header with
//! quick actions, a runtime status hero card, a four-tile stats grid with mono numerals,
//! real-time traffic chart, network topology flow diagram, current IP probe card,
//! and multi-target latency comparison bars.

use crate::state::AppState;
use crate::types::app::Route;
use crate::types::message::bus::Message;
use crate::view::active_exit::active_exit_card;
use crate::view::component_forms::{style_ghost, text_btn};
use crate::view::components::{icon_button, modern_scrollable, section_header};
use crate::view::overview_hero::{hero_card, overview_speedtest_button};
use crate::view::overview_ip::current_ip_card;
use crate::view::overview_latency::latency_card;
use crate::view::overview_master_switches::overview_master_switches;
use crate::view::overview_routing_intent_segment::overview_routing_intent_segment;
use crate::view::overview_stats::stats_grid;
use crate::view::overview_topology::topology_card;
use crate::view::overview_traffic::traffic_card;
use crate::view::subscription_quota::subscription_quota_card;
use crate::view::svg_icons::{Icon, icon_themed};
use crate::view::theme;
use crate::view::theme::tokens;
use crate::view_root::interaction_regions::InteractionRegion;
use iced::widget::{Space, column, container, row, text};
use iced::{Alignment, Border, Color, Element, Length, Theme, border};
use infiltrator_contract::overview_layout::OverviewCardKind;
use infiltrator_shared::locales::{Lang, Localizer};

pub fn view(state: &AppState) -> Element<'_, Message> {
    let lang = Lang(&state.shell.lang);
    let is_en = state.shell.lang.starts_with("en");

    let header = section_header(
        &lang.tr("nav_overview"),
        Some(
            row![
                overview_speedtest_button(state, &lang),
                Space::new().width(theme::SP_SM),
                icon_button(Icon::RefreshCw, 16.0, Message::RefreshRuntimeNow),
                Space::new().width(theme::SP_SM),
                icon_button(Icon::Settings, 16.0, Message::Navigate(Route::Settings)),
            ]
            .align_y(Alignment::Center)
            .into(),
        ),
    );

    let hero = hero_card(state, &lang);
    let routing_intent_segment = overview_routing_intent_segment(state, &lang);
    let stats = stats_grid(state, &lang);
    let masters = overview_master_switches(state, &lang);
    let traffic = traffic_card(state, &lang);
    let topology = topology_card(state, &lang, is_en);
    let quota = subscription_quota_card(state, &lang);

    // Graceful degradation mask shared with Bevy: while the core reloads or
    // the watchdog reconnects, the last valid frame stays visible and the
    // banner names the phase instead of silently blanking the page.
    let reconnect_banner: Option<Element<'_, Message>> = if state.runtime.reconnect_mask.is_active()
    {
        let mask = &state.runtime.reconnect_mask;
        let detail = match (mask.attempt, mask.retry_in_ms) {
            (Some(attempt), Some(retry_ms)) => {
                format!(
                    "{} · {} {}",
                    mask.message.clone().unwrap_or_default(),
                    attempt,
                    retry_ms
                )
            }
            (Some(attempt), None) => {
                format!(
                    "{} · #{}",
                    mask.message.clone().unwrap_or_default(),
                    attempt
                )
            }
            _ => mask.message.clone().unwrap_or_default(),
        };
        Some(
            container(
                row![
                    icon_themed(Icon::Shield, 16.0, |t: &Theme| tokens(t).on_accent),
                    Space::new().width(theme::SP_SM),
                    theme::role_body_text(detail).style(|t: &Theme| text::Style {
                        color: Some(tokens(t).on_accent)
                    }),
                    Space::new().width(Length::Fill),
                ]
                .align_y(Alignment::Center),
            )
            .padding([10, 16])
            .width(Length::Fill)
            .style(|t: &Theme| {
                let tk = tokens(t);
                container::Style {
                    background: Some(
                        Color {
                            a: 0.85,
                            ..tk.accent
                        }
                        .into(),
                    ),
                    border: Border {
                        radius: border::Radius::from(theme::R_CARD),
                        width: theme::HAIRLINE,
                        color: tk.accent,
                    },
                    ..Default::default()
                }
            })
            .id(InteractionRegion::OverviewReconnectMask.id())
            .into(),
        )
    } else {
        None
    };

    // Reorderable cards are assembled according to the shared layout order so
    // the Iced surface honours the same `OverviewLayoutSnapshot` Bevy does.
    // Active-exit / public-IP / latency are the fixed support row and are not
    // part of the reorderable set.
    let mut reorderable: Vec<(OverviewCardKind, Element<'_, Message>)> = vec![
        (
            OverviewCardKind::RoutingIntentSegment,
            routing_intent_segment,
        ),
        (OverviewCardKind::Traffic, traffic),
        (OverviewCardKind::Metrics, stats),
        (OverviewCardKind::MasterSwitches, masters),
        (OverviewCardKind::Topology, topology),
        (OverviewCardKind::Quota, quota),
    ];
    let lower_row = row![
        active_exit_card(state, &lang),
        current_ip_card(state, &lang, is_en),
        latency_card(state, &lang, is_en),
    ]
    .spacing(theme::SP_LG)
    .width(Length::Fill);

    let mut content = column![header];
    if let Some(banner) = reconnect_banner {
        content = content.push(banner);
    }
    content = content.push(hero).spacing(theme::SP_LG);
    let mut ordered: Vec<(_, Element<'_, Message>)> = Vec::new();
    for kind in &state.diag.overview_card_layout.order {
        if let Some(pos) = reorderable.iter().position(|(k, _)| k == kind) {
            let (_, element) = reorderable.remove(pos);
            ordered.push((*kind, element));
        }
    }
    // Any card missing from the persisted order (e.g. a newly added kind) is
    // appended in canonical order so no card can silently disappear.
    ordered.extend(reorderable);
    for (kind, element) in ordered {
        content = content.push(card_reorder_row(state, &lang, kind, element));
    }
    content = content.push(lower_row);
    content = content.push(overview_layout_controls(state, &lang));
    let content = content.spacing(theme::SP_LG).max_width(1100);

    modern_scrollable(content)
        .id(OVERVIEW_SCROLL_ID)
        .height(Length::Fill)
        .into()
}

/// Stable identity of the Overview page scrollable.
///
/// The capture scrolls this element to bring a card that lives below the fold
/// into the measured region, so the identity is part of the capture contract.
pub const OVERVIEW_SCROLL_ID: &str = "overview-scroll";

/// Wrap one reorderable Overview card with its up/down controls so both
/// surfaces expose the same shared-layout reorder intent.
fn card_reorder_row<'a>(
    state: &AppState,
    _lang: &Lang<'a>,
    kind: OverviewCardKind,
    card: Element<'a, Message>,
) -> Element<'a, Message> {
    let layout = &state.diag.overview_card_layout;
    let order = &layout.order;
    let position = order.iter().position(|k| *k == kind);
    let can_up = !layout.locked && position.is_some_and(|p| p > 0);
    let can_down = !layout.locked && position.is_some_and(|p| p + 1 < order.len());

    let up: Element<'a, Message> = if can_up {
        icon_button(Icon::ArrowUp, 12.0, Message::MoveOverviewCardUp(kind))
    } else {
        Space::new().width(0).into()
    };
    let down: Element<'a, Message> = if can_down {
        icon_button(Icon::ArrowDown, 12.0, Message::MoveOverviewCardDown(kind))
    } else {
        Space::new().width(0).into()
    };

    column![
        row![
            Space::new().width(Length::Fill),
            down,
            Space::new().width(2),
            up
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill),
        card,
    ]
    .spacing(theme::SP_XS)
    .width(Length::Fill)
    .into()
}

/// The shared owner's reorder lock plus the conditional reset action.
fn overview_layout_controls<'a>(state: &AppState, lang: &Lang<'a>) -> Element<'a, Message> {
    let layout = &state.diag.overview_card_layout;
    let lock_key = if layout.locked {
        "overview_unlock_card_layout"
    } else {
        "overview_lock_card_layout"
    };
    let mut controls = row![
        Space::new().width(Length::Fill),
        text_btn(
            lang.tr(lock_key).to_string(),
            style_ghost,
            Some(Message::SetOverviewCardLayoutLock(!layout.locked)),
        ),
    ]
    .align_y(Alignment::Center);
    if !layout.locked && layout.order != OverviewCardKind::DEFAULT_ORDER.to_vec() {
        controls = controls.push(Space::new().width(theme::SP_SM));
        controls = controls.push(icon_button(
            Icon::RefreshCw,
            13.0,
            Message::ResetOverviewCardOrder,
        ));
        controls = controls.push(Space::new().width(theme::SP_XS));
        controls = controls.push(
            theme::role_body_text(lang.tr("overview_reset_card_order").to_string()).style(
                |t: &Theme| text::Style {
                    color: Some(tokens(t).text_secondary),
                },
            ),
        );
    }
    controls.into()
}

#[cfg(test)]
#[path = "../../tests/gui/overview_tests.rs"]
mod overview_tests;
