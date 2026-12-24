//! The Proxies page's row rendering: the compact column and the
//! wrapping grid, one member line, and the per-row buttons. Every
//! press keeps the activation and revision of the rendered row; a newer
//! owner reusing the same proxy IDs never receives a queued old press.

use super::fence::SelectionHold;
use super::group_order_review::GroupOrderReview;
use super::row_actions::{
    detail_toggle_button, favorite_button, focusable_details, focusable_favorite,
    group_move_button, group_toggle_button, probe_button,
};
use super::{Disclosure, InventoryFence, Row, dispatch_inventory_intent, selection_intent};
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::responsive_viewport::{ProxyGridForm, ViewportTier, proxy_node_columns};
use infiltrator_shared::country_flags::{node_flag_code, node_plate_label};
use lurker_core_contract::outbound::identity::OutboundId;
use lurker_core_contract::outbound::preferences::OutboundLayout;
use nsh_base::{button, theme};
use nsh_core::platform::Os;
use nsh_core::prelude::*;

/// Keep the keyed rows mounted while the grid changes tracks. The window
/// supplies the form; the grid's own measured width is already inside the
/// scroll viewport, gutters, and current sidebar.
pub(super) fn row_list(
    rows: Memo<Vec<Row>>,
    layout: Memo<Option<OutboundLayout>>,
    expanded_detail: Signal<Disclosure>,
    order_review: GroupOrderReview,
) -> impl IntoElement {
    let body_width = signal(0_u16);
    let columns = move || {
        let form = if layout.get() == Some(OutboundLayout::Grid) {
            ProxyGridForm::of_tier(ViewportTier::from_width(window().width.0))
        } else {
            ProxyGridForm::Stacked
        };
        proxy_node_columns(form, body_width.get())
    };
    let list = view()
        .test_id("proxies-rows")
        .w_full()
        .min_w(px(0.))
        .on_layout(move |bounds: &Bounds<Points>| {
            let width = bounds.size.width.0 as u16;
            if body_width.get_untracked() != width {
                body_width.set(width);
            }
        })
        .grid()
        .grid_cols(columns)
        .gap_2();
    list.child(each(
        move || rows.get(),
        |row: &Row| row.key(),
        move |row, _depth| {
            if let Row::Member {
                collection_id,
                outbound_id,
                ..
            } = row.get_untracked()
            {
                return member_entry(row, collection_id, outbound_id, expanded_detail)
                    .into_element();
            }
            dynamic(move || match row.get() {
                Row::Group {
                    collection_id,
                    title,
                    current_line,
                    move_up,
                    move_down,
                    preferences_available,
                    fence,
                    ..
                } => {
                    let mut actions = view().flex_row().flex_wrap().items_center().gap_2().child(
                        text(title)
                            .test_id(&format!("proxies-group-title-{}", collection_id.value()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().foreground),
                    );
                    for (up, revision) in [(true, move_up), (false, move_down)] {
                        if revision.is_some() {
                            actions = actions.child(group_move_button(
                                collection_id.clone(),
                                up,
                                order_review,
                            ));
                        }
                    }
                    // The toggle's word follows the owner's expansion as
                    // it is read back, so a keyed group keeps its place
                    // in the list and the keyboard focus with it.
                    let expansion = signal(false);
                    effect(move || {
                        expansion
                            .set(row.with(|row| matches!(row, Row::Group { expanded: true, .. })));
                    });
                    view()
                        .col_span_full()
                        .flex_col()
                        .gap_1()
                        .pt_3()
                        .child(actions.child(group_toggle_button(
                            collection_id,
                            move || expansion.get(),
                            preferences_available,
                            fence,
                        )))
                        .child(text(current_line).text_color(move || theme().muted_foreground))
                }
                Row::Notice { text: notice } => view()
                    .col_span_full()
                    .child(text(notice).text_color(move || theme().muted_foreground)),
                Row::Detail {
                    target,
                    index,
                    label,
                    detail,
                } => {
                    let fact = view()
                        .col_span_full()
                        .flex_col()
                        .gap_1()
                        .px_3()
                        .py_1()
                        .child(text(label).text_color(move || theme().foreground))
                        .child(text(detail).text_color(move || theme().muted_foreground));
                    if index == 0 {
                        let first = element_ref();
                        fact.element_ref(&first)
                            .on_layout(move |bounds: &Bounds<Points>| {
                                let mut open = expanded_detail.get_untracked();
                                if bounds.size.height.0 > 0.0 && open.take_reveal(&target) {
                                    expanded_detail.set(open);
                                    // Reveal the first fact, not the twelve-row block. Do
                                    // not focus it: Enter again must close the same button.
                                    first.reveal(
                                        RevealOptions::default()
                                            .vertical(ScrollAlignment::Nearest)
                                            .animated(false),
                                    );
                                }
                            })
                    } else {
                        fact
                    }
                }
                Row::Member { .. } => unreachable!("a key cannot change row kind"),
            })
        },
    ))
}

fn latency_tone(ms: Option<u32>) -> Tone {
    match ms {
        Some(0..=119) => Tone::Success,
        Some(120..=299) => Tone::Warning,
        Some(_) => Tone::Danger,
        None => Tone::Neutral,
    }
}

fn latency_label(ms: Option<u32>) -> String {
    ms.map_or_else(|| "—".to_owned(), |value| format!("{value} ms"))
}

fn member_entry(
    row: ReadSignal<Row>,
    collection_id: OutboundId,
    outbound_id: OutboundId,
    expanded_detail: Signal<Disclosure>,
) -> impl IntoElement {
    // GTK gives keyboard, pointer and accessible activation a press-down.
    // Keep the previous immutable targets on backends whose direct
    // activation can be Press-only, rather than guessing a missing stamp.
    let select = if os() == Os::Linux {
        focusable_select(row, collection_id.clone(), outbound_id.clone()).into_element()
    } else {
        dynamic(move || {
            let Row::Member {
                collection_id,
                outbound_id,
                name,
                protocol_chip,
                latency_ms,
                selected,
                selectable,
                fence,
                ..
            } = row.get()
            else {
                unreachable!("a key cannot change row kind");
            };
            member_row(MemberRowProps {
                collection_id,
                outbound_id,
                name,
                protocol_chip,
                latency_ms,
                selected,
                selectable,
                fence,
            })
        })
    };
    let favorite = if os() == Os::Linux {
        focusable_favorite(row, collection_id.clone(), outbound_id.clone()).into_element()
    } else {
        dynamic(move || {
            let Row::Member {
                outbound_id,
                favorite,
                preferences_revision,
                fence,
                ..
            } = row.get()
            else {
                unreachable!("a key cannot change row kind");
            };
            favorite_button(outbound_id, favorite, preferences_revision.is_some(), fence)
        })
    };
    let details = if os() == Os::Linux {
        focusable_details(
            row,
            collection_id.clone(),
            outbound_id.clone(),
            expanded_detail,
        )
        .into_element()
    } else {
        dynamic(move || {
            let Row::Member {
                collection_id,
                outbound_id,
                detail_expanded,
                fence,
                ..
            } = row.get()
            else {
                unreachable!("a key cannot change row kind");
            };
            detail_toggle_button(
                collection_id,
                outbound_id,
                detail_expanded,
                expanded_detail,
                fence,
            )
        })
    };
    let is_selected = move || row.with(|item| matches!(item, Row::Member { selected: true, .. }));
    view()
        .test_id(&format!(
            "proxies-member-{}-{}",
            collection_id.value(),
            outbound_id.value()
        ))
        .min_w(px(0.))
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || {
            if is_selected() {
                ui::tint(Tone::Accent)
            } else {
                theme().card
            }
        })
        .border_1()
        .border_color(move || {
            if is_selected() {
                ui::tone_border(Tone::Accent)
            } else {
                theme().border
            }
        })
        .child(select)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(favorite)
                .child(details)
                .child(dynamic(move || {
                    let Row::Member {
                        outbound_id,
                        probeable,
                        fence,
                        ..
                    } = row.get()
                    else {
                        unreachable!("a key cannot change row kind");
                    };
                    when(
                        move || probeable,
                        move || probe_button(outbound_id.clone(), fence.clone()),
                    )
                    .otherwise(view)
                })),
        )
}

/// The selection button survives the owner's fresh readback.
/// Its bindings change without remounting the keyboard stop.
fn focusable_select(
    row: ReadSignal<Row>,
    collection_id: OutboundId,
    outbound_id: OutboundId,
) -> impl IntoElement {
    let mounted = store::observed_host_scope();
    let rendered = computed(move || {
        let (owner, Some(scope)) = mounted.as_ref()? else {
            return None;
        };
        let (current_host, Some(current_scope)) = store::observed_host_scope()? else {
            return None;
        };
        if !owner.ptr_eq(&current_host) || scope != &current_scope {
            return None;
        }
        row.with(|row| match row {
            Row::Member {
                fence,
                selectable: true,
                ..
            } if fence.scope() == scope => Some(fence.clone()),
            _ => None,
        })
    });
    let held = signal(SelectionHold::default());
    effect(move || {
        let current = rendered.get();
        let mut old = held.get_untracked();
        if old.invalidate(current.as_ref()) {
            held.set(old);
        }
    });
    let selected = move || row.with(|item| matches!(item, Row::Member { selected: true, .. }));
    button()
        .test_id(&format!(
            "proxies-select-{}-{}",
            collection_id.value(),
            outbound_id.value()
        ))
        .selected(selected)
        .disabled(move || rendered.with(Option::is_none))
        .max_w(relative(1.0))
        .on_press_down(move || held.set(SelectionHold::begin(rendered.get_untracked())))
        .on_press(move || {
            let began = held.get_untracked();
            held.set(SelectionHold::default());
            let Some(fence) = began.release(rendered.get_untracked().as_ref()) else {
                return;
            };
            dispatch_inventory_intent(&fence, |snapshot| {
                selection_intent(snapshot, &fence, &collection_id, &outbound_id)
            });
        })
        .px_1()
        .py_1()
        .rounded(|| theme().radius)
        .focus_visible(|style| style.ring(px(2.)).ring_color(|| theme().ring))
        .child(
            view()
                .flex_col()
                .w_full()
                .gap(px(6.0))
                .min_w(px(0.))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .min_w(px(0.))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .flex_1()
                                .min_w(px(0.))
                                .child(dynamic(move || {
                                    let name = row.with(|r| match r {
                                        Row::Member { name, .. } => name.clone(),
                                        _ => unreachable!("a key cannot change row kind"),
                                    });
                                    ui_widgets::flag_plate(
                                        node_flag_code(&name),
                                        node_plate_label(&name),
                                        22.0,
                                    )
                                }))
                                .child(
                                    text(move || {
                                        row.with(|row| match row {
                                            Row::Member { name, .. } => name.clone(),
                                            _ => unreachable!("a key cannot change row kind"),
                                        })
                                    })
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_size(ui::role_size(TextRole::Caption))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || {
                                        if selected() {
                                            ui::tone_ink(Tone::Accent)
                                        } else if rendered.with(Option::is_none) {
                                            theme().muted_foreground
                                        } else {
                                            theme().foreground
                                        }
                                    }),
                                ),
                        )
                        .child(
                            when(selected, || {
                                view()
                                    .min_w(move || ui::scaled_pt(18.0))
                                    .min_h(move || ui::scaled_pt(18.0))
                                    .px(px(2.0))
                                    .rounded(px(999.0))
                                    .items_center()
                                    .justify_center()
                                    .bg(|| theme().primary)
                                    .child(
                                        text("✓")
                                            .text_size(ui::role_size(TextRole::Micro))
                                            .text_color(|| theme().primary_foreground)
                                            .font_weight(FontWeight::SEMIBOLD),
                                    )
                            })
                            .otherwise(view),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .min_w(px(0.))
                        .child(
                            text(move || {
                                row.with(|r| match r {
                                    Row::Member { protocol_chip, .. } => protocol_chip.clone(),
                                    _ => unreachable!("a key cannot change row kind"),
                                })
                            })
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_size(ui::role_size(TextRole::Micro))
                            .text_color(|| theme().muted_foreground),
                        )
                        .child(
                            text(move || {
                                let ms = row.with(|r| match r {
                                    Row::Member { latency_ms, .. } => *latency_ms,
                                    _ => unreachable!("a key cannot change row kind"),
                                });
                                latency_label(ms)
                            })
                            .text_size(ui::role_size(TextRole::Micro))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                let ms = row.with(|r| match r {
                                    Row::Member { latency_ms, .. } => *latency_ms,
                                    _ => unreachable!("a key cannot change row kind"),
                                });
                                if ms.is_none() {
                                    theme().muted_foreground
                                } else {
                                    ui::tone_ink(latency_tone(ms))
                                }
                            }),
                        ),
                ),
        )
}

struct MemberRowProps {
    collection_id: OutboundId,
    outbound_id: OutboundId,
    name: String,
    protocol_chip: String,
    latency_ms: Option<u32>,
    selected: bool,
    selectable: bool,
    fence: InventoryFence,
}

fn member_row(props: MemberRowProps) -> impl IntoElement {
    let MemberRowProps {
        collection_id,
        outbound_id,
        name,
        protocol_chip,
        latency_ms,
        selected,
        selectable,
        fence,
    } = props;
    let delay_text = latency_label(latency_ms);
    let delay_tone = latency_tone(latency_ms);
    button()
        .test_id(&format!(
            "proxies-select-{}-{}",
            collection_id.value(),
            outbound_id.value()
        ))
        .selected(selected)
        .disabled(!selectable)
        .max_w(relative(1.0))
        .on_press(move || {
            dispatch_inventory_intent(&fence, |snapshot| {
                selection_intent(snapshot, &fence, &collection_id, &outbound_id)
            });
        })
        .px_1()
        .py_1()
        .rounded(move || theme().radius)
        .child(
            view()
                .flex_col()
                .w_full()
                .gap(px(6.0))
                .min_w(px(0.))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .min_w(px(0.))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .flex_1()
                                .min_w(px(0.))
                                .child(ui_widgets::flag_plate(
                                    node_flag_code(&name),
                                    node_plate_label(&name),
                                    22.0,
                                ))
                                .child(
                                    text(name)
                                        .flex_1()
                                        .min_w(px(0.))
                                        .truncate()
                                        .text_size(ui::role_size(TextRole::Caption))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || {
                                            if selected {
                                                ui::tone_ink(Tone::Accent)
                                            } else if !selectable {
                                                theme().muted_foreground
                                            } else {
                                                theme().foreground
                                            }
                                        }),
                                ),
                        )
                        .child(
                            when(selected, || {
                                view()
                                    .min_w(move || ui::scaled_pt(18.0))
                                    .min_h(move || ui::scaled_pt(18.0))
                                    .px(px(2.0))
                                    .rounded(px(999.0))
                                    .items_center()
                                    .justify_center()
                                    .bg(|| theme().primary)
                                    .child(
                                        text("✓")
                                            .text_size(ui::role_size(TextRole::Micro))
                                            .text_color(|| theme().primary_foreground)
                                            .font_weight(FontWeight::SEMIBOLD),
                                    )
                            })
                            .otherwise(view),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .min_w(px(0.))
                        .child(
                            text(protocol_chip)
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .text_size(ui::role_size(TextRole::Micro))
                                .text_color(|| theme().muted_foreground),
                        )
                        .child(
                            text(delay_text)
                                .tabular_nums()
                                .text_size(ui::role_size(TextRole::Micro))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    if latency_ms.is_none() {
                                        theme().muted_foreground
                                    } else {
                                        ui::tone_ink(delay_tone)
                                    }
                                }),
                        ),
                ),
        )
}
