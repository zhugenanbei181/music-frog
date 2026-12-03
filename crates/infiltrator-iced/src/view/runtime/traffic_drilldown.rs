//! The traffic audit's cross-dimensional drilldown panel (TRAFFICAUDIT-001).
//!
//! The owner answers the reader's window with the whole process → domain or
//! device → outbound tree, already reduced and ranked. This panel draws that
//! answer and publishes the two typed intents it offers: drill into one
//! process, or collapse the drilldown. It folds nothing — every name, every
//! byte count and every share comes from the owner's readback.

use crate::state::AppState;
use crate::state::traffic::TrafficDrilldownSelection;
use crate::types::message::bus::Message;
use crate::types::message::traffic_page_intent::TrafficPageIntent;
use crate::view::component_forms::row_card_surface;
use crate::view::components::{BadgeKind, badge, empty_state, section_header};
use crate::view::svg_icons::Icon;
use crate::view::theme;
use crate::view::theme::{SP_MD, SP_SM, SP_XS, tokens};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_presentation::traffic_drilldown_projection::{
    TrafficDrilldownBranchProjection, TrafficDrilldownProcessProjection,
    TrafficDrilldownProjection, project_traffic_drilldown, project_traffic_drilldown_processes,
};
use infiltrator_shared::locales::{Lang, Localizer};

/// How many processes the drilldown lists.
pub const DRILLDOWN_PROCESS_LIMIT: usize = 6;

/// Indent of one nesting level of the drilldown tree.
const TREE_INDENT: f32 = 18.0;

/// The drilldown panel: the owner's process list and the expanded subtree.
///
/// Without an owner answer there is no drilldown to draw, so the panel
/// answers `None` and the audit card shows its own empty state instead.
pub(crate) fn drilldown_section<'a>(
    state: &'a AppState,
    lang: Lang<'a>,
) -> Option<Element<'a, Message>> {
    let readback = state
        .diag
        .traffic_audit
        .drilldown_readback(DRILLDOWN_PROCESS_LIMIT)?;
    let processes = project_traffic_drilldown_processes(&readback);
    if processes.is_empty() {
        return Some(empty_state(
            Icon::Network,
            lang.tr("traffic_drilldown_empty").as_ref(),
            lang.tr("traffic_drilldown_empty_desc").as_ref(),
        ));
    }

    let selection = &state.diag.traffic_audit.drilldown;
    let expanded = match selection {
        TrafficDrilldownSelection::Closed => None,
        TrafficDrilldownSelection::Process(process) => {
            project_traffic_drilldown(&readback, process)
        }
    };

    let mut list = column![].spacing(SP_XS);
    for process in &processes {
        let is_open = matches!(
            selection,
            TrafficDrilldownSelection::Process(selected) if selected == &process.process
        );
        list = list.push(process_row(process, is_open, &lang));
    }

    let mut body = column![
        section_header(lang.tr("traffic_drilldown_title").as_ref(), None),
        Space::new().height(SP_XS),
        list,
    ]
    .spacing(SP_XS);

    if let Some(expanded) = expanded {
        body = body
            .push(Space::new().height(SP_SM))
            .push(drilldown_tree(&expanded, &lang));
    }

    Some(body.into())
}

/// One process of the drilldown list, with the action that opens its tree.
fn process_row<'a>(
    process: &TrafficDrilldownProcessProjection,
    is_open: bool,
    lang: &Lang<'a>,
) -> Element<'a, Message> {
    let action = button(theme::role_body_text(
        lang.tr(if is_open {
            "traffic_drilldown_close"
        } else {
            "traffic_drilldown_open"
        })
        .to_string(),
    ))
    .padding([2, 8])
    .style(button::secondary)
    .on_press(Message::TrafficPage(if is_open {
        TrafficPageIntent::CloseDrilldown
    } else {
        TrafficPageIntent::OpenDrilldown(process.process.clone())
    }));

    container(
        row![
            theme::role_body_text(process.process.clone()).style(|t: &Theme| text::Style {
                color: Some(tokens(t).text_primary),
            }),
            Space::new().width(Length::Fill),
            badge(process.total_label.clone(), BadgeKind::Neutral),
            Space::new().width(SP_MD),
            theme::role_body_text(format!("{:.1}%", process.share_percent)).style(|t: &Theme| {
                text::Style {
                    color: Some(tokens(t).text_secondary),
                }
            },),
            Space::new().width(SP_MD),
            action,
        ]
        .align_y(Alignment::Center),
    )
    .padding([SP_SM, SP_MD])
    .width(Length::Fill)
    .style(row_card_surface)
    .into()
}

/// The expanded process: its domain and device branches, and the outbound
/// nodes each of them left through.
fn drilldown_tree<'a>(
    expanded: &TrafficDrilldownProjection,
    lang: &Lang<'a>,
) -> Element<'a, Message> {
    let mut branches = column![].spacing(SP_XS);
    for branch in &expanded.branches {
        branches = branches.push(branch_row(branch, lang));
    }

    container(
        column![
            row![
                theme::role_body_text(expanded.process.clone()).style(|t: &Theme| text::Style {
                    color: Some(tokens(t).text_primary),
                }),
                Space::new().width(Length::Fill),
                badge(expanded.total_label.clone(), BadgeKind::Accent),
                Space::new().width(SP_MD),
                theme::role_body_text(format!("{:.1}%", expanded.share_percent)).style(
                    |t: &Theme| text::Style {
                        color: Some(tokens(t).text_secondary),
                    },
                ),
            ]
            .align_y(Alignment::Center),
            Space::new().height(SP_XS),
            branches,
        ]
        .spacing(SP_XS),
    )
    .padding([SP_SM, SP_MD])
    .width(Length::Fill)
    .style(row_card_surface)
    .into()
}

/// One domain or device branch, and the outbound nodes beneath it.
fn branch_row<'a>(
    branch: &TrafficDrilldownBranchProjection,
    lang: &Lang<'a>,
) -> Element<'a, Message> {
    let mut outbounds = column![].spacing(2.0);
    for outbound in &branch.outbounds {
        outbounds = outbounds.push(
            row![
                Space::new().width(TREE_INDENT),
                theme::role_body_text(outbound.entity.clone()).style(|t: &Theme| text::Style {
                    color: Some(tokens(t).text_secondary),
                }),
                Space::new().width(Length::Fill),
                theme::role_body_text(outbound.total_label.clone()).style(|t: &Theme| {
                    text::Style {
                        color: Some(tokens(t).text_tertiary),
                    }
                },),
                Space::new().width(SP_MD),
                theme::role_body_text(format!("{:.1}%", outbound.share_percent)).style(
                    |t: &Theme| text::Style {
                        color: Some(tokens(t).text_tertiary),
                    },
                ),
            ]
            .align_y(Alignment::Center),
        );
    }

    column![
        row![
            Space::new().width(TREE_INDENT / 2.0),
            theme::role_body_text(lang.tr(branch.branch_label_key).to_string()).style(
                |t: &Theme| text::Style {
                    color: Some(tokens(t).text_tertiary),
                },
            ),
            Space::new().width(SP_SM),
            theme::role_body_text(branch.entity.clone()).style(|t: &Theme| text::Style {
                color: Some(tokens(t).text_primary),
            }),
            Space::new().width(Length::Fill),
            theme::role_body_text(branch.total_label.clone()).style(|t: &Theme| text::Style {
                color: Some(tokens(t).text_secondary),
            }),
            Space::new().width(SP_MD),
            theme::role_body_text(format!("{:.1}%", branch.share_percent)).style(|t: &Theme| {
                text::Style {
                    color: Some(tokens(t).text_secondary),
                }
            },),
        ]
        .align_y(Alignment::Center),
        outbounds,
    ]
    .spacing(2.0)
    .into()
}

#[cfg(test)]
#[path = "../../../tests/gui/traffic_drilldown_tests.rs"]
mod tests;
