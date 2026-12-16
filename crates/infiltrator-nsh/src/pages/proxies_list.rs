//! The Proxies page's row rendering: the compact column and the
//! wrapping grid, one member line, and the per-row buttons. Every
//! press keeps the activation and revision of the rendered row; a newer
//! owner reusing the same proxy IDs never receives a queued old press.

use super::{
    InventoryFence, OpenDetail, Row, dispatch_inventory_intent, favorite_intent,
    group_expansion_intent, group_move_intent, node_probe_intent, selection_intent, toggled_detail,
};
use crate::store;
use lurker_core_contract::outbound::identity::OutboundId;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// Every rendered row as one list element: the compact column, or
/// a wrapping row of half-width members under full-width group
/// headers when the owner's published layout is the grid.
pub(super) fn row_list(
    rows: Memo<Vec<Row>>,
    grid: bool,
    expanded_detail: Signal<OpenDetail>,
) -> impl IntoElement {
    let list = if grid {
        view().flex_row().flex_wrap()
    } else {
        view().flex_col().gap_2()
    };
    list.child(each(
        move || rows.get(),
        |row: &Row| row.key(),
        move |row, _depth| {
            dynamic(move || match row.get() {
                Row::Group {
                    collection_id,
                    title,
                    current_line,
                    expanded,
                    can_move_up,
                    can_move_down,
                    preferences_available,
                    fence,
                } => {
                    let move_up_id = collection_id.clone();
                    let move_down_id = collection_id.clone();
                    let move_up_fence = fence.clone();
                    let move_down_fence = fence.clone();
                    let mut header = view()
                        .flex_col()
                        .gap_1()
                        .pt_3()
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    text(title)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || theme().foreground),
                                )
                                .child(
                                    when(
                                        move || can_move_up,
                                        move || {
                                            group_move_button(
                                                move_up_id.clone(),
                                                true,
                                                move_up_fence.clone(),
                                            )
                                        },
                                    )
                                    .otherwise(view),
                                )
                                .child(
                                    when(
                                        move || can_move_down,
                                        move || {
                                            group_move_button(
                                                move_down_id.clone(),
                                                false,
                                                move_down_fence.clone(),
                                            )
                                        },
                                    )
                                    .otherwise(view),
                                )
                                .child(group_toggle_button(
                                    collection_id,
                                    expanded,
                                    preferences_available,
                                    fence,
                                )),
                        )
                        .child(text(current_line).text_color(move || theme().muted_foreground));
                    if grid {
                        header = header.w_full();
                    }
                    header
                }
                Row::Notice { text: notice } => {
                    view().child(text(notice).text_color(move || theme().muted_foreground))
                }
                Row::Detail { label, detail, .. } => view()
                    .flex_col()
                    .gap_1()
                    .px_3()
                    .py_1()
                    .child(text(label).text_color(move || theme().foreground))
                    .child(text(detail).text_color(move || theme().muted_foreground)),
                Row::Member {
                    collection_id,
                    outbound_id,
                    label,
                    selected,
                    selectable,
                    favorite,
                    probeable,
                    detail_expanded,
                    preferences_available,
                    fence,
                } => {
                    let mut line = view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(member_row(MemberRowProps {
                            collection_id,
                            outbound_id: outbound_id.clone(),
                            label,
                            selected,
                            selectable,
                            fence: fence.clone(),
                        }))
                        .child(favorite_button(
                            outbound_id.clone(),
                            favorite,
                            preferences_available,
                            fence.clone(),
                        ))
                        .child(detail_toggle_button(
                            outbound_id.clone(),
                            detail_expanded,
                            expanded_detail,
                            fence.clone(),
                        ))
                        .child(
                            when(
                                move || probeable,
                                move || probe_button(outbound_id.clone(), fence.clone()),
                            )
                            .otherwise(view),
                        );
                    if grid {
                        line = line.w(relative(0.5));
                    }
                    line
                }
            })
        },
    ))
}

struct MemberRowProps {
    collection_id: OutboundId,
    outbound_id: OutboundId,
    label: String,
    selected: bool,
    selectable: bool,
    fence: InventoryFence,
}

fn member_row(props: MemberRowProps) -> impl IntoElement {
    let MemberRowProps {
        collection_id,
        outbound_id,
        label,
        selected,
        selectable,
        fence,
    } = props;
    button()
        .test_id(&format!(
            "proxies-select-{}-{}",
            collection_id.value(),
            outbound_id.value()
        ))
        .selected(selected)
        .disabled(!selectable)
        .on_press(move || {
            dispatch_inventory_intent(&fence, |snapshot| {
                selection_intent(snapshot, &fence, &collection_id, &outbound_id)
            });
        })
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || {
            if selected {
                theme().primary
            } else {
                theme().sidebar_accent
            }
        })
        .child(text(label).text_color(move || {
            if selected {
                theme().primary_foreground
            } else if !selectable {
                theme().muted_foreground
            } else {
                theme().foreground
            }
        }))
}

/// One group's expand/collapse toggle; its word states the move the
/// press makes from the rendered expansion.
fn group_toggle_button(
    group_id: OutboundId,
    expanded: bool,
    preferences_available: bool,
    fence: InventoryFence,
) -> impl IntoElement {
    let key = if expanded {
        "rules_collapse"
    } else {
        "rules_expand"
    };
    button()
        .disabled(!preferences_available)
        .on_press(move || {
            dispatch_inventory_intent(&fence, |snapshot| {
                group_expansion_intent(snapshot, &group_id)
            });
        })
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr(key)).text_color(move || theme().foreground))
}

/// One member's probe button, fenced to the inventory revision its
/// row rendered.
fn probe_button(outbound_id: OutboundId, fence: InventoryFence) -> impl IntoElement {
    button()
        .on_press(move || {
            dispatch_inventory_intent(&fence, |snapshot| {
                node_probe_intent(snapshot, &fence, &outbound_id)
            });
        })
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("runtime_delay_test_one"))
                .text_color(move || theme().foreground),
        )
}

/// One member's favourite pin; selected exactly while the owner's
/// snapshot lists the node as a favourite.
fn favorite_button(
    outbound_id: OutboundId,
    favorite: bool,
    preferences_available: bool,
    fence: InventoryFence,
) -> impl IntoElement {
    button()
        .selected(favorite)
        .disabled(!preferences_available)
        .on_press(move || {
            dispatch_inventory_intent(&fence, |snapshot| favorite_intent(snapshot, &outbound_id));
        })
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr("proxies_favorite")).text_color(move || theme().foreground))
}

/// One member's detail-lines toggle; its word states the move the
/// press makes from the rendered expansion, like the group toggle.
fn detail_toggle_button(
    outbound_id: OutboundId,
    expanded: bool,
    expanded_detail: Signal<OpenDetail>,
    fence: InventoryFence,
) -> impl IntoElement {
    let key = if expanded {
        "rules_collapse"
    } else {
        "rules_expand"
    };
    button()
        .selected(expanded)
        .on_press(move || {
            if !store::read(|snapshot| {
                snapshot.is_some_and(|snapshot| fence.current(snapshot).is_some())
            }) {
                return;
            }
            let current = expanded_detail.get_untracked();
            let current = current
                .as_ref()
                .filter(|(scope, _)| scope == fence.scope())
                .map(|(_, id)| id);
            expanded_detail
                .set(toggled_detail(current, &outbound_id).map(|id| (fence.scope().clone(), id)));
        })
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr(key)).text_color(move || theme().foreground))
}

/// One group header's one-step move button in the given direction.
fn group_move_button(group_id: OutboundId, up: bool, fence: InventoryFence) -> impl IntoElement {
    let glyph = if up { "\u{2191}" } else { "\u{2193}" };
    button()
        .on_press(move || {
            dispatch_inventory_intent(&fence, |snapshot| {
                group_move_intent(snapshot, &group_id, up)
            });
        })
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(glyph).text_color(move || theme().foreground))
}
