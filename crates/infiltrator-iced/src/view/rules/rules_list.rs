//! Custom rules list: hit statistics, the tracer/add panels, the virtualised
//! list window and the publish-truncation note.

use super::{display_rule_type, semantic_badge_kind};
use crate::state::AppState;
use crate::types::message::RuleListInteractionAction;
use crate::types::message::bus::Message;
use crate::types::rule_list::RuleListAction;
use crate::view::component_card::card;
use crate::view::component_forms::{
    form_field_label, form_input_style, form_pick_style, row_card_surface, search_input,
    style_accent, style_ghost, text_btn,
};
use crate::view::components::{
    BadgeKind, SCROLLBAR_GUTTER, badge, empty_state, kbd_badge, modern_scrollable, toggle_switch,
};
use crate::view::rule_hit_card::rule_hit_card;
use crate::view::rules_window::{
    RULES_LIST_SCROLL_ID, rules_rows_per_page, rules_window_page, rules_window_range,
    rules_window_spacers, visible_rule_items,
};
use crate::view::subrules_builder::subrules_panel;
use crate::view::svg_icons::Icon;
use crate::view::theme::{SP_MD, tokens};
use crate::view::{svg_icons, theme};
use crate::view_root::interaction_regions::InteractionRegion;
use iced::widget::lazy;
use iced::widget::scrollable::Viewport;
use iced::widget::{
    Id, Space, button, column, container, mouse_area, pick_list, row, text, text_input,
};
use iced::{Alignment, Border, Color, Element, Length, Theme, border};
use infiltrator_contract::responsive_viewport::PAGE_PADDING_PX;
use infiltrator_contract::rule_document::RuleRowId;
use infiltrator_domain::rules::edit::CUSTOM_RULE_TYPE_CHOICES;
use infiltrator_domain::rules::view::RULE_ROW_HEIGHT_PX;
use infiltrator_presentation::rule_row_projection::{row_detail, row_hits_copy};
use infiltrator_presentation::rules_page_model::RulesOperation;
use infiltrator_shared::i18n_interpolator::interpolate;
use infiltrator_shared::locales::{Lang, Localizer};
use zhuge_ui_core::row_page::page_slots;

use super::rule_interaction_panel::rule_interaction_panel;

/// Rule hit statistics and recency metadata.
/// Save / Saving… / Saved action used across rules panels.
pub(super) fn save_action(
    dirty: bool,
    saving: bool,
    label: String,
    saved: String,
    on_press: Message,
) -> Element<'static, Message> {
    if saving {
        text_btn("Saving...".to_string(), style_ghost, None)
    } else if dirty {
        text_btn(label, style_accent, Some(on_press))
    } else {
        text_btn(saved, style_ghost, None)
    }
}
/// Render an enhanced target group pill with an appropriate icon and status-aware styling.
fn target_group_pill<'a>(target: String, is_enabled: bool) -> Element<'a, Message> {
    let target_upper = target.to_ascii_uppercase();
    let (icon, is_direct, is_reject) = if target_upper.starts_with("DIRECT") {
        (Icon::Zap, true, false)
    } else if target_upper.starts_with("REJECT") {
        (Icon::Shield, false, true)
    } else {
        (Icon::Target, false, false)
    };

    container(
        row![
            svg_icons::icon_themed(icon, 12.0, move |t: &Theme| {
                let tk = tokens(t);
                if !is_enabled {
                    tk.text_tertiary
                } else if is_reject {
                    tk.danger
                } else if is_direct {
                    tk.success
                } else {
                    tk.accent
                }
            }),
            Space::new().width(4.0),
            theme::role_body_text(target).style(move |t: &Theme| {
                let tk = tokens(t);
                text::Style {
                    color: Some(if !is_enabled {
                        tk.text_tertiary
                    } else if is_reject {
                        tk.danger
                    } else if is_direct {
                        tk.success
                    } else {
                        tk.text_primary
                    }),
                }
            }),
        ]
        .align_y(Alignment::Center),
    )
    .padding([3, 10])
    .style(move |t: &Theme| {
        let tk = tokens(t);
        let border_color = if !is_enabled {
            tk.card_border
        } else if is_reject {
            Color {
                a: 0.25,
                ..tk.danger
            }
        } else if is_direct {
            Color {
                a: 0.25,
                ..tk.success
            }
        } else {
            Color {
                a: 0.25,
                ..tk.accent
            }
        };
        let bg_color = if !is_enabled {
            tk.chip_bg
        } else if is_reject {
            Color {
                a: 0.10,
                ..tk.danger
            }
        } else if is_direct {
            Color {
                a: 0.10,
                ..tk.success
            }
        } else {
            Color {
                a: 0.08,
                ..tk.accent
            }
        };
        container::Style {
            background: Some(bg_color.into()),
            border: Border {
                radius: border::Radius::from(theme::R_CHIP),
                width: theme::HAIRLINE,
                color: border_color,
            },
            ..Default::default()
        }
    })
    .into()
}

pub(crate) fn row_region_id(id: RuleRowId) -> Id {
    Id::from(format!("rule-list-row-{}", id.0))
}

/// One rendered rule row, owned by the row's own lazy band.
///
/// The toolkit's lazy widget rebuilds a band only when its dependency
/// changes, so the band owns the row's rendered facts instead of borrowing
/// them: the dependency *is* the rendered row, and a row that did not change
/// keeps the widget tree the toolkit already built for it.
#[derive(Clone, PartialEq, Hash)]
struct RuleRowBand {
    row_id: RuleRowId,
    enabled: bool,
    display_type: String,
    badge: u8,
    payload: String,
    detail: String,
    hits: String,
    target: String,
    can_move_up: bool,
    can_move_down: bool,
    can_edit: bool,
    actions_enabled: bool,
    /// #137: whether the row's action buttons are revealed. Part of the
    /// band's identity so a hover change lazily rebuilds exactly that row.
    actions_visible: bool,
    /// The width the band is painted with, in whole pixels.
    width: u32,
}

impl RuleRowBand {
    /// The semantic badge the row carries, as the palette's own kind.
    fn badge_kind(&self) -> BadgeKind {
        match self.badge {
            0 => BadgeKind::Accent,
            1 => BadgeKind::Warning,
            2 => BadgeKind::Neutral,
            _ => BadgeKind::Neutral,
        }
    }
}

/// The width one rule row is painted with.
///
/// The toolkit's lazy widget paints a band only when the band itself has an
/// exact width: a band whose own width is fluid is never painted, so the
/// rows take the content width the shared responsive contract describes — the
/// window less the shell's rail and the page's padding — less the scrollbar's
/// own gutter.
fn rules_row_width(state: &AppState) -> u32 {
    let viewport = &state.shell.viewport;
    let rail = viewport.tier.sidebar_form().width_px().unwrap_or(0) as f32;
    let padding = 2.0 * PAGE_PADDING_PX as f32;
    (viewport.width_px - rail - padding - SCROLLBAR_GUTTER)
        .round()
        .max(0.0) as u32
}

const RULE_ROW_ACTION_WIDTH: f32 = 14.0;

fn rule_row_action_button(icon: Icon, on_press: Option<Message>) -> Element<'static, Message> {
    let glyph = svg_icons::icon_themed(icon, 12.0, |t: &Theme| tokens(t).text_secondary);
    button(glyph)
        .padding(1)
        .width(Length::Fixed(RULE_ROW_ACTION_WIDTH))
        .height(Length::Fixed(20.0))
        .style(|t: &Theme, status| {
            let tk = tokens(t);
            button::Style {
                background: match status {
                    button::Status::Hovered => Some(tk.hover.into()),
                    button::Status::Pressed => Some(tk.pressed.into()),
                    _ => None,
                },
                border: Border {
                    radius: border::Radius::from(theme::R_CONTROL),
                    ..Default::default()
                },
                text_color: match status {
                    button::Status::Disabled => tk.text_tertiary,
                    button::Status::Hovered | button::Status::Pressed => tk.text_primary,
                    _ => tk.text_secondary,
                },
                ..Default::default()
            }
        })
        .on_press_maybe(on_press)
        .into()
}

/// Build the row the band owns.
///
/// The band owns its facts, so the element owns them too: the toolkit's lazy
/// widget keeps the element it built and hands it back without rebuilding it.
fn rule_row_element(band: &RuleRowBand) -> Element<'static, Message> {
    let row_id = band.row_id;
    let is_enabled = band.enabled;
    // #137: the reorder actions fade in on row hover — the placeholders
    // keep the row geometry stable so nothing shifts when they reveal.
    let actions_live = band.actions_visible && band.actions_enabled && band.can_move_up;
    let up_button = if actions_live {
        rule_row_action_button(Icon::ArrowUp, Some(Message::MoveRuleUp(row_id)))
    } else {
        Space::new()
            .width(RULE_ROW_ACTION_WIDTH)
            .height(20.0)
            .into()
    };
    let actions_live = band.actions_visible && band.actions_enabled && band.can_move_down;
    let down_button = if actions_live {
        rule_row_action_button(Icon::ArrowDown, Some(Message::MoveRuleDown(row_id)))
    } else {
        Space::new()
            .width(RULE_ROW_ACTION_WIDTH)
            .height(20.0)
            .into()
    };
    let actions_live = band.actions_visible && band.actions_enabled && band.can_edit;
    let edit_button = if actions_live {
        rule_row_action_button(
            Icon::Pencil,
            Some(Message::RuleListInteraction(
                RuleListInteractionAction::BeginEdit(row_id),
            )),
        )
    } else {
        Space::new()
            .width(RULE_ROW_ACTION_WIDTH)
            .height(20.0)
            .into()
    };
    let actions_live = band.actions_visible && band.actions_enabled;
    let insert_button = if actions_live {
        rule_row_action_button(
            Icon::Plus,
            Some(Message::RuleListInteraction(
                RuleListInteractionAction::BeginInsertAfter(row_id),
            )),
        )
    } else {
        Space::new()
            .width(RULE_ROW_ACTION_WIDTH)
            .height(20.0)
            .into()
    };
    let delete_button = if actions_live {
        rule_row_action_button(
            Icon::Trash2,
            Some(Message::RuleListInteraction(
                RuleListInteractionAction::RequestDelete(row_id),
            )),
        )
    } else {
        Space::new()
            .width(RULE_ROW_ACTION_WIDTH)
            .height(20.0)
            .into()
    };
    let target_label = if band.target.is_empty() {
        "—".to_owned()
    } else {
        band.target.clone()
    };
    let row_container = container(
        row![
            toggle_switch(is_enabled, move |_| Message::ToggleRuleEnabled(row_id)),
            Space::new().width(theme::SP_SM),
            badge(band.display_type.clone(), band.badge_kind()),
            Space::new().width(theme::SP_MD),
            column![
                theme::role_body_text(if band.payload.is_empty() {
                    "—".to_owned()
                } else {
                    band.payload.clone()
                })
                .style(move |t: &Theme| text::Style {
                    color: Some(if is_enabled {
                        tokens(t).text_primary
                    } else {
                        tokens(t).text_tertiary
                    }),
                }),
                theme::role_body_text(band.detail.clone()),
                if !band.target.is_empty() {
                    Element::from(
                        row![
                            theme::role_body_text("➔ ").style(|t: &Theme| text::Style {
                                color: Some(tokens(t).text_tertiary)
                            }),
                            theme::role_body_text(band.target.clone()).style(move |t: &Theme| {
                                text::Style {
                                    color: Some(if is_enabled {
                                        tokens(t).text_secondary
                                    } else {
                                        tokens(t).text_tertiary
                                    }),
                                }
                            }),
                        ]
                        .align_y(Alignment::Center),
                    )
                } else {
                    Element::from(Space::new().width(0).height(0))
                },
            ]
            .width(Length::Fill),
            theme::role_body_text(band.hits.clone()),
            Space::new().width(theme::SP_MD),
            target_group_pill(target_label, is_enabled),
            Space::new().width(theme::SP_SM),
            row![
                edit_button,
                insert_button,
                delete_button,
                up_button,
                down_button
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        ]
        .align_y(Alignment::Center),
    )
    .padding([theme::SP_SM, SP_MD])
    .id(row_region_id(row_id))
    .width(Length::Fixed(band.width as f32))
    // DUAL-11-08: fixed-height rows are what makes the window
    // arithmetic exact; content that would overflow is clipped
    // instead of pushing the row taller.
    .height(Length::Fixed(RULE_ROW_HEIGHT_PX))
    .clip(true)
    .style(row_card_surface);
    // #137: hover reveals the reorder actions; leaving the row fades them
    // back out. The focus fact lives in the editor state, not the band.
    mouse_area(row_container)
        .on_enter(Message::RuleRowFocused(Some(row_id)))
        .on_exit(Message::RuleRowFocused(None))
        .into()
}

fn add_rule_panel<'a>(
    state: &'a AppState,
    lang: &Lang<'_>,
    available_targets: Vec<String>,
) -> Element<'a, Message> {
    let rule_types = CUSTOM_RULE_TYPE_CHOICES
        .iter()
        .map(|choice| (*choice).to_string())
        .collect::<Vec<String>>();
    let add_rule_btn_style = if state
        .editor
        .rules_model
        .operation(RulesOperation::AddRule)
        .is_running()
    {
        style_ghost
    } else {
        style_accent
    };

    let fields = row![
        column![
            form_field_label(lang.tr("rules_type").to_string()),
            Space::new().height(theme::SP_XS),
            pick_list(
                rule_types,
                Some(&state.editor.new_rule_type),
                Message::UpdateNewRuleType
            )
            .width(Length::Fill)
            .style(form_pick_style),
        ]
        .width(Length::FillPortion(1)),
        Space::new().width(theme::SP_LG),
        column![
            form_field_label(lang.tr("rules_payload").to_string()),
            Space::new().height(theme::SP_XS),
            text_input("e.g. google.com", &state.editor.new_rule_payload)
                .on_input(Message::UpdateNewRulePayload)
                .padding([8, 12])
                .style(form_input_style),
        ]
        .width(Length::FillPortion(2)),
        Space::new().width(theme::SP_LG),
        column![
            form_field_label(lang.tr("rules_target").to_string()),
            Space::new().height(theme::SP_XS),
            pick_list(
                available_targets,
                Some(&state.editor.new_rule_target),
                Message::UpdateNewRuleTarget
            )
            .width(Length::Fill)
            .style(form_pick_style),
        ]
        .width(Length::FillPortion(1)),
        Space::new().width(theme::SP_LG),
        column![
            Space::new().height(18.0),
            row![
                button(
                    row![
                        svg_icons::icon_themed(Icon::Plus, 14.0, |t: &Theme| {
                            if state
                                .editor
                                .rules_model
                                .operation(RulesOperation::AddRule)
                                .is_running()
                            {
                                tokens(t).text_secondary
                            } else {
                                tokens(t).on_accent
                            }
                        }),
                        theme::role_body_text(lang.tr("rules_add_btn").to_string()),
                    ]
                    .spacing(theme::SP_SM)
                )
                .padding([8, 16])
                .style(add_rule_btn_style)
                .on_press_maybe(
                    state
                        .editor
                        .rule_form_binding
                        .current(&state.editor.rule_list)
                        .then_some(Message::AddCustomRule)
                ),
                Space::new().width(theme::SP_SM),
                text_btn(
                    lang.tr("rules_inject_game_presets").to_string(),
                    style_ghost,
                    state
                        .editor
                        .rule_form_binding
                        .current(&state.editor.rule_list)
                        .then_some(Message::ApplyGameRoutingPresets)
                ),
            ]
            .align_y(Alignment::Center),
        ],
    ]
    .align_y(Alignment::Center);
    let reset = text_btn(
        lang.tr("rules_form_discard").to_string(),
        style_ghost,
        (!state.editor.rule_list.is_pending() && !state.editor.rule_list.is_awaiting_readback())
            .then_some(Message::RuleList(RuleListAction::DiscardForm)),
    );
    card(
        Some(lang.tr("rules_add_custom").to_string()),
        column![
            fields,
            theme::role_body_text(
                state
                    .editor
                    .rule_form_binding
                    .status(&state.editor.rule_list, &Lang(&state.shell.lang))
            ),
            reset,
        ]
        .spacing(theme::SP_SM),
    )
}

/// DUAL-11-08: honest note shown only while the shared read model reports a
/// truncated published view. The Iced editor list is loaded in full from the
/// profile, so this states the publish cap instead of pretending a windowed
/// O(1) render exists.
pub fn publish_truncation_line(state: &AppState, lang: &Lang<'_>) -> Option<String> {
    let omitted = state
        .editor
        .rule_publish_omitted
        .filter(|omitted| *omitted > 0)?;
    Some(interpolate(
        &lang.tr("rules_publish_truncated"),
        &[
            ("omitted", &omitted.to_string()),
            ("limit", &state.editor.rule_publish_limit.to_string()),
        ],
    ))
}

fn publish_truncation_note<'a>(state: &'a AppState, lang: &Lang<'_>) -> Element<'a, Message> {
    match publish_truncation_line(state, lang) {
        Some(line) => theme::role_body_text(line)
            .style(|t: &Theme| text::Style {
                color: Some(tokens(t).warning),
            })
            .into(),
        None => Space::new().width(0).height(0).into(),
    }
}
pub(super) fn rules_list_view<'a>(
    state: &'a AppState,
    lang: &Lang<'_>,
    available_targets: Vec<String>,
) -> Element<'a, Message> {
    let add_rule_form = add_rule_panel(state, lang, available_targets);

    let search_bar = container(search_input(
        lang.tr("rules_filter_placeholder").as_ref(),
        state.editor.rules_model.filter_text(),
        Message::FilterRules,
        Message::FilterRules(String::new()),
    ))
    .id(InteractionRegion::RulesSearchInput.id());

    let total_count = state.editor.rules_filtered_count();
    // The pager denominator is the shared page axis: every page the filtered
    // list needs, plus the one slot an empty result still reads as 1 / 1.
    let total_pages = page_slots(total_count, rules_rows_per_page(state));
    // DUAL-11-08: the rendered band is the shared virtual window of the
    // filtered list — fixed-height rows, visible band + overscan, spacers for
    // the rest. The list length never enters the row count.
    let visible = visible_rule_items(state);
    let (top_spacer, bottom_spacer) = rules_window_spacers(state);
    let (first_shown, last_shown) = rules_window_range(state);
    let current_page = rules_window_page(state);

    let mut rules_list = column![].spacing(0.0);
    if total_count == 0 {
        rules_list = rules_list.push(empty_state(
            Icon::ListChecks,
            lang.tr("rules_empty").as_ref(),
            "",
        ));
    } else {
        if top_spacer > 0.0 {
            rules_list = rules_list.push(Space::new().height(Length::Fixed(top_spacer)));
        }
        for cache_index in &visible {
            let Some(item) = state.editor.rules_render_cache.get(*cache_index) else {
                continue;
            };
            let source_index = item.source_index;
            let Some(row_id) = state.editor.rule_list.row_id(source_index) else {
                continue;
            };
            let Some(entry) = state.editor.rule_list.draft.get(source_index) else {
                continue;
            };
            let is_enabled = entry.enabled;
            let bkind = semantic_badge_kind(&item.rule_type, item.badge);
            let display_type = display_rule_type(&item.rule_type);
            let payload = if item.payload.is_empty() {
                if item.rule_type.eq_ignore_ascii_case("MATCH") {
                    lang.tr("rule_match_all").to_string()
                } else {
                    "\u{2014}".to_string()
                }
            } else {
                item.payload.clone()
            };
            let detail = row_detail(
                item.source_ip,
                item.no_resolve,
                item.failure.as_ref(),
                &Lang(&state.shell.lang),
            );
            let hits = row_hits_copy(
                item.hit_count,
                is_enabled,
                item.is_shadowed,
                &Lang(&state.shell.lang),
            );
            // The band owns the row's rendered facts, so the toolkit's lazy
            // widget can keep the row it already built while the row itself
            // did not change.
            let band = RuleRowBand {
                row_id,
                enabled: is_enabled,
                width: rules_row_width(state),
                display_type,
                badge: match bkind {
                    BadgeKind::Accent => 0,
                    BadgeKind::Warning => 1,
                    _ => 2,
                },
                payload,
                detail,
                hits,
                target: item.target.clone(),
                can_move_up: source_index > 0,
                can_move_down: source_index + 1 < state.editor.rule_list.draft.len(),
                can_edit: item.failure.is_none() && !item.source_ip && !item.no_resolve,
                actions_enabled: state.editor.rule_list.interaction().is_idle(),
                actions_visible: state.editor.rules_row_focus == Some(row_id),
            };
            rules_list = rules_list.push(lazy(band, rule_row_element));
        }
        if bottom_spacer > 0.0 {
            rules_list = rules_list.push(Space::new().height(Length::Fixed(bottom_spacer)));
        }
    }

    let pager = row![
        row![
            theme::role_body_text(interpolate(
                &lang.tr("rule_rules_showing"),
                &[
                    ("start", &first_shown.to_string()),
                    ("end", &last_shown.to_string()),
                    ("total", &total_count.to_string()),
                ],
            ))
            .style(|t: &Theme| text::Style {
                color: Some(tokens(t).text_secondary)
            }),
            Space::new().width(theme::SP_SM),
            kbd_badge(format!("{}/{}", current_page + 1, total_pages)),
        ]
        .align_y(Alignment::Center),
        Space::new().width(Length::Fill),
        publish_truncation_note(state, lang),
        Space::new().width(theme::SP_MD),
        text_btn(
            "Prev".to_string(),
            style_ghost,
            (current_page > 0).then_some(Message::RulesPrevPage)
        ),
        Space::new().width(theme::SP_SM),
        text_btn(
            "Next".to_string(),
            style_ghost,
            (current_page + 1 < total_pages).then_some(Message::RulesNextPage)
        ),
    ]
    .align_y(Alignment::Center);

    // DUAL-11-08: the viewport itself is the scroll driver — its measured
    // offset and height are published back as `RulesListScrolled`, which is
    // the only thing the render window depends on.
    let window_scroller = modern_scrollable(rules_list)
        .id(Id::new(RULES_LIST_SCROLL_ID))
        .on_scroll(|viewport: Viewport| {
            let offset = viewport.absolute_offset();
            Message::RulesListScrolled {
                offset_px: offset.y,
                viewport_px: viewport.bounds().height,
            }
        })
        .height(Length::Fixed(
            state.editor.rules_viewport_px.max(RULE_ROW_HEIGHT_PX),
        ));

    let mut body = column![
        search_bar,
        Space::new().height(theme::SP_SM),
        pager,
        Space::new().height(theme::SP_SM),
        window_scroller,
    ]
    .spacing(theme::SP_SM);
    if !state.editor.rule_list.interaction().is_idle() {
        body = body
            .push(Space::new().height(theme::SP_MD))
            .push(rule_interaction_panel(state, lang));
    }
    body = body
        .push(Space::new().height(theme::SP_MD))
        .push(add_rule_form)
        .push(Space::new().height(theme::SP_MD))
        .push(subrules_panel(state, lang))
        .push(Space::new().height(theme::SP_MD))
        .push(rule_hit_card(state, lang));
    body.into()
}
