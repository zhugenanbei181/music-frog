//! Multi-Profile Aggregator Modal Dialog (DUAL-08).
//!
//! The modal edits the shared `AggregationDraft` (source selection, target
//! name, cleaning switches, rename rules, custom groups), asks the shared
//! application for the real aggregation preview, and renders the returned
//! `AggregationReport`: the dedup counters, the ISO region clusters, the
//! synthesized group cascade, and the generated YAML structure. It never
//! clusters, deduplicates, or renders fabricated placeholders.

use infiltrator_presentation::aggregation_preview_projection::{
    aggregation_counters, aggregation_custom_group_row, aggregation_groups, aggregation_regions,
    aggregation_template_row, aggregation_yaml_preview,
};

use crate::state::AppState;
use crate::types::message::aggregator_action::AggregatorAction;
use crate::types::message::bus::Message;
use crate::view::checkbox::check_box;
use crate::view::component_forms::{form_input_style, style_accent, style_ghost};
use crate::view::components::{BadgeKind, badge, icon_button, modern_scrollable};
use crate::view::svg_icons::Icon;
use crate::view::theme::tokens;
use crate::view::{svg_icons, theme};
use crate::view_root::interaction_regions::InteractionRegion;
use iced::advanced::widget::Id;
use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, Theme, border};
use infiltrator_contract::aggregator::{
    AggregationCustomGroup, AggregationReport, AggregationTemplate,
};
use infiltrator_shared::i18n_interpolator::interpolate;
use infiltrator_shared::locales::{Lang, Localizer};

/// The scrollable the wizard's body scrolls in, so the capture can bring the
/// preview report into view.
pub(crate) const AGGREGATOR_SCROLL_ID: &str = "aggregator-scroll";

pub fn aggregator_modal<'a>(state: &'a AppState) -> Element<'a, Message> {
    let lang = Lang(&state.shell.lang);

    let title_row = row![
        svg_icons::icon_themed(Icon::LayoutGrid, 18.0, |t: &Theme| tokens(t).accent),
        Space::new().width(theme::SP_SM),
        theme::role_body_text(lang.tr("aggregator_title").to_string()).style(|t: &Theme| {
            text::Style {
                color: Some(tokens(t).text_primary),
            }
        }),
        Space::new().width(Length::Fill),
        icon_button(Icon::X, 14.0, Message::Aggregator(AggregatorAction::Close),),
    ]
    .align_y(Alignment::Center);

    let subtitle =
        theme::role_body_text(lang.tr("aggregator_desc").to_string()).style(|t: &Theme| {
            text::Style {
                color: Some(tokens(t).text_secondary),
            }
        });

    let name_input = labeled_field(
        lang.tr("aggregator_name_placeholder").as_ref(),
        text_input("Aggregated-Profiles", &state.profile.aggregator_name_input)
            .on_input(|value| Message::Aggregator(AggregatorAction::UpdateName(value)))
            .padding([6, 10])
            .width(Length::Fill)
            .style(form_input_style),
    );

    let options = column![
        toggle_row(
            &lang,
            "aggregator_dedup",
            state.profile.aggregator_deduplicate,
            Message::Aggregator(AggregatorAction::ToggleDeduplicate),
        ),
        toggle_row(
            &lang,
            "aggregator_geo_cluster",
            state.profile.aggregator_geo_cluster,
            Message::Aggregator(AggregatorAction::ToggleGeoCluster),
        ),
        toggle_row(
            &lang,
            "aggregator_generate_groups",
            state.profile.aggregator_generate_groups,
            Message::Aggregator(AggregatorAction::ToggleGenerateGroups),
        ),
        toggle_row(
            &lang,
            "aggregator_remove_emojis",
            state.profile.aggregator_remove_emojis,
            Message::Aggregator(AggregatorAction::ToggleRemoveEmojis),
        ),
        toggle_row(
            &lang,
            "aggregator_availability_precheck",
            state.profile.aggregator_availability_precheck,
            Message::Aggregator(AggregatorAction::ToggleAvailabilityPrecheck),
        ),
        toggle_row(
            &lang,
            "aggregator_activate_after_create",
            state.profile.aggregator_activate_after_create,
            Message::Aggregator(AggregatorAction::ToggleActivateAfterCreate),
        ),
    ]
    .spacing(theme::SP_XS);

    let rename_input = labeled_field(
        lang.tr("aggregator_renames_label").as_ref(),
        text_input(
            lang.tr("aggregator_renames_ph").as_ref(),
            &state.profile.aggregator_renames,
        )
        .on_input(|value| Message::Aggregator(AggregatorAction::UpdateRenames(value)))
        .padding([6, 10])
        .width(Length::Fill)
        .style(form_input_style),
    );

    let custom_group_editor = column![
        labeled_field(
            lang.tr("aggregator_custom_group_label").as_ref(),
            column![
                text_input(
                    lang.tr("aggregator_custom_name_ph").as_ref(),
                    &state.profile.aggregator_custom_name,
                )
                .on_input(|value| {
                    Message::Aggregator(AggregatorAction::UpdateCustomGroupName(value))
                })
                .padding([6, 10])
                .width(Length::Fill)
                .style(form_input_style),
                Space::new().height(theme::SP_XS),
                text_input(
                    lang.tr("aggregator_custom_keywords_ph").as_ref(),
                    &state.profile.aggregator_custom_keywords,
                )
                .on_input(|value| {
                    Message::Aggregator(AggregatorAction::UpdateCustomGroupKeywords(value))
                })
                .padding([6, 10])
                .width(Length::Fill)
                .style(form_input_style),
            ]
            .spacing(0),
        ),
        button(theme::role_body_text(
            lang.tr("aggregator_custom_add").to_string()
        ),)
        .padding([6, 14])
        .style(style_ghost)
        .on_press(Message::Aggregator(AggregatorAction::AddCustomGroup)),
    ]
    .spacing(theme::SP_XS);

    let custom_group_rows = custom_group_list(&state.profile.aggregator_custom_groups, &lang);

    let mut profiles_list = column![].spacing(theme::SP_XS);
    for prof in &state.profile.profiles {
        let is_selected = state
            .profile
            .aggregator_selected_profiles
            .contains(&prof.name);
        let prof_name = prof.name.clone();

        // The selection control is the toolkit's own check box: the box and
        // its label are the click target, so the source badge beside them is
        // no longer a button of its own.
        let selection = check_box(is_selected, prof.name.clone(), move |_| {
            Message::Aggregator(AggregatorAction::ToggleProfileSelection(prof_name.clone()))
        });

        let item_row = container(
            row![
                selection,
                Space::new().width(theme::SP_SM),
                Space::new().width(Length::Fill),
                badge(
                    if prof.subscription_url.is_some() {
                        "Subscription"
                    } else {
                        "Local"
                    },
                    BadgeKind::Neutral,
                ),
            ]
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(move |t: &Theme| {
            let tk = tokens(t);
            container::Style {
                background: if is_selected {
                    Some(tk.accent_soft.into())
                } else {
                    None
                },
                border: Border {
                    radius: border::Radius::from(theme::R_CONTROL),
                    width: theme::HAIRLINE,
                    color: if is_selected {
                        Color {
                            a: 0.30,
                            ..tk.accent
                        }
                    } else {
                        Color::TRANSPARENT
                    },
                },
                ..Default::default()
            }
        });

        profiles_list = profiles_list.push(item_row);
    }

    let selected_count = interpolate(
        &lang.tr("aggregator_selected_count"),
        &[(
            "count",
            state
                .profile
                .aggregator_selected_profiles
                .len()
                .to_string()
                .as_str(),
        )],
    );
    let selected_line = theme::role_body_text(selected_count).style(|t: &Theme| text::Style {
        color: Some(tokens(t).text_secondary),
    });

    let preview_section: Element<'_, Message> = match &state.profile.aggregator_report {
        Some(report) => container(preview_section(report, &lang))
            .id(InteractionRegion::AggregatorPreview.id())
            .into(),
        None => container(
            theme::role_body_text(lang.tr("aggregator_preview_hint").to_string()).style(
                |t: &Theme| text::Style {
                    color: Some(tokens(t).text_tertiary),
                },
            ),
        )
        .padding([8, 12])
        .into(),
    };
    let template_section = template_section(state, &lang);

    let actions = row![
        button(theme::role_body_text(lang.tr("btn_cancel").to_string()))
            .padding([6, 14])
            .style(style_ghost)
            .on_press(Message::Aggregator(AggregatorAction::Close)),
        Space::new().width(theme::SP_SM),
        button(
            row![
                svg_icons::icon_themed(Icon::ListChecks, 12.0, |t: &Theme| tokens(t).accent),
                Space::new().width(theme::SP_XS),
                theme::role_body_text(lang.tr("aggregator_btn_preview").to_string()),
            ]
            .align_y(Alignment::Center)
        )
        .padding([6, 14])
        .style(style_ghost)
        .on_press(Message::Aggregator(AggregatorAction::Preview)),
        Space::new().width(theme::SP_SM),
        button(
            row![
                svg_icons::icon_themed(Icon::RefreshCw, 12.0, |t: &Theme| tokens(t).on_accent),
                Space::new().width(theme::SP_XS),
                theme::role_body_text(lang.tr("aggregator_btn_save").to_string()),
            ]
            .align_y(Alignment::Center)
        )
        .padding([6, 16])
        .style(style_accent)
        .on_press(Message::Aggregator(AggregatorAction::Create)),
    ]
    .align_y(Alignment::Center);

    // The wizard grew with DUAL-08-07/10/11/13; the card body scrolls inside
    // the viewport instead of overflowing it.
    let body_height = (state.shell.viewport.height_px * 0.78).max(240.0);
    let scroll_height = (body_height - 52.0).max(180.0);
    let modal_card = container(
        column![
            modern_scrollable(
                column![
                    title_row,
                    subtitle,
                    Space::new().height(theme::SP_SM),
                    name_input,
                    Space::new().height(theme::SP_XS),
                    options,
                    Space::new().height(theme::SP_XS),
                    rename_input,
                    custom_group_editor,
                    custom_group_rows,
                    Space::new().height(theme::SP_XS),
                    container(modern_scrollable(profiles_list).height(Length::Fixed(140.0)))
                        .padding(6)
                        .style(|t: &Theme| {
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
                        }),
                    selected_line,
                    Space::new().height(theme::SP_XS),
                    preview_section,
                    Space::new().height(theme::SP_SM),
                    template_section,
                ]
                .spacing(theme::SP_SM),
            )
            .id(Id::new(AGGREGATOR_SCROLL_ID))
            .height(Length::Fixed(scroll_height)),
            Space::new().height(theme::SP_SM),
            row![Space::new().width(Length::Fill), actions],
        ]
        .spacing(0),
    )
    .padding([20, 24])
    .width(state.shell.viewport.clamped_modal_width(600.0))
    .style(|t: &Theme| {
        let tk = tokens(t);
        container::Style {
            background: Some(tk.card_bg.into()),
            border: Border {
                // The centered modal follows the contract's modal rung.
                radius: border::Radius::from(theme::R_MODAL),
                width: theme::HAIRLINE,
                color: tk.card_border,
            },
            shadow: tk.floating_shadow,
            ..Default::default()
        }
    });

    container(modal_card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(|_t: &Theme| container::Style {
            background: Some(
                Color {
                    a: 0.50,
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                }
                .into(),
            ),
            ..Default::default()
        })
        .into()
}

/// One labelled input row.
fn labeled_field<'a>(label: &str, field: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        theme::role_body_text(label.to_string()).style(|t: &Theme| text::Style {
            color: Some(tokens(t).text_primary),
        }),
        Space::new().height(2),
        field.into(),
    ]
    .spacing(0)
    .into()
}

/// One cleaning/topology switch rendered as the toolkit's own check box.
///
/// The click target is the box plus its label: the toolkit's control owns the
/// hit area, so the row around it is no longer a button.
fn toggle_row<'a>(
    lang: &Lang<'_>,
    key: &str,
    checked: bool,
    message: Message,
) -> Element<'a, Message> {
    check_box(checked, lang.tr(key).to_string(), move |_| message.clone())
}

/// DUAL-08-10: the appended custom groups with their remove action.
fn custom_group_list<'a>(
    groups: &'a [AggregationCustomGroup],
    lang: &Lang<'_>,
) -> Element<'a, Message> {
    if groups.is_empty() {
        return theme::role_body_text(lang.tr("aggregator_custom_empty").to_string())
            .style(|t: &Theme| text::Style {
                color: Some(tokens(t).text_tertiary),
            })
            .into();
    }
    let mut rows = column![].spacing(theme::SP_XS);
    for (index, group) in groups.iter().enumerate() {
        let keywords = aggregation_custom_group_row(group, &Lang(lang.0));
        rows = rows.push(
            row![
                badge(group.name.clone(), BadgeKind::Accent),
                Space::new().width(theme::SP_SM),
                theme::role_body_text(keywords).style(|t: &Theme| text::Style {
                    color: Some(tokens(t).text_secondary),
                }),
                Space::new().width(Length::Fill),
                button(theme::role_body_text(
                    lang.tr("aggregator_custom_remove").to_string()
                ))
                .padding([2, 8])
                .style(style_ghost)
                .on_press(Message::Aggregator(
                    AggregatorAction::RemoveCustomGroup(index,)
                )),
            ]
            .align_y(Alignment::Center),
        );
    }
    rows.into()
}

/// The real preview: counters, region clusters, the group cascade and the
/// generated YAML structure (DUAL-08-11).
fn preview_section<'a>(report: &'a AggregationReport, lang: &Lang<'_>) -> Element<'a, Message> {
    let mut body = column![
        theme::role_body_text(lang.tr("aggregator_preview_title").to_string()),
        theme::role_body_text(aggregation_counters(Some(report), &Lang(lang.0))),
        theme::role_body_text(aggregation_regions(Some(report), &Lang(lang.0))),
        theme::role_body_text(aggregation_groups(Some(report), &Lang(lang.0))),
    ]
    .spacing(theme::SP_XS);
    if !report.invalid_node_samples.is_empty() {
        body = body.push(theme::role_body_text(
            report.invalid_node_samples.join("\n"),
        ));
    }
    body = body.push(container(
        modern_scrollable(theme::role_body_text(aggregation_yaml_preview(
            Some(report),
            &Lang(lang.0),
        )))
        .height(Length::Fixed(160.0)),
    ));
    container(modern_scrollable(body).height(Length::Fixed(320.0)))
        .padding(8)
        .style(|t: &Theme| {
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
        })
        .into()
}

/// DUAL-08-13/08-07: the persisted template library with reuse, re-aggregate
/// and delete actions.
fn template_section<'a>(state: &'a AppState, lang: &Lang<'_>) -> Element<'a, Message> {
    let mut section = column![
        theme::role_body_text(lang.tr("aggregator_template_title").to_string()).style(
            |t: &Theme| text::Style {
                color: Some(tokens(t).text_primary),
            }
        ),
        row![
            text_input(
                lang.tr("aggregator_template_name_ph").as_ref(),
                &state.profile.aggregator_template_name,
            )
            .on_input(|value| { Message::Aggregator(AggregatorAction::UpdateTemplateName(value)) })
            .padding([6, 10])
            .width(Length::Fill)
            .style(form_input_style),
            Space::new().width(theme::SP_XS),
            button(theme::role_body_text(
                lang.tr("aggregator_template_save").to_string()
            ),)
            .padding([6, 12])
            .style(style_ghost)
            .on_press(Message::Aggregator(AggregatorAction::SaveTemplate)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(theme::SP_XS);

    if state.profile.aggregator_templates.is_empty() {
        section = section.push(
            theme::role_body_text(lang.tr("aggregator_template_empty").to_string()).style(
                |t: &Theme| text::Style {
                    color: Some(tokens(t).text_tertiary),
                },
            ),
        );
        return section.into();
    }

    let mut rows = column![].spacing(theme::SP_XS);
    for template in &state.profile.aggregator_templates {
        rows = rows.push(template_row(template, lang));
    }
    section.push(rows).into()
}

fn template_row<'a>(template: &'a AggregationTemplate, lang: &Lang<'_>) -> Element<'a, Message> {
    let name = template.name.clone();
    row![
        badge(template.name.clone(), BadgeKind::Neutral),
        Space::new().width(theme::SP_SM),
        theme::role_body_text(aggregation_template_row(template, &Lang(lang.0))).style(
            |t: &Theme| text::Style {
                color: Some(tokens(t).text_tertiary),
            }
        ),
        Space::new().width(Length::Fill),
        button(theme::role_body_text(
            lang.tr("aggregator_template_use").to_string()
        ))
        .padding([2, 8])
        .style(style_ghost)
        .on_press(Message::Aggregator(AggregatorAction::ApplyTemplate(
            name.clone(),
        ))),
        Space::new().width(theme::SP_XS),
        button(theme::role_body_text(
            lang.tr("aggregator_template_reaggregate").to_string()
        ))
        .padding([2, 8])
        .style(style_ghost)
        .on_press(Message::Aggregator(AggregatorAction::ReAggregate(
            name.clone(),
        ))),
        Space::new().width(theme::SP_XS),
        button(theme::role_body_text(
            lang.tr("aggregator_template_delete").to_string()
        ))
        .padding([2, 8])
        .style(style_ghost)
        .on_press(Message::Aggregator(AggregatorAction::DeleteTemplate(name,))),
    ]
    .align_y(Alignment::Center)
    .into()
}
