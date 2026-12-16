//! The Proxies page: proxy groups and their members from the host's
//! outbound inventory and details snapshots. Selection is a typed
//! `SelectOutbound` intent fenced to the inventory revision the user
//! saw; nothing here derives a second selection truth. Batch latency
//! probing uses the owner's published probe settings fenced to the
//! same inventory revision, and its button appears only when that
//! intent can be constructed. Ordering is the owner's published sort
//! preference applied through the shared page model, and the sort
//! switcher writes that preference back revision-fenced. The
//! alive-only toggle and the per-node favourite pins write the same
//! preference owner; health keeping is the shared model's rule over
//! each member's reported health observation. A per-node probe
//! button appears only for members whose detail reports probe
//! support, fenced to the inventory revision rendered; a group
//! header toggle writes that group's expansion preference.
//! Collections the profile declares hidden stay out of the list
//! unless the owner's show-hidden preference publishes them, and
//! the layout toggle switches the list between the compact column
//! and the wrapping grid the preference publishes.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::runtime_settings::RuntimeProbeSettingsState;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::filter_query::FilterQuery;
use infiltrator_presentation::proxies_page_model::{
    PROXY_SORT_OPTIONS, ProxiesPageModel, ProxyFilterTarget, proxy_protocol_chip,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::outbound::details::{
    OutboundDetail, OutboundFeature, OutboundHealthObservation, OutboundObservation,
    OutboundProbeAvailability, OutboundProtocolObservation, OutboundUdpSupport,
};
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundGroupVisibility, OutboundInventoryState, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundFavoriteState, OutboundGroupExpansion, OutboundHealthFilter, OutboundLayout,
    OutboundSortOrder, OutboundUiPreferenceIntent, OutboundUiPreferenceRequest,
};
use lurker_core_contract::outbound::probe::{
    OutboundProbeBatchScope, OutboundProbeConcurrency, OutboundSelectionRequest,
    ProbeOutboundBatchRequest, ProbeOutboundRequest,
};
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

#[path = "proxies_list.rs"]
mod list;

#[path = "proxies_detail.rs"]
mod detail;

pub(crate) fn proxies() -> NavPage {
    let heading = store::tr("nav_proxies");
    let query = signal(String::new());
    let expanded_detail = signal(None::<OutboundId>);
    let rows = computed(move || {
        let snapshot = store::snapshot();
        let filter = FilterQuery::parse(&query.get());
        let expanded = expanded_detail.get();
        rows_for(
            &store::locale(),
            snapshot.as_ref(),
            &filter,
            expanded.as_ref(),
        )
    });
    let can_probe = computed(move || {
        let snapshot = store::snapshot();
        snapshot.as_ref().and_then(probe_all_intent).is_some()
    });
    let current_sort = computed(move || {
        store::snapshot()
            .and_then(|snapshot| snapshot.outbound_ui_preferences.data)
            .map(|preferences| preferences.sort_order)
    });
    let current_health = computed(move || {
        store::snapshot()
            .and_then(|snapshot| snapshot.outbound_ui_preferences.data)
            .map(|preferences| preferences.health_filter)
    });
    let current_layout = computed(move || {
        store::snapshot()
            .and_then(|snapshot| snapshot.outbound_ui_preferences.data)
            .map(|preferences| preferences.layout)
    });
    let current_show_hidden = computed(move || {
        store::snapshot()
            .and_then(|snapshot| snapshot.outbound_ui_preferences.data)
            .map(|preferences| preferences.show_hidden_groups)
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_proxies"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            scroll().test_id("proxies-viewport").flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .child(
                        view().flex_row().flex_wrap().items_center().gap_2().child(
                            when(
                                move || can_probe.get(),
                                move || {
                                    let mut action = button()
                                        .px_3()
                                        .py_1()
                                        .rounded(move || theme().radius)
                                        .child(
                                            text(store::tr("runtime_delay_test_all"))
                                                .text_color(move || theme().foreground),
                                        );
                                    action = action.on_press(|| {
                                        let snapshot = store::snapshot();
                                        let Some(intent) =
                                            snapshot.as_ref().and_then(probe_all_intent)
                                        else {
                                            return;
                                        };
                                        spawn(async move {
                                            if let Err(error) = store::dispatch(intent).await {
                                                log::warn!("nsh proxies: dispatch failed: {error}");
                                            }
                                        });
                                    });
                                    action
                                },
                            )
                            .otherwise(view),
                        ),
                    )
                    .child(
                        input()
                            .value(move || query.get())
                            .on_change(move |text: &str| query.set(text.to_owned()))
                            .placeholder(store::tr("proxies_search_placeholder"))
                            .px_3()
                            .py_2(),
                    )
                    .child(sort_switcher(current_sort))
                    .child(health_toggle(current_health))
                    .child(layout_toggle(current_layout))
                    .child(hidden_toggle(current_show_hidden))
                    .child(
                        text(move || {
                            let snapshot = store::snapshot();
                            summary_line(&store::locale(), snapshot.as_ref())
                        })
                        .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        when(
                            move || current_layout.get() == Some(OutboundLayout::Grid),
                            move || list::row_list(rows, true, expanded_detail),
                        )
                        .otherwise(move || list::row_list(rows, false, expanded_detail)),
                    ),
            ),
        )
}

/// One rendered line of the page: a collection header or one member.
/// Revision rides along on members so the press fences the intent to
/// exactly the inventory the user saw.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Group {
        collection_id: OutboundId,
        title: String,
        current_line: String,
        expanded: bool,
        can_move_up: bool,
        can_move_down: bool,
    },
    Member {
        collection_id: OutboundId,
        outbound_id: OutboundId,
        label: String,
        selected: bool,
        selectable: bool,
        favorite: bool,
        probeable: bool,
        detail_expanded: bool,
        revision: SnapshotRevision,
    },
    Detail {
        outbound_id: OutboundId,
        label: String,
        detail: String,
    },
    Notice {
        text: String,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Group { collection_id, .. } => format!("group:{collection_id:?}"),
            Self::Member {
                collection_id,
                outbound_id,
                detail_expanded,
                ..
            } => format!("member:{collection_id:?}:{outbound_id:?}:{detail_expanded}"),
            Self::Detail {
                outbound_id, label, ..
            } => format!("detail:{outbound_id:?}:{label}"),
            Self::Notice { text } => format!("notice:{text}"),
        }
    }
}

/// The typed selection intent for one member press, fenced to the
/// inventory revision the surface rendered. A cross-engine pair cannot
/// be built and yields no intent, never a guessed one.
fn selection_intent(
    revision: SnapshotRevision,
    collection_id: &OutboundId,
    outbound_id: &OutboundId,
) -> Option<CommandIntent> {
    OutboundSelectionRequest::new(collection_id.clone(), outbound_id.clone(), revision)
        .ok()
        .map(|request| CommandIntent::SelectOutbound { request })
}

/// The five shared sort orders' labels, in `PROXY_SORT_OPTIONS` order.
const SORT_LABEL_KEYS: [&str; 5] = [
    "outbound_sort_default",
    "outbound_sort_latency_ascending",
    "outbound_sort_latency_descending",
    "outbound_sort_name_ascending",
    "outbound_sort_name_descending",
];

/// The sort choices; the owner's published order is selected and a
/// press writes exactly that order back as a preference intent.
fn sort_switcher(current_sort: Memo<Option<OutboundSortOrder>>) -> impl IntoElement {
    let mut switcher = view().flex_row().flex_wrap().gap_2();
    for (index, order) in PROXY_SORT_OPTIONS.iter().copied().enumerate() {
        let key = SORT_LABEL_KEYS[index];
        switcher = switcher.child(
            button()
                .selected(move || current_sort.get() == Some(order))
                .on_press(move || {
                    let snapshot = store::snapshot();
                    let Some(intent) = snapshot.as_ref().and_then(|s| sort_intent(s, order)) else {
                        return;
                    };
                    spawn(async move {
                        if let Err(error) = store::dispatch(intent).await {
                            log::warn!("nsh proxies: dispatch failed: {error}");
                        }
                    });
                })
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(move || store::tr(key)).text_color(move || theme().foreground)),
        );
    }
    switcher
}

/// The typed sort-preference intent, fenced to the preferences
/// revision the surface rendered. Without a published preferences
/// snapshot there is no intent and the press changes nothing.
fn sort_intent(snapshot: &SurfaceSnapshot, order: OutboundSortOrder) -> Option<CommandIntent> {
    preference_intent(snapshot, OutboundUiPreferenceIntent::SetSortOrder(order))
}

/// The one revision fence every preference write on this page shares:
/// the request is based on exactly the preferences revision the
/// surface rendered.
fn preference_intent(
    snapshot: &SurfaceSnapshot,
    intent: OutboundUiPreferenceIntent,
) -> Option<CommandIntent> {
    let preferences = snapshot.outbound_ui_preferences.data.as_ref()?;
    let request = OutboundUiPreferenceRequest::new(preferences.revision(), intent).ok()?;
    Some(CommandIntent::ApplyOutboundUiPreference { request })
}

/// The typed alive-only toggle intent: it negates the health filter
/// the owner's snapshot currently publishes, nothing local.
fn health_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    let preferences = snapshot.outbound_ui_preferences.data.as_ref()?;
    let next = if preferences.health_filter == OutboundHealthFilter::HealthyOnly {
        OutboundHealthFilter::All
    } else {
        OutboundHealthFilter::HealthyOnly
    };
    preference_intent(snapshot, OutboundUiPreferenceIntent::SetHealthFilter(next))
}

/// The typed favourite toggle intent for one member: it negates the
/// membership the owner's snapshot currently publishes for that node.
fn favorite_intent(snapshot: &SurfaceSnapshot, outbound_id: &OutboundId) -> Option<CommandIntent> {
    let preferences = snapshot.outbound_ui_preferences.data.as_ref()?;
    let state = if preferences.favorite_outbound_ids.contains(outbound_id) {
        OutboundFavoriteState::Unpinned
    } else {
        OutboundFavoriteState::Pinned
    };
    preference_intent(
        snapshot,
        OutboundUiPreferenceIntent::SetFavorite {
            outbound_id: outbound_id.clone(),
            state,
        },
    )
}

/// The typed group-expansion toggle intent: it negates the
/// collapsed state the owner's snapshot currently publishes for
/// that group.
fn group_expansion_intent(
    snapshot: &SurfaceSnapshot,
    group_id: &OutboundId,
) -> Option<CommandIntent> {
    let preferences = snapshot.outbound_ui_preferences.data.as_ref()?;
    let expansion = if preferences.collapsed_group_ids.contains(group_id) {
        OutboundGroupExpansion::Expanded
    } else {
        OutboundGroupExpansion::Collapsed
    };
    preference_intent(
        snapshot,
        OutboundUiPreferenceIntent::SetGroupExpansion {
            group_id: group_id.clone(),
            expansion,
        },
    )
}

/// The typed layout toggle intent: it negates the layout the
/// owner's snapshot currently publishes.
/// The group order after moving one group one step, or `None` at
/// either boundary (there is nowhere to move to).
fn moved_group_order(
    group_ids: &[OutboundId],
    group_id: &OutboundId,
    up: bool,
) -> Option<Vec<OutboundId>> {
    let mut order = group_ids.to_vec();
    let index = order.iter().position(|id| id == group_id)?;
    let target = if up {
        index.checked_sub(1)?
    } else {
        let next = index + 1;
        if next >= order.len() {
            return None;
        }
        next
    };
    order.swap(index, target);
    Some(order)
}

/// The typed group-move intent: the complete new order over the
/// inventory's full collection list (built at press time so the
/// fence always names the newest observed order), fenced to both
/// the inventory revision it was computed against and the
/// preferences revision the surface rendered.
fn group_move_intent(
    snapshot: &SurfaceSnapshot,
    group_id: &OutboundId,
    up: bool,
) -> Option<CommandIntent> {
    let inventory = snapshot.outbound_inventory.data.as_ref()?;
    let OutboundInventoryState::Ready { collections, .. } = inventory.inventory() else {
        return None;
    };
    let group_ids: Vec<OutboundId> = collections
        .iter()
        .map(|collection| collection.id.clone())
        .collect();
    let order = moved_group_order(&group_ids, group_id, up)?;
    preference_intent(
        snapshot,
        OutboundUiPreferenceIntent::ReorderGroups {
            group_ids: order,
            inventory_revision: inventory.revision(),
        },
    )
}

fn layout_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    let preferences = snapshot.outbound_ui_preferences.data.as_ref()?;
    let next = if preferences.layout == OutboundLayout::Grid {
        OutboundLayout::CompactList
    } else {
        OutboundLayout::Grid
    };
    preference_intent(snapshot, OutboundUiPreferenceIntent::SetLayout(next))
}

/// The typed show-hidden toggle intent: it negates the flag the
/// owner's snapshot currently publishes.
fn hidden_groups_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    let preferences = snapshot.outbound_ui_preferences.data.as_ref()?;
    preference_intent(
        snapshot,
        OutboundUiPreferenceIntent::SetShowHiddenGroups(!preferences.show_hidden_groups),
    )
}

/// The layout toggle; selected exactly while the published layout
/// is the grid, and its word names the rendered view.
fn layout_toggle(current_layout: Memo<Option<OutboundLayout>>) -> impl IntoElement {
    button()
        .selected(move || current_layout.get() == Some(OutboundLayout::Grid))
        .on_press(move || {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot.as_ref().and_then(layout_intent) else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || {
                if current_layout.get() == Some(OutboundLayout::Grid) {
                    store::tr("proxies_grid_view")
                } else {
                    store::tr("proxies_compact_view")
                }
            })
            .text_color(move || theme().foreground),
        )
}

/// The show-hidden-groups toggle; selected exactly while the
/// published preference includes hidden collections.
fn hidden_toggle(current_show_hidden: Memo<Option<bool>>) -> impl IntoElement {
    button()
        .selected(move || current_show_hidden.get() == Some(true))
        .on_press(move || {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot.as_ref().and_then(hidden_groups_intent) else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("proxies_show_hidden_groups"))
                .text_color(move || theme().foreground),
        )
}

/// The alive-only toggle; selected exactly while the published
/// health filter is `HealthyOnly`.
fn health_toggle(current_health: Memo<Option<OutboundHealthFilter>>) -> impl IntoElement {
    button()
        .selected(move || current_health.get() == Some(OutboundHealthFilter::HealthyOnly))
        .on_press(move || {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot.as_ref().and_then(health_intent) else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("proxies_filter_alive")).text_color(move || theme().foreground),
        )
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh proxies: dispatch failed: {error}");
        }
    });
}

/// The typed batch-probe intent over the whole observed inventory,
/// fenced to its revision and using the owner's published probe
/// settings (never invented defaults). Without ready inventory or
/// observed settings there is no intent and no button.
fn probe_all_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    let inventory = snapshot.outbound_inventory.data.as_ref()?;
    let RuntimeProbeSettingsState::Available { settings } = &snapshot.probe_settings else {
        return None;
    };
    let concurrency = OutboundProbeConcurrency::new(snapshot.speedtest.concurrency.get()).ok()?;
    let request = ProbeOutboundBatchRequest::new(
        OutboundProbeBatchScope::All,
        inventory.revision(),
        settings.url().to_owned(),
        u64::from(settings.timeout_ms()),
        concurrency,
    )
    .ok()?;
    Some(CommandIntent::ProbeOutboundBatch { request })
}

/// The typed per-node probe intent, fenced to the inventory
/// revision the row rendered and using the owner's published probe
/// settings. Without observed settings there is no intent.
fn node_probe_intent(
    snapshot: &SurfaceSnapshot,
    revision: SnapshotRevision,
    outbound_id: &OutboundId,
) -> Option<CommandIntent> {
    let RuntimeProbeSettingsState::Available { settings } = &snapshot.probe_settings else {
        return None;
    };
    let request = ProbeOutboundRequest::new(
        outbound_id.clone(),
        revision,
        settings.url().to_owned(),
        u64::from(settings.timeout_ms()),
    )
    .ok()?;
    Some(CommandIntent::ProbeOutbound { request })
}

/// The summary line: group/node counts from the observed inventory,
/// the page status when the inventory itself is not ready.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.outbound_inventory;
    match (&page.status, &page.data) {
        (_, Some(inventory)) => match inventory.inventory() {
            OutboundInventoryState::Ready {
                entries,
                collections,
            } => interpolate(
                lang.text("proxies_summary").as_ref(),
                &[
                    ("groups", &collections.len().to_string()),
                    ("nodes", &entries.len().to_string()),
                ],
            ),
            OutboundInventoryState::Empty => interpolate(
                lang.text("proxies_summary").as_ref(),
                &[("groups", "0"), ("nodes", "0")],
            ),
            _ => lang.text("shell_readout_unknown").into_owned(),
        },
        (PageStatus::Failed { failure }, _) => format!(
            "{}: {}",
            lang.text("shell_readout_unknown"),
            failure.message
        ),
        _ => lang.text("shell_readout_unknown").into_owned(),
    }
}

/// Every rendered row, folded purely from the snapshot's inventory and
/// details facts. No snapshot, or no ready inventory, renders nothing
/// beyond the summary line's honest status.
fn rows_for(
    locale: &str,
    snapshot: Option<&SurfaceSnapshot>,
    filter: &FilterQuery,
    expanded_detail: Option<&OutboundId>,
) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(inventory) = snapshot.outbound_inventory.data.as_ref() else {
        return Vec::new();
    };
    let OutboundInventoryState::Ready {
        entries,
        collections,
    } = inventory.inventory()
    else {
        return Vec::new();
    };
    let details = snapshot.outbound_details.data.as_ref();
    let preferences = snapshot.outbound_ui_preferences.data.as_ref();
    // Collections the profile declares hidden stay out of the list
    // unless the owner's published preference includes them; an
    // unreported visibility is not hidden.
    let show_hidden = preferences.is_some_and(|preferences| preferences.show_hidden_groups);
    // The complete group order, hidden groups included: a move
    // intent must reorder the whole list, never the rendered subset.
    let group_ids: Vec<OutboundId> = collections
        .iter()
        .map(|collection| collection.id.clone())
        .collect();
    let name_of = |id: &OutboundId| -> String {
        entries
            .iter()
            .find(|entry| &entry.id == id)
            .and_then(|entry| entry.display_name.clone())
            .unwrap_or_else(|| id.value().to_owned())
    };
    let filtering = *filter != FilterQuery::MatchAll;
    // The shared model owns the ordering rule (favourites first, then
    // the published dimension) and the health-keeping rule; this page
    // only adapts facts onto it. Without published preferences the
    // model keeps the inventory's own sequence and every health.
    let mut model = ProxiesPageModel::default();
    if let Some(preferences) = preferences {
        model.observe_preferences(preferences);
    }
    let constraining = filtering || model.healthy_only();
    let probe_settings_available = matches!(
        snapshot.probe_settings,
        RuntimeProbeSettingsState::Available { .. }
    );
    let mut rows = Vec::new();
    for collection in collections {
        if !show_hidden && collection.hidden == OutboundGroupVisibility::Hidden {
            continue;
        }
        // A collapsed group renders its header only; its members
        // stay out of the list until the owner expands it again.
        let expanded = model.group_expanded(&collection.id);
        let selectable = collection.availability == SelectionAvailability::Selectable;
        let mut members: Vec<MemberEntry> = Vec::new();
        for member_id in &collection.member_ids {
            if !expanded {
                break;
            }
            let detail = details.and_then(|details| details.detail(member_id));
            let favorite = preferences
                .is_some_and(|preferences| preferences.favorite_outbound_ids.contains(member_id));
            let facts = MemberFacts::from_detail(member_id, &name_of(member_id), detail, favorite);
            // A member with no reported health is unknown health: the
            // shared rule never keeps it under `HealthyOnly`.
            let health = detail.map_or(OutboundHealthObservation::Unknown, |detail| detail.health);
            if !model.keeps_health(health) {
                continue;
            }
            let probeable = probe_settings_available
                && detail.is_some_and(|detail| {
                    detail.probe_availability == OutboundProbeAvailability::Supported
                });
            let chip = match detail {
                Some(detail) => match detail
                    .protocol_display_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                {
                    Some(name) => name.to_owned(),
                    None => match &detail.protocol {
                        OutboundProtocolObservation::Reported(protocol) => {
                            proxy_protocol_chip(protocol.value())
                        }
                        OutboundProtocolObservation::Unknown
                        | OutboundProtocolObservation::Unsupported => "—".to_owned(),
                    },
                },
                None => "—".to_owned(),
            };
            let latency = match facts.latency_ms {
                Some(ms) => format!("{ms} ms"),
                None => "—".to_owned(),
            };
            let is_expanded = expanded_detail == Some(member_id);
            let entry = MemberEntry {
                facts,
                outbound_id: member_id.clone(),
                detail_lines: if is_expanded {
                    detail::detail_lines(&lang, detail)
                } else {
                    Vec::new()
                },
                row: Row::Member {
                    collection_id: collection.id.clone(),
                    outbound_id: member_id.clone(),
                    label: format!("{} · {chip} · {latency}", name_of(member_id)),
                    selected: matches!(&collection.selection, OutboundSelectionState::Ready { selected } if selected == member_id),
                    selectable,
                    favorite,
                    probeable,
                    detail_expanded: is_expanded,
                    revision: inventory.revision(),
                },
            };
            if filtering && !filter.matches(&entry) {
                continue;
            }
            members.push(entry);
        }
        model.sort_members(&mut members);
        let mut member_rows: Vec<Row> = Vec::new();
        for member in members {
            let outbound_id = member.outbound_id.clone();
            let detail_lines = member.detail_lines;
            member_rows.push(member.row);
            for (label, detail) in detail_lines {
                member_rows.push(Row::Detail {
                    outbound_id: outbound_id.clone(),
                    label,
                    detail,
                });
            }
        }
        if constraining && member_rows.is_empty() && expanded {
            continue;
        }
        let current_line = match &collection.selection {
            OutboundSelectionState::Ready { selected } => interpolate(
                lang.text("proxies_group_current").as_ref(),
                &[("node", &name_of(selected))],
            ),
            _ => lang.text("shell_readout_unknown").into_owned(),
        };
        let position = group_ids
            .iter()
            .position(|id| id == &collection.id)
            .unwrap_or(0);
        rows.push(Row::Group {
            collection_id: collection.id.clone(),
            title: name_of(&collection.id),
            current_line,
            expanded,
            can_move_up: position > 0,
            can_move_down: position + 1 < group_ids.len(),
        });
        rows.extend(member_rows);
    }
    if constraining && rows.is_empty() {
        rows.push(Row::Notice {
            text: lang.text("proxies_search_empty").into_owned(),
        });
    }
    rows
}

/// The expansion toggle for one member's detail lines: pressing
/// the expanded member collapses it; pressing another member (or
/// any member while none is open) expands exactly that one.
pub(super) fn toggled_detail(
    current: Option<&OutboundId>,
    outbound_id: &OutboundId,
) -> Option<OutboundId> {
    match current {
        Some(open) if open == outbound_id => None,
        _ => Some(outbound_id.clone()),
    }
}

/// One member's filter facts, folded from its inventory entry and
/// details observation. The match rule itself is the shared page
/// model's; this only adapts snapshot facts onto it.
struct MemberFacts {
    name: String,
    identity: String,
    protocol: String,
    features: Vec<String>,
    latency_ms: Option<u32>,
    udp: bool,
    favorite: bool,
}

/// One member ready to sort: its filter facts plus the row they
/// render. Sorting reorders entries, rows follow their facts.
struct MemberEntry {
    facts: MemberFacts,
    outbound_id: OutboundId,
    detail_lines: Vec<(String, String)>,
    row: Row,
}

impl MemberFacts {
    fn from_detail(
        member_id: &OutboundId,
        name: &str,
        detail: Option<&OutboundDetail>,
        favorite: bool,
    ) -> Self {
        let protocol = detail
            .and_then(|detail| match &detail.protocol {
                OutboundProtocolObservation::Reported(protocol) => {
                    Some(protocol.value().to_owned())
                }
                OutboundProtocolObservation::Unknown | OutboundProtocolObservation::Unsupported => {
                    None
                }
            })
            .unwrap_or_default();
        let features: Vec<String> = detail
            .and_then(|detail| match &detail.features {
                OutboundObservation::Observed(features)
                    if features.contains(&OutboundFeature::Udp) =>
                {
                    Some(vec!["udp".to_owned()])
                }
                _ => None,
            })
            .unwrap_or_default();
        let latency_ms = detail.and_then(|detail| match detail.current_latency_ms {
            OutboundObservation::Observed(ms) if ms > 0 => Some(ms),
            _ => None,
        });
        let udp = detail.is_some_and(|detail| {
            detail.udp == OutboundUdpSupport::Supported
                || matches!(&detail.features, OutboundObservation::Observed(f) if f.contains(&OutboundFeature::Udp))
        });
        Self {
            name: name.to_owned(),
            identity: member_id.value().to_owned(),
            protocol,
            features,
            latency_ms,
            udp,
            favorite,
        }
    }
}

impl ProxyFilterTarget for MemberEntry {
    fn proxy_name(&self) -> &str {
        &self.facts.name
    }

    fn proxy_identity(&self) -> Option<&str> {
        Some(&self.facts.identity)
    }

    fn proxy_protocol(&self) -> &str {
        &self.facts.protocol
    }

    fn proxy_features(&self) -> &[String] {
        &self.facts.features
    }

    fn proxy_latency_ms(&self) -> Option<u32> {
        self.facts.latency_ms
    }

    fn proxy_supports_udp(&self) -> bool {
        self.facts.udp
    }

    fn proxy_favorite(&self) -> bool {
        self.facts.favorite
    }
}

#[cfg(test)]
#[path = "proxies_tests.rs"]
mod tests;
