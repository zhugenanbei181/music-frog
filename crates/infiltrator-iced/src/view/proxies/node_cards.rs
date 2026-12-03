use super::*;
use crate::view::components::icon_button_maybe;
use crate::view::flag_plate::flag_plate;
use crate::view::theme;
use iced::widget;
use infiltrator_contract::responsive_viewport::{ProxyGridForm, proxy_node_columns};
use infiltrator_presentation::proxies_page_model::proxy_protocol_chip;
use infiltrator_shared::country_flags::node_flag_code;
use lurker_core_contract::outbound::inventory::OutboundPreferredSelectionState;
use lurker_core_contract::outbound::preferences::OutboundLayout;

/// The favourite action of one node, when the owner published its identity.
///
/// The action stays absent when the identity was not observed: the control
/// is then drawn disabled instead of accepting a press that changes nothing.
fn favorite_message(state: &AppState, member_name: &str) -> Option<Message> {
    member_view(state, member_name)
        .and_then(|node| node.id.clone())
        .map(Message::ToggleFavoriteOutbound)
}

fn inspect_message(state: &AppState, member_name: &str) -> Option<Message> {
    member_view(state, member_name)
        .and_then(|node| node.id.clone())
        .map(|id| Message::InspectOutbound(Some(id)))
}

fn preferred_action_message(
    state: &AppState,
    group_name: &str,
    member_name: &str,
) -> Option<Message> {
    let group = state
        .runtime
        .proxy_groups
        .iter()
        .find(|group| group.name == group_name)?;
    let member_id = group
        .proxies
        .iter()
        .find(|member| member.name == member_name)
        .and_then(|member| member.id.as_ref())?;
    match &group.preferred {
        OutboundPreferredSelectionState::Automatic => {
            Some(Message::ProxyPageIntent(ProxyPageIntent::PinPreferred {
                group: group_name.to_owned(),
                member: member_name.to_owned(),
            }))
        }
        OutboundPreferredSelectionState::Pinned { selected } if selected == member_id => Some(
            Message::ProxyPageIntent(ProxyPageIntent::ClearPreferred(group_name.to_owned())),
        ),
        OutboundPreferredSelectionState::Pinned { .. } => {
            Some(Message::ProxyPageIntent(ProxyPageIntent::PinPreferred {
                group: group_name.to_owned(),
                member: member_name.to_owned(),
            }))
        }
        OutboundPreferredSelectionState::Unsupported | OutboundPreferredSelectionState::Unknown => {
            None
        }
    }
}

fn preferred_action_button<'a>(
    state: &'a AppState,
    group_name: &str,
    member_name: &str,
) -> Element<'a, Message> {
    let Some(message) = preferred_action_message(state, group_name, member_name) else {
        return Space::new().width(0).into();
    };
    let clear = matches!(
        &message,
        Message::ProxyPageIntent(ProxyPageIntent::ClearPreferred(_))
    );
    let lang = Lang(&state.shell.lang);
    let label = if clear {
        lang.tr("proxies_preferred_restore_auto")
    } else {
        lang.tr("proxies_preferred_pin")
    };
    button(theme::role_body_text(label).style(|t: &Theme| text::Style {
        color: Some(tokens(t).text_secondary),
    }))
    .padding([5, 8])
    .style(ghost_pill)
    .on_press(message)
    .into()
}

/// Icon glyph for a proxy-group type tile.
pub fn group_icon(proxy_type: &str) -> Icon {
    match proxy_type {
        "URLTest" | "url-test" | "UrlTest" => Icon::Zap,
        "Fallback" | "fallback" => Icon::Shield,
        "LoadBalance" | "load-balance" | "Load-Balance" => Icon::ListChecks,
        _ => Icon::Globe,
    }
}

/// Small checkmark indicator pill for the active selected proxy node in `badge_accent`.
fn active_indicator<'a>() -> Element<'a, Message> {
    badge("✓", BadgeKind::Accent)
}

/// Common button style for active vs resting node cards with accent glow.
fn node_button_style(
    is_active: bool,
    glow_alpha: f32,
    blur_radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t: &Theme, status| {
        let tk = tokens(t);
        if is_active {
            button::Style {
                background: Some(tk.accent_soft.into()),
                border: Border {
                    radius: border::Radius::from(theme::R_CONTROL),
                    width: 1.5,
                    color: tk.accent,
                },
                shadow: Shadow {
                    color: Color {
                        a: if theme::is_amoled(t) {
                            0.35
                        } else {
                            glow_alpha
                        },
                        ..tk.accent
                    },
                    offset: Vector::new(0.0, 2.0),
                    blur_radius,
                },
                ..Default::default()
            }
        } else {
            button::Style {
                background: match status {
                    button::Status::Hovered | button::Status::Pressed => Some(tk.control_bg.into()),
                    _ => Some(tk.card_bg.into()),
                },
                border: Border {
                    radius: border::Radius::from(theme::R_CONTROL),
                    width: theme::HAIRLINE,
                    color: tk.card_border,
                },
                shadow: tk.card_shadow,
                ..Default::default()
            }
        }
    }
}

/// Node metadata extracted for card and row rendering.
struct NodeMetadata {
    node_type: Option<String>,
    udp: bool,
    is_xudp: bool,
    delay: Option<u32>,
    flag_code: Option<&'static str>,
    is_favorite: bool,
}

impl NodeMetadata {
    fn extract(state: &AppState, member_name: &str) -> Self {
        let node = state
            .runtime
            .proxy_groups
            .iter()
            .flat_map(|group| &group.proxies)
            .find(|node| node.name == member_name);
        Self {
            node_type: node.and_then(|node| node.protocol_display_name.clone()),
            udp: node.is_some_and(OutboundMemberView::supports_udp),
            // The typed contract currently reports UDP but has no XUDP field.
            is_xudp: false,
            delay: node.and_then(OutboundMemberView::latency_ms),
            flag_code: node_flag_code(
                node.map(OutboundMemberView::search_name)
                    .unwrap_or(member_name),
            ),
            is_favorite: node.is_some_and(|node| node.favorite),
        }
    }
}

/// Grid of node cards for one expanded group. The count is the shared width
/// rule's: the user's compact-view preference and every shell without a
/// labelled column stack the cards, and a labelled desktop page divides its
/// own body width by the exported 250dp floor.
pub(crate) fn proxy_node_grid_columns(state: &AppState) -> (ProxyGridForm, usize) {
    let tier = state.shell.viewport.tier;
    let form = if state.runtime.proxies_model.layout() == OutboundLayout::CompactList
        || !tier.has_labelled_sidebar()
    {
        ProxyGridForm::Stacked
    } else {
        ProxyGridForm::Desktop
    };
    let columns = proxy_node_columns(
        form,
        tier.page_body_width_px(state.shell.viewport.width_px.round() as u16),
    )
    .max(1) as usize;
    (form, columns)
}

pub(super) fn node_grid<'a>(
    state: &'a AppState,
    group_name: &str,
    members: &'a [String],
) -> Element<'a, Message> {
    let is_active = |member: &str| {
        state
            .runtime
            .proxy_groups
            .iter()
            .find(|group| group.name == group_name)
            .is_some_and(|group| group.current() == Some(member))
    };

    let (_, columns) = proxy_node_grid_columns(state);

    let mut grid = widget::column![].spacing(theme::SP_SM);
    let mut cells = row![].spacing(theme::SP_SM);
    let mut laid_out = 0usize;
    let mut row_index = 0usize;

    for member in members {
        cells = cells.push(node_card(
            state,
            group_name,
            member,
            is_active(member.as_str()),
        ));
        laid_out += 1;
        if laid_out.is_multiple_of(columns) {
            grid = grid.push(container(cells).id(group_row_id(group_name, row_index)));
            cells = row![].spacing(theme::SP_SM);
            row_index += 1;
        }
    }

    if !laid_out.is_multiple_of(columns) {
        for _ in 0..(columns - laid_out % columns) {
            cells = cells.push(Space::new().width(Length::FillPortion(1)));
        }
        grid = grid.push(container(cells).id(group_row_id(group_name, row_index)));
    }

    container(grid).id(group_grid_id(group_name)).into()
}

/// Compact single-column list of nodes for high-density viewing.
pub(super) fn node_compact_list<'a>(
    state: &'a AppState,
    group_name: &str,
    members: &'a [String],
) -> Element<'a, Message> {
    let is_active = |member: &str| {
        state
            .runtime
            .proxy_groups
            .iter()
            .find(|group| group.name == group_name)
            .is_some_and(|group| group.current() == Some(member))
    };

    let mut list = widget::column![].spacing(theme::SP_XS);
    for (index, member) in members.iter().enumerate() {
        list = list.push(
            container(node_compact_row(
                state,
                group_name,
                member,
                is_active(member.as_str()),
            ))
            .id(group_row_id(group_name, index)),
        );
    }
    container(list).id(group_grid_id(group_name)).into()
}

/// One node card in grid view with flag emoji, protocol/feature chips, latency, and actions.
fn node_card<'a>(
    state: &'a AppState,
    group_name: &str,
    member_name: &'a str,
    is_active: bool,
) -> Element<'a, Message> {
    let meta = NodeMetadata::extract(state, member_name);

    let mut chips = row![].spacing(theme::SP_XS);
    if let Some(node_type) = &meta.node_type {
        chips = chips.push(chip(proxy_protocol_chip(node_type)));
    }
    if meta.udp {
        chips = chips.push(chip("udp"));
    }
    if meta.is_xudp {
        chips = chips.push(chip("xudp"));
    }

    let star_btn = icon_button_maybe(Icon::Pin, 13.0, favorite_message(state, member_name));
    let preferred_btn = preferred_action_button(state, group_name, member_name);
    let info_btn: Element<'a, Message> = inspect_message(state, member_name).map_or_else(
        || Space::new().width(0).into(),
        |message| icon_button(Icon::Activity, 13.0, message),
    );
    let active_pill = if is_active {
        active_indicator()
    } else {
        Space::new().width(0).into()
    };

    let body = row![
        flag_plate(meta.flag_code),
        Space::new().width(theme::SP_XS),
        widget::column![
            row![
                node_name(state, group_name, member_name, 13),
                active_pill,
                if meta.is_favorite {
                    Element::from(badge("★", BadgeKind::Warning))
                } else {
                    Element::from(Space::new().width(0))
                },
            ]
            .spacing(theme::SP_XS)
            .align_y(Alignment::Center),
            chips,
        ]
        .spacing(theme::SP_XS)
        .width(Length::Fill),
        probeable_latency_badge(
            meta.delay,
            &Lang(&state.shell.lang),
            state.member_probe_message(member_name),
        ),
        preferred_btn,
        star_btn,
        info_btn,
    ]
    .spacing(theme::SP_SM)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let mut card_btn = button(
        container(body)
            .id(node_region_id(group_name, member_name))
            .width(Length::Fill)
            .padding([10, 12]),
    )
    .width(Length::FillPortion(1))
    .style(node_button_style(is_active, 0.20, 6.0));

    if !is_active && let Some(message) = state.outbound_selection_message(group_name, member_name) {
        card_btn = card_btn.on_press(message);
    }

    card_btn.into()
}

/// Compact single-line row representation.
fn node_compact_row<'a>(
    state: &'a AppState,
    group_name: &str,
    member_name: &'a str,
    is_active: bool,
) -> Element<'a, Message> {
    let meta = NodeMetadata::extract(state, member_name);

    let mut chips = row![].spacing(theme::SP_XS);
    if let Some(node_type) = &meta.node_type {
        chips = chips.push(chip(proxy_protocol_chip(node_type)));
    }
    if meta.udp {
        chips = chips.push(chip("udp"));
    }
    if meta.is_xudp {
        chips = chips.push(chip("xudp"));
    }

    let star_btn = icon_button_maybe(Icon::Pin, 12.0, favorite_message(state, member_name));
    let preferred_btn = preferred_action_button(state, group_name, member_name);
    let info_btn: Element<'a, Message> = inspect_message(state, member_name).map_or_else(
        || Space::new().width(0).into(),
        |message| icon_button(Icon::Activity, 12.0, message),
    );
    let active_pill = if is_active {
        active_indicator()
    } else {
        Space::new().width(0).into()
    };

    let body = row![
        flag_plate(meta.flag_code),
        Space::new().width(theme::SP_XS),
        node_name(state, group_name, member_name, 12),
        active_pill,
        if meta.is_favorite {
            Element::from(badge("★", BadgeKind::Warning))
        } else {
            Element::from(Space::new().width(0))
        },
        Space::new().width(theme::SP_XS),
        chips,
        Space::new().width(Length::Fill),
        probeable_latency_badge(
            meta.delay,
            &Lang(&state.shell.lang),
            state.member_probe_message(member_name),
        ),
        preferred_btn,
        star_btn,
        info_btn,
    ]
    .spacing(theme::SP_SM)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let mut row_btn = button(
        container(body)
            .id(node_region_id(group_name, member_name))
            .width(Length::Fill)
            .padding([6, 10]),
    )
    .width(Length::Fill)
    .style(node_button_style(is_active, 0.16, 4.0));

    if !is_active && let Some(message) = state.outbound_selection_message(group_name, member_name) {
        row_btn = row_btn.on_press(message);
    }

    row_btn.into()
}
