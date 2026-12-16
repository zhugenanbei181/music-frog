//! The Proxies page's row rendering: the compact column and the
//! wrapping grid, one member line, and the per-row buttons. Every
//! press fences its intent through the parent page's typed intent
//! constructors over the snapshot it re-reads; nothing here holds a
//! second copy of any fact.

use super::{
    Row, dispatch_intent, favorite_intent, group_expansion_intent, group_move_intent,
    node_probe_intent, selection_intent, toggled_detail,
};
use crate::store;
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// Every rendered row as one list element: the compact column, or
/// a wrapping row of half-width members under full-width group
/// headers when the owner's published layout is the grid.
pub(super) fn row_list(
    rows: Memo<Vec<Row>>,
    grid: bool,
    expanded_detail: Signal<Option<OutboundId>>,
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
                } => {
                    let move_up_id = collection_id.clone();
                    let move_down_id = collection_id.clone();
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
                                        move || group_move_button(move_up_id.clone(), true),
                                    )
                                    .otherwise(view),
                                )
                                .child(
                                    when(
                                        move || can_move_down,
                                        move || group_move_button(move_down_id.clone(), false),
                                    )
                                    .otherwise(view),
                                )
                                .child(group_toggle_button(collection_id, expanded)),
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
                    revision,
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
                            revision,
                        }))
                        .child(favorite_button(outbound_id.clone(), favorite))
                        .child(detail_toggle_button(
                            outbound_id.clone(),
                            detail_expanded,
                            expanded_detail,
                        ))
                        .child(
                            when(
                                move || probeable,
                                move || probe_button(outbound_id.clone(), revision),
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
    revision: SnapshotRevision,
}

fn member_row(props: MemberRowProps) -> impl IntoElement {
    let MemberRowProps {
        collection_id,
        outbound_id,
        label,
        selected,
        selectable,
        revision,
    } = props;
    let mut row = button()
        .selected(selected)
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
            } else {
                theme().foreground
            }
        }));
    if selectable {
        row = row.on_press(move || {
            let Some(intent) = selection_intent(revision, &collection_id, &outbound_id) else {
                return;
            };
            spawn(async move {
                if let Err(error) = store::dispatch(intent).await {
                    log::warn!("nsh proxies: dispatch failed: {error}");
                }
            });
        });
    }
    row
}

/// One group's expand/collapse toggle; its word states the move the
/// press makes from the rendered expansion.
fn group_toggle_button(group_id: OutboundId, expanded: bool) -> impl IntoElement {
    let key = if expanded {
        "rules_collapse"
    } else {
        "rules_expand"
    };
    button()
        .on_press(move || {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot
                .as_ref()
                .and_then(|snapshot| group_expansion_intent(snapshot, &group_id))
            else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr(key)).text_color(move || theme().foreground))
}

/// One member's probe button, fenced to the inventory revision its
/// row rendered.
fn probe_button(outbound_id: OutboundId, revision: SnapshotRevision) -> impl IntoElement {
    button()
        .on_press(move || {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot
                .as_ref()
                .and_then(|snapshot| node_probe_intent(snapshot, revision, &outbound_id))
            else {
                return;
            };
            dispatch_intent(intent);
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
fn favorite_button(outbound_id: OutboundId, favorite: bool) -> impl IntoElement {
    button()
        .selected(favorite)
        .on_press(move || {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot
                .as_ref()
                .and_then(|snapshot| favorite_intent(snapshot, &outbound_id))
            else {
                return;
            };
            dispatch_intent(intent);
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
    expanded_detail: Signal<Option<OutboundId>>,
) -> impl IntoElement {
    let key = if expanded {
        "rules_collapse"
    } else {
        "rules_expand"
    };
    button()
        .selected(expanded)
        .on_press(move || {
            let current = expanded_detail.get();
            expanded_detail.set(toggled_detail(current.as_ref(), &outbound_id));
        })
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr(key)).text_color(move || theme().foreground))
}

/// One group header's one-step move button in the given direction.
fn group_move_button(group_id: OutboundId, up: bool) -> impl IntoElement {
    let glyph = if up { "\u{2191}" } else { "\u{2193}" };
    button()
        .on_press(move || {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot
                .as_ref()
                .and_then(|snapshot| group_move_intent(snapshot, &group_id, up))
            else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(glyph).text_color(move || theme().foreground))
}
