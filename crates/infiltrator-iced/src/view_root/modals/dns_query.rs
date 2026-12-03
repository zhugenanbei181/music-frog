//! A complete native query modal with result tabs and shared bounded pagination.
use super::card::{modal_backdrop, modal_card};
use crate::state::AppState;
use crate::types::app::Route;
use crate::types::dns_query::QueryAction;
use crate::types::message::bus::Message;
use crate::view::component_forms::{form_input_style, style_accent, style_ghost};
use crate::view::scrollbar::auto_hide_scrollable;
use crate::view::theme;
use crate::view::theme::tokens;
use crate::view_root::interaction_regions::InteractionRegion;
use iced::advanced::widget::Id;
use iced::widget::{Space, button, column, container, pick_list, row, text, text_input};
use iced::{Element, Length, Theme};
use infiltrator_contract::dns_query::DnsRecordType;
use infiltrator_presentation::dns_query_actions::QuerySection;
use infiltrator_presentation::dns_query_projection::project_query;
use infiltrator_shared::dns_observation::DnsObservationTone;
use infiltrator_shared::locales::{Lang, Localizer};

/// The results list's scroll region, named so the capture rig can reveal a
/// record that lands below the dialog's viewport. The dialog's receipt requires
/// five regions, four of them above the list; without an id the rig could not
/// scroll the fifth one clear, and the frame was never published.
pub(crate) const DNS_QUERY_SCROLL_ID: &str = "dns-query-scroll";

pub fn query_modal(state: &AppState) -> Element<'_, Message> {
    let model = &state.diag.dns_query;
    let view = project_query(model, &Lang(&state.shell.lang));
    let lang = Lang(&state.shell.lang);
    let name = text_input(lang.tr("dns_query_name").as_ref(), &model.name)
        .on_input_maybe(
            view.run
                .then_some(|name| Message::DnsQuery(QueryAction::Name(name))),
        )
        .padding([8, 10])
        .style(form_input_style);
    let kind: Element<'_, Message> = if view.run {
        pick_list(DnsRecordType::ALL, Some(model.record_type), |kind| {
            Message::DnsQuery(QueryAction::RecordType(kind))
        })
        .into()
    } else {
        theme::role_body_text(model.record_type.wire()).into()
    };
    let mut tabs = row![].spacing(8);
    for section in QuerySection::ALL {
        tabs = tabs.push(
            button(theme::role_body_text(lang.tr(section.key())))
                .style(if model.section == section {
                    style_accent
                } else {
                    style_ghost
                })
                .on_press(Message::DnsQuery(QueryAction::Section(section))),
        );
    }
    let status = theme::role_body_text(view.status).style(move |theme: &Theme| text::Style {
        color: Some(match view.tone {
            DnsObservationTone::Danger => tokens(theme).danger,
            DnsObservationTone::Warning => tokens(theme).warning,
            DnsObservationTone::Success => tokens(theme).success,
            DnsObservationTone::Neutral => tokens(theme).text_secondary,
        }),
    });
    let mut actions = row![
        container(
            button(theme::role_body_text(lang.tr("dns_query_close")))
                .style(style_ghost)
                .on_press_maybe(view.close.then_some(Message::DnsQuery(QueryAction::Cancel)))
        )
        .id(InteractionRegion::DnsQueryCancel.id()),
        Space::new().width(Length::Fill),
        container(
            button(theme::role_body_text(lang.tr(if view.retry {
                "dns_query_retry"
            } else {
                "dns_query_run"
            })))
            .style(style_accent)
            .on_press_maybe(view.run.then_some(Message::DnsQuery(if view.retry {
                QueryAction::Retry
            } else {
                QueryAction::Run
            })))
        )
        .id(InteractionRegion::DnsQueryRun.id()),
    ]
    .spacing(8);
    if view.guide {
        actions = actions.push(
            button(theme::role_body_text(lang.tr("dns_query_settings")))
                .style(style_ghost)
                .on_press(Message::Navigate(Route::Settings)),
        );
    }
    let results = column![
        theme::role_body_text(view.provenance),
        theme::role_body_text(view.question),
        theme::role_body_text(view.flags),
        container(theme::role_body_text(view.records)).id(InteractionRegion::DnsQueryRecords.id())
    ]
    .spacing(8);
    let content = column![
        theme::role_body_text(lang.tr("dns_query_title")),
        row![
            container(name)
                .width(Length::Fill)
                .id(InteractionRegion::DnsQueryName.id()),
            kind
        ]
        .spacing(8),
        status,
        container(tabs).id(InteractionRegion::DnsQueryTabs.id()),
        auto_hide_scrollable(results)
            .height(Length::Fill)
            .id(Id::new(DNS_QUERY_SCROLL_ID)),
        row![
            button(theme::role_body_text(lang.tr("dns_query_previous_page")))
                .style(style_ghost)
                .on_press_maybe(
                    view.previous
                        .then_some(Message::DnsQuery(QueryAction::Previous))
                ),
            theme::role_body_text(view.counter),
            button(theme::role_body_text(lang.tr("dns_query_next_page")))
                .style(style_ghost)
                .on_press_maybe(view.next.then_some(Message::DnsQuery(QueryAction::Next))),
        ]
        .spacing(8),
        actions,
    ]
    .spacing(10)
    .height(Length::Fixed(
        (state.shell.viewport.height_px * 0.8).clamp(300.0, 580.0),
    ));
    modal_backdrop(
        container(modal_card(content.into(), 640.0))
            .id(InteractionRegion::DnsQueryDialog.id())
            .into(),
    )
}
