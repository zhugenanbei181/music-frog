//! Action micro-pills for proxy group headers and member cards.
//! Every press remains fenced to the rendered activation and revision.

use super::fence::{FavoriteFence, SelectionHold};
use super::group_order_review::GroupOrderReview;
use super::{
    DetailTarget, Disclosure, InventoryFence, Row, dispatch_intent, dispatch_inventory_intent,
    favorite_intent, group_expansion_intent, node_probe_intent,
};
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use lurker_core_contract::outbound::identity::OutboundId;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// One group's expand/collapse toggle; its word states the move the
/// press makes from the rendered expansion.
pub(super) fn group_toggle_button(
    group_id: OutboundId,
    expanded: impl Fn() -> bool + Copy + 'static,
    preferences_available: bool,
    fence: InventoryFence,
) -> impl IntoElement {
    let ink = move || {
        if expanded() {
            ui::tone_ink(Tone::Accent)
        } else {
            theme().muted_foreground
        }
    };
    button()
        .test_id(&format!("proxies-group-toggle-{}", group_id.value()))
        .disabled(!preferences_available)
        .on_press(move || {
            dispatch_inventory_intent(&fence, |snapshot| {
                group_expansion_intent(snapshot, &group_id)
            });
        })
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || {
            if expanded() {
                ui::tint(Tone::Accent)
            } else {
                theme().background
            }
        })
        .border_1()
        .border_color(move || {
            if expanded() {
                ui::tone_border(Tone::Accent)
            } else {
                theme().border
            }
        })
        .child(ui_widgets::action_label(
            IconSemantic::Expand,
            TextRole::Micro,
            ink,
            move || {
                store::tr(if expanded() {
                    "rules_collapse"
                } else {
                    "rules_expand"
                })
            },
        ))
}

/// One member's probe button, fenced to the inventory revision its
/// row rendered.
pub(super) fn probe_button(outbound_id: OutboundId, fence: InventoryFence) -> impl IntoElement {
    button()
        .on_press(move || {
            dispatch_inventory_intent(&fence, |snapshot| {
                node_probe_intent(snapshot, &fence, &outbound_id)
            });
        })
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(|| theme().background)
        .border_1()
        .border_color(|| theme().border)
        .child(ui_widgets::action_label(
            IconSemantic::Zap,
            TextRole::Micro,
            || theme().muted_foreground,
            || store::tr("runtime_delay_test_one"),
        ))
}

/// Keep the GTK favorite button on the keyed member while a confirmed
/// favorite moves it to a different grid/list position. Never move focus.
pub(super) fn focusable_favorite(
    row: ReadSignal<Row>,
    collection_id: OutboundId,
    outbound_id: OutboundId,
) -> impl IntoElement {
    let mounted = store::observed_host_scope();
    let rendered = computed(move || {
        let (owner, Some(scope)) = mounted.as_ref()? else {
            return None;
        };
        let (live_host, Some(live_scope)) = store::observed_host_scope()? else {
            return None;
        };
        if !owner.ptr_eq(&live_host) || scope != &live_scope {
            return None;
        }
        row.with(|row| match row {
            Row::Member {
                favorite,
                preferences_revision: Some(revision),
                fence,
                ..
            } if fence.scope() == scope => {
                Some(FavoriteFence::rendered(fence, *revision, *favorite))
            }
            _ => None,
        })
    });
    let held = signal(None::<FavoriteFence>);
    effect(move || {
        let current = rendered.get();
        if held.with_untracked(|pressed| pressed.is_some() && pressed != &current) {
            held.set(None);
        }
    });
    button()
        .selected(move || row.with(|item| matches!(item, Row::Member { favorite: true, .. })))
        .disabled(move || rendered.with(Option::is_none))
        .on_press_down(move || held.set(rendered.get_untracked()))
        .on_press(move || {
            let began = held.get_untracked();
            held.set(None);
            let Some(fence) =
                began.and_then(|down| down.release(rendered.get_untracked().as_ref()))
            else {
                return;
            };
            if let Some(intent) =
                store::read(|snapshot| fence.intent(snapshot?, &collection_id, &outbound_id))
            {
                dispatch_intent(intent);
            }
        })
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || {
            if row.with(|item| matches!(item, Row::Member { favorite: true, .. })) {
                ui::tint(Tone::Warning)
            } else {
                theme().background
            }
        })
        .border_1()
        .border_color(move || {
            if row.with(|item| matches!(item, Row::Member { favorite: true, .. })) {
                ui::tone_border(Tone::Warning)
            } else {
                theme().border
            }
        })
        .focus_visible(|style| style.ring(px(2.)).ring_color(|| theme().ring))
        .child(ui_widgets::action_label(
            IconSemantic::Pin,
            TextRole::Micro,
            move || {
                if row.with(|item| matches!(item, Row::Member { favorite: true, .. })) {
                    ui::tone_ink(Tone::Warning)
                } else {
                    theme().muted_foreground
                }
            },
            || store::tr("proxies_favorite"),
        ))
}

/// One member's favourite pin; selected exactly while the owner's
/// snapshot lists the node as a favourite.
pub(super) fn favorite_button(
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
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || {
            if favorite {
                ui::tint(Tone::Warning)
            } else {
                theme().background
            }
        })
        .border_1()
        .border_color(move || {
            if favorite {
                ui::tone_border(Tone::Warning)
            } else {
                theme().border
            }
        })
        .child(ui_widgets::action_label(
            IconSemantic::Pin,
            TextRole::Micro,
            move || {
                if favorite {
                    ui::tone_ink(Tone::Warning)
                } else {
                    theme().muted_foreground
                }
            },
            move || store::tr("proxies_favorite"),
        ))
}

/// A GTK disclosure is part of the retained member, not part of the
/// recreated detail contents. Never request focus as those contents change.
pub(super) fn focusable_details(
    row: ReadSignal<Row>,
    collection_id: OutboundId,
    outbound_id: OutboundId,
    expanded_detail: Signal<Disclosure>,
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
            Row::Member { fence, .. } if fence.scope() == scope => Some(fence.clone()),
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
    let expanded = move || {
        row.with(|item| {
            matches!(
                item,
                Row::Member {
                    detail_expanded: true,
                    ..
                }
            )
        })
    };
    button()
        .test_id(&format!(
            "proxies-detail-toggle-{}-{}",
            collection_id.value(),
            outbound_id.value()
        ))
        .selected(expanded)
        .expanded(move || Some(expanded()))
        .disabled(move || rendered.with(Option::is_none))
        .on_press_down(move || held.set(SelectionHold::begin(rendered.get_untracked())))
        .on_press(move || {
            let began = held.get_untracked();
            held.set(SelectionHold::default());
            if let Some(fence) = began.release(rendered.get_untracked().as_ref()) {
                toggle_member_detail(&collection_id, &outbound_id, expanded_detail, &fence);
            }
        })
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || {
            if expanded() {
                ui::tint(Tone::Accent)
            } else {
                theme().background
            }
        })
        .border_1()
        .border_color(move || {
            if expanded() {
                ui::tone_border(Tone::Accent)
            } else {
                theme().border
            }
        })
        .focus_visible(|style| style.ring(px(2.)).ring_color(|| theme().ring))
        .child(ui_widgets::action_label(
            IconSemantic::Expand,
            TextRole::Micro,
            move || {
                if expanded() {
                    ui::tone_ink(Tone::Accent)
                } else {
                    theme().muted_foreground
                }
            },
            move || {
                store::tr(if expanded() {
                    "rules_collapse"
                } else {
                    "rules_expand"
                })
            },
        ))
}

/// One member's detail-lines toggle; its word states the move the
/// press makes from the rendered expansion, like the group toggle.
pub(super) fn detail_toggle_button(
    collection_id: OutboundId,
    outbound_id: OutboundId,
    expanded: bool,
    expanded_detail: Signal<Disclosure>,
    fence: InventoryFence,
) -> impl IntoElement {
    let key = if expanded {
        "rules_collapse"
    } else {
        "rules_expand"
    };
    button()
        .test_id(&format!(
            "proxies-detail-toggle-{}-{}",
            collection_id.value(),
            outbound_id.value()
        ))
        .selected(expanded)
        .on_press(move || {
            toggle_member_detail(&collection_id, &outbound_id, expanded_detail, &fence)
        })
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || {
            if expanded {
                ui::tint(Tone::Accent)
            } else {
                theme().background
            }
        })
        .border_1()
        .border_color(move || {
            if expanded {
                ui::tone_border(Tone::Accent)
            } else {
                theme().border
            }
        })
        .child(ui_widgets::action_label(
            IconSemantic::Expand,
            TextRole::Micro,
            move || {
                if expanded {
                    ui::tone_ink(Tone::Accent)
                } else {
                    theme().muted_foreground
                }
            },
            move || store::tr(key),
        ))
}

fn toggle_member_detail(
    collection_id: &OutboundId,
    outbound_id: &OutboundId,
    expanded_detail: Signal<Disclosure>,
    fence: &InventoryFence,
) {
    if !store::read(|snapshot| snapshot.is_some_and(|snapshot| fence.current(snapshot).is_some())) {
        return;
    }
    expanded_detail.update(|open| {
        open.toggle(DetailTarget {
            scope: fence.scope().clone(),
            collection: collection_id.clone(),
            member: outbound_id.clone(),
        })
    });
}

/// One group header's one-step move button in the given direction.
pub(super) fn group_move_button(
    group_id: OutboundId,
    up: bool,
    order_review: GroupOrderReview,
) -> impl IntoElement {
    let direction = if up { "up" } else { "down" };
    let icon = if up {
        IconSemantic::ArrowUp
    } else {
        IconSemantic::ArrowDown
    };
    button()
        .test_id(&format!("proxies-group-{direction}-{}", group_id.value()))
        .on_press(move || order_review.move_group(&group_id, up))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(ui_widgets::icon_svg(icon, 13.0, || theme().foreground))
}
