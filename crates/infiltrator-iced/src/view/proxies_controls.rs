//! Native proxy filters, all sort options and editable probe settings.
use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::view::components::{icon_button, toggle_switch};
use crate::view::page_chrome::{FilterBandMount, filter_band_mount};
use crate::view::svg_icons;
use crate::view::svg_icons::Icon;
use crate::view::theme;
use crate::view::theme::tokens;
use iced::advanced::widget::Id;
use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, Theme, border};
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::surface_snapshot::PageId;
use infiltrator_presentation::proxies_page_model::PROXY_SORT_OPTIONS;
use infiltrator_shared::i18n_interpolator::interpolate;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::outbound::inventory::OutboundInventoryState;
use lurker_core_contract::outbound::preferences::OutboundSortOrder;

/// Product outbound sorting uses the shared typed preference vocabulary.
pub(super) const SORT_ORDERS: [OutboundSortOrder; 5] = PROXY_SORT_OPTIONS;
pub(super) const SORT_LABEL_KEYS: [&str; 5] = [
    "outbound_sort_default",
    "outbound_sort_latency_ascending",
    "outbound_sort_latency_descending",
    "outbound_sort_name_ascending",
    "outbound_sort_name_descending",
];

/// The proxies page's filter band: the search field, the alive toggle and the
/// sort segments.
///
/// The band's arrangement comes from the shared page chrome, so the page states
/// no tier rule of its own. A filter the chrome folds into the title band keeps
/// its sort on the row under the search field; a filter that owns a row carries
/// the sort beside it.
pub(crate) fn filter_band<'a>(state: &'a AppState, lang: &Lang<'a>) -> Element<'a, Message> {
    let search_box = row![
        svg_icons::icon_themed(Icon::Search, 14.0, |t: &Theme| tokens(t).text_tertiary),
        text_input(
            lang.tr("proxies_search_placeholder").as_ref(),
            &state.runtime.proxy_filter,
        )
        .on_input(Message::FilterProxies)
        .padding([5, 9])
        .width(Length::Fixed(180.0))
        .style(proxies_input_style),
        if state.runtime.proxy_filter.is_empty() {
            Element::from(Space::new().width(0))
        } else {
            icon_button(Icon::X, 12.0, Message::FilterProxies(String::new()))
        },
    ]
    .spacing(theme::SP_XS)
    .align_y(Alignment::Center);

    let search_box = container(search_box).id(search_region_id());
    let alive_toggle = row![
        theme::role_body_text(lang.tr("proxies_filter_alive")).style(|t: &Theme| text::Style {
            color: Some(tokens(t).text_secondary),
        }),
        Space::new().width(theme::SP_XS),
        toggle_switch(
            state.runtime.proxies_model.healthy_only(),
            Message::ToggleFilterAlive,
        ),
    ]
    .spacing(theme::SP_XS)
    .align_y(Alignment::Center);

    let mut sort_segment = row![].spacing(2);
    for (index, order) in SORT_ORDERS.iter().copied().enumerate() {
        let active = state.runtime.proxies_model.sort_order() == order;
        let label = theme::role_body_text(lang.tr(SORT_LABEL_KEYS[index]))
            .font(if active {
                theme::font_for(TextRole::LabelStrong)
            } else {
                theme::font_for(TextRole::Label)
            })
            .style(move |t: &Theme| text::Style {
                color: Some(if active {
                    tokens(t).text_primary
                } else {
                    tokens(t).text_secondary
                }),
            });

        let mut segment = button(container(label).padding([5, 10])).padding(0).style(
            move |t: &Theme, _status| {
                let tk = tokens(t);
                if active {
                    button::Style {
                        background: Some(tk.card_bg.into()),
                        border: Border {
                            radius: border::Radius::from(theme::R_CONTROL),
                            ..Default::default()
                        },
                        shadow: tk.card_shadow,
                        text_color: tk.text_primary,
                        ..Default::default()
                    }
                } else {
                    button::Style {
                        background: None,
                        border: Border {
                            radius: border::Radius::from(theme::R_CONTROL),
                            ..Default::default()
                        },
                        text_color: tk.text_secondary,
                        ..Default::default()
                    }
                }
            },
        );

        if !active {
            segment = segment.on_press(Message::SetOutboundSortOrder(order));
        }

        sort_segment = sort_segment.push(segment);
    }

    let sort_segment = container(sort_segment)
        .padding(2)
        .style(|t: &Theme| container::Style {
            background: Some(tokens(t).control_bg.into()),
            border: Border {
                radius: border::Radius::from(theme::R_CONTROL),
                width: theme::HAIRLINE,
                color: tokens(t).card_border,
            },
            ..Default::default()
        });

    let filters: Element<'a, Message> =
        match filter_band_mount(PageId::Proxies, state.shell.viewport.tier) {
            FilterBandMount::TitleBand => column![
                row![search_box, Space::new().width(Length::Fill), alive_toggle]
                    .spacing(theme::SP_SM)
                    .align_y(Alignment::Center),
                sort_segment,
            ]
            .spacing(theme::SP_SM)
            .into(),
            FilterBandMount::OwnRow => row![
                search_box,
                alive_toggle,
                Space::new().width(Length::Fill),
                sort_segment
            ]
            .spacing(theme::SP_SM)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
        };
    filters
}

/// The page's controls: the filter band, the search status and the delay-test
/// group.
pub fn controls<'a>(state: &'a AppState, lang: &Lang<'a>) -> Element<'a, Message> {
    let filters = filter_band(state, lang);
    let typed_inventory_ready = state.is_product_command_ingress()
        && state
            .runtime
            .outbound_inventory
            .data
            .as_ref()
            .is_some_and(|snapshot| {
                matches!(snapshot.inventory(), OutboundInventoryState::Ready { .. })
            });
    let status = if let Some(failure) = state.runtime.proxy_search.failure() {
        row![
            theme::role_body_text(interpolate(
                lang.tr("proxies_search_failed").as_ref(),
                &[("reason", failure.message.as_str())]
            )),
            button(theme::role_body_text(lang.tr("proxies_search_retry")))
                .on_press(Message::FilterProxies(state.runtime.proxy_filter.clone()))
        ]
        .spacing(theme::SP_SM)
        .into()
    } else if let Some(failure) = state
        .runtime
        .proxies_model
        .preference_write_phase()
        .failure()
    {
        Element::from(theme::role_body_text(interpolate(
            lang.tr("proxies_preferences_failed").as_ref(),
            &[("reason", failure.message.as_str())],
        )))
    } else if typed_inventory_ready && state.runtime.proxies_model.healthy_only() {
        Element::from(theme::role_body_text(
            lang.tr("proxies_alive_filter_unknown"),
        ))
    } else if !state.runtime.proxy_filter.trim().is_empty()
        && state
            .runtime
            .proxy_groups
            .iter()
            .all(|group| group.proxies.is_empty())
    {
        Element::from(theme::role_body_text(lang.tr("proxies_search_empty")))
    } else {
        Element::from(theme::role_body_text(lang.tr("proxies_search_hint")))
    };
    column![filters, status, delay_test_group(state, lang)]
        .spacing(theme::SP_SM)
        .width(Length::Fill)
        .into()
}

/// Compact bordered control group for the delay-test endpoint.
fn delay_test_group<'a>(state: &'a AppState, lang: &Lang<'_>) -> Element<'a, Message> {
    let settings = state.runtime.runtime_probe_settings_editor.applied();
    let caption = settings
        .map(|settings| format!("{} · {} ms", settings.url(), settings.timeout_ms()))
        .unwrap_or_else(|| lang.tr("proxy_probe_settings_unavailable").into_owned());
    container(
        row![
            button(theme::role_body_text(lang.tr("proxy_probe_settings_title")))
                .on_press(Message::OpenRuntimeProbeSettings),
            theme::role_body_text(caption).width(Length::Fill),
        ]
        .spacing(theme::SP_SM)
        .align_y(Alignment::Center),
    )
    .padding(theme::SP_SM)
    .style(delay_group_surface)
    .into()
}

/// Hairline-bordered control-group surface (tokens, control radius).
fn delay_group_surface(t: &Theme) -> container::Style {
    let tk = tokens(t);
    container::Style {
        background: Some(tk.control_bg.into()),
        border: Border {
            radius: border::Radius::from(theme::R_CONTROL),
            width: theme::HAIRLINE,
            color: tk.card_border,
        },
        ..Default::default()
    }
}

/// Token-driven text-input style of the proxies page.
///
/// The page-wide search box and every group's own filter box are the same
/// control, so they share one style instead of two look-alikes.
pub(crate) fn proxies_input_style(t: &Theme, status: text_input::Status) -> text_input::Style {
    let tk = tokens(t);
    let (border_color, border_width) = match status {
        text_input::Status::Focused { .. } => (tk.accent, 1.5),
        _ => (tk.card_border, 1.0),
    };
    text_input::Style {
        background: tk.card_bg.into(),
        border: Border {
            radius: border::Radius::from(theme::R_CONTROL),
            width: border_width,
            color: border_color,
        },
        icon: tk.text_tertiary,
        placeholder: tk.text_tertiary,
        value: tk.text_primary,
        selection: Color {
            a: 0.25,
            ..tk.accent
        },
    }
}

pub fn search_region_id() -> Id {
    Id::new("proxy-search-input")
}
