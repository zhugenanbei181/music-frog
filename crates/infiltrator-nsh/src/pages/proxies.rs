//! The Proxies page: proxy groups and their members from the host's
//! outbound inventory and details snapshots. Selection is a typed
//! `SelectOutbound` intent fenced to the activation and inventory
//! revision the user saw; nothing here derives a second selection truth. Batch latency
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
use infiltrator_contract::responsive_viewport::PAGE_PADDING_PX;
use infiltrator_contract::runtime_settings::RuntimeProbeSettingsState;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::filter_query::FilterQuery;
use infiltrator_presentation::proxies_page_model::{
    PROXY_SORT_OPTIONS, ProxiesPageModel, ProxyFilterTarget, proxy_protocol_chip,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::details::{
    OutboundDetail, OutboundFeature, OutboundHealthObservation, OutboundObservation,
    OutboundProbeAvailability, OutboundProtocolObservation, OutboundUdpSupport,
};
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundInventoryState, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundFavoriteState, OutboundGroupExpansion, OutboundHealthFilter, OutboundLayout,
    OutboundSortOrder, OutboundUiPreferenceIntent, OutboundUiPreferenceRequest,
};
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::components::ui;
use crate::components::ui_widgets;
use crate::store;
use fence::{
    InventoryFence, node_probe_intent, observed_details, observed_inventory, observed_preferences,
    probe_all_intent, selection_intent,
};
use order::GroupOrder;

#[path = "proxies_layout.rs"]
mod layout;

#[path = "proxies_list.rs"]
mod list;

#[path = "proxies_row_actions.rs"]
mod row_actions;

#[path = "proxies_speedtest.rs"]
mod speedtest;

#[path = "proxies_detail.rs"]
mod detail;

#[path = "proxies_fence.rs"]
mod fence;

#[path = "proxies_order.rs"]
mod order;

#[path = "proxies_disclosure.rs"]
mod disclosure;
use disclosure::{DetailTarget, Disclosure};

pub(crate) fn proxies() -> NavPage {
    let heading = store::tr("nav_proxies");
    let query = signal(String::new());
    let expanded_detail = signal(Disclosure::Closed);
    let rows = computed(move || {
        let snapshot = store::snapshot();
        let filter = FilterQuery::parse(&query.get());
        let expanded = expanded_detail.get();
        rows_for(
            &store::locale(),
            snapshot.as_ref(),
            &filter,
            expanded.target(),
        )
    });
    let batch = computed(|| {
        store::read(|snapshot| {
            let snapshot = snapshot?;
            let fence = InventoryFence::rendered(observed_inventory(snapshot)?);
            probe_all_intent(snapshot, &fence)?;
            Some(fence)
        })
    });
    let current_sort =
        computed(|| store::read(|s| s.and_then(observed_preferences).map(|p| p.sort_order)));
    let current_health =
        computed(|| store::read(|s| s.and_then(observed_preferences).map(|p| p.health_filter)));
    let current_layout =
        computed(|| store::read(|s| s.and_then(observed_preferences).map(|p| p.layout)));
    let current_show_hidden = computed(|| {
        store::read(|s| {
            s.and_then(observed_preferences)
                .map(|p| p.show_hidden_groups)
        })
    });
    nav_page().title(heading.clone()).child(
        scroll().test_id("proxies-viewport").flex_1().child(
            view()
                .flex_col()
                .gap_2()
                .p(px(f32::from(PAGE_PADDING_PX)))
                .child(
                    ui::surface_card()
                        .gap_2()
                        .p_3()
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(dynamic(move || {
                                    let row = view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .max_w(relative(1.0))
                                        .min_w(px(0.0))
                                        .gap_2();
                                    if let Some(fence) = batch.get() {
                                        row.child(
                                            button()
                                                .test_id("proxies-probe-all")
                                                .px_3()
                                                .py(px(5.0))
                                                .rounded(px(999.0))
                                                .bg(|| theme().primary)
                                                .on_press(move || {
                                                    dispatch_inventory_intent(&fence, |snapshot| {
                                                        probe_all_intent(snapshot, &fence)
                                                    });
                                                })
                                                .child(
                                                    text(|| store::tr("runtime_delay_test_all"))
                                                        .text_color(|| theme().primary_foreground),
                                                ),
                                        )
                                    } else {
                                        row
                                    }
                                }))
                                .child(speedtest::band()),
                        )
                        .child(ui_widgets::search_capsule(
                            input()
                                .test_id("proxies-search")
                                .label(|| store::tr("proxies_search_placeholder"))
                                .value(move || query.get())
                                .on_change(move |text: &str| query.set(text.to_owned()))
                                .placeholder(|| store::tr("proxies_search_placeholder"))
                                .style_with(|style| {
                                    style.placeholder_color(|| theme().muted_foreground)
                                })
                                .bg(|| theme().card)
                                .text_color(|| theme().foreground)
                                .focus_visible(|style| {
                                    style.ring(px(2.0)).ring_color(|| theme().ring)
                                })
                                .py_2(),
                        ))
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(sort_switcher(current_sort))
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .child(health_toggle(current_health))
                                        .child(layout::toggle(current_layout))
                                        .child(hidden_toggle(current_show_hidden)),
                                ),
                        ),
                )
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        summary_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(list::row_list(rows, current_layout, expanded_detail)),
        ),
    )
}

/// One rendered line of the page: a collection header or one member.
/// Each action carries the exact owner activation and inventory it rendered.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Group {
        collection_id: OutboundId,
        title: String,
        current_line: String,
        expanded: bool,
        move_up: Option<SnapshotRevision>,
        move_down: Option<SnapshotRevision>,
        preferences_available: bool,
        fence: InventoryFence,
    },
    Member {
        collection_id: OutboundId,
        outbound_id: OutboundId,
        label: String,
        name: String,
        protocol_chip: String,
        latency_ms: Option<u32>,
        selected: bool,
        selectable: bool,
        favorite: bool,
        probeable: bool,
        detail_expanded: bool,
        preferences_revision: Option<SnapshotRevision>,
        fence: InventoryFence,
    },
    Detail {
        target: DetailTarget,
        index: usize,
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
                fence,
                ..
            } => format!(
                "member:{collection_id:?}:{outbound_id:?}:{:?}",
                fence.scope()
            ),
            Self::Detail { target, index, .. } => format!("detail:{target:?}:{index}"),
            Self::Notice { text } => format!("notice:{text}"),
        }
    }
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
    let mut switcher = ui_widgets::segmented_track();
    for (index, order) in PROXY_SORT_OPTIONS.iter().copied().enumerate() {
        let key = SORT_LABEL_KEYS[index];
        switcher = switcher.child(ui_widgets::segmented_item(
            move || store::tr(key),
            move || current_sort.get() == Some(order),
            move || current_sort.get().is_none(),
            move || {
                let snapshot = store::snapshot();
                let Some(intent) = snapshot.as_ref().and_then(|s| sort_intent(s, order)) else {
                    return;
                };
                dispatch_intent(intent);
            },
        ));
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
    let preferences = observed_preferences(snapshot)?;
    let request = OutboundUiPreferenceRequest::new(preferences.revision(), intent).ok()?;
    Some(CommandIntent::ApplyOutboundUiPreference { request })
}

/// The typed alive-only toggle intent: it negates the health filter
/// the owner's snapshot currently publishes, nothing local.
fn health_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    let preferences = observed_preferences(snapshot)?;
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
    let preferences = observed_preferences(snapshot)?;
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
    let preferences = observed_preferences(snapshot)?;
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

/// Build the complete new order using the same owner order as the visible
/// arrows. Requiring the rendered preference revision prevents another
/// update from changing which neighboring group this press meant.
fn group_move_intent(
    snapshot: &SurfaceSnapshot,
    group_id: &OutboundId,
    up: bool,
    rendered_preference_revision: SnapshotRevision,
) -> Option<CommandIntent> {
    let preferences = observed_preferences(snapshot)?;
    if preferences.revision() != rendered_preference_revision
        || preferences.health_filter == OutboundHealthFilter::HealthyOnly
    {
        return None;
    }
    let inventory = observed_inventory(snapshot)?;
    let OutboundInventoryState::Ready { collections, .. } = inventory.inventory() else {
        return None;
    };
    let mut model = ProxiesPageModel::default();
    model.observe_preferences(preferences);
    let groups = GroupOrder::new(collections, &model, preferences.show_hidden_groups);
    preference_intent(
        snapshot,
        OutboundUiPreferenceIntent::ReorderGroups {
            group_ids: groups.moved(group_id, up)?,
            inventory_revision: inventory.revision(),
        },
    )
}

/// The typed layout toggle intent: it negates the owner's published layout.
fn layout_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    let preferences = observed_preferences(snapshot)?;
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
    let preferences = observed_preferences(snapshot)?;
    preference_intent(
        snapshot,
        OutboundUiPreferenceIntent::SetShowHiddenGroups(!preferences.show_hidden_groups),
    )
}

/// The show-hidden-groups toggle; selected exactly while the
/// published preference includes hidden collections.
fn hidden_toggle(current_show_hidden: Memo<Option<bool>>) -> impl IntoElement {
    button()
        .selected(move || current_show_hidden.get() == Some(true))
        .disabled(move || current_show_hidden.get().is_none())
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
        .disabled(move || current_health.get().is_none())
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
    // Store captures host and scope synchronously, before the task can yield.
    let command = store::dispatch(intent);
    spawn(async move {
        if let Err(error) = command.await {
            log::warn!("nsh proxies: dispatch failed: {error}");
        }
    });
}

fn dispatch_inventory_intent(
    fence: &InventoryFence,
    intent: impl FnOnce(&SurfaceSnapshot) -> Option<CommandIntent>,
) {
    let snapshot = store::snapshot();
    if let Some(snapshot) = snapshot.as_ref()
        && fence.current(snapshot).is_some()
        && let Some(intent) = intent(snapshot)
    {
        dispatch_intent(intent);
    }
}

/// The summary line: group/node counts from the observed inventory,
/// the page status when the inventory itself is not ready.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.outbound_inventory;
    match (&page.status, observed_inventory(snapshot)) {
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
        (PageStatus::Failed { failure } | PageStatus::Unavailable { failure }, _) => format!(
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
    expanded_detail: Option<&DetailTarget>,
) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(inventory) = observed_inventory(snapshot) else {
        return Vec::new();
    };
    let OutboundInventoryState::Ready {
        entries,
        collections,
    } = inventory.inventory()
    else {
        return Vec::new();
    };
    let fence = InventoryFence::rendered(inventory);
    let details = observed_details(snapshot);
    let preferences = observed_preferences(snapshot);
    let running = snapshot.core.lifecycle == CoreLifecycle::Running;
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
    let show_hidden = preferences.is_some_and(|p| p.show_hidden_groups);
    let groups = GroupOrder::new(collections, &model, show_hidden);
    let visible_count = groups.visible().len();
    // A search or healthy-only filter can hide another set of groups; avoid
    // offering a move whose neighbor would not be visible to the user.
    let reorder_revision = preferences.filter(|_| !constraining).map(|p| p.revision());
    let mut rows = Vec::new();
    for (position, collection) in groups.visible().enumerate() {
        let title = name_of(&collection.id);
        let group_matched = filter.matches_proxy_group_name(&title);
        // A collapsed group renders its header only; its members
        // stay out of the list until the owner expands it again.
        let expanded = model.group_expanded(&collection.id);
        let selectable = running && collection.availability == SelectionAvailability::Selectable;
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
            let probeable = running
                && probe_settings_available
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
            let latency_ms = facts.latency_ms;
            let latency = match latency_ms {
                Some(ms) => format!("{ms} ms"),
                None => "—".to_owned(),
            };
            let is_expanded = expanded_detail.is_some_and(|target| {
                &target.scope == fence.scope()
                    && target.collection == collection.id
                    && &target.member == member_id
            });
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
                    name: name_of(member_id),
                    protocol_chip: chip,
                    latency_ms,
                    selected: matches!(&collection.selection, OutboundSelectionState::Ready { selected } if selected == member_id),
                    selectable,
                    favorite,
                    probeable,
                    detail_expanded: is_expanded,
                    preferences_revision: preferences.map(|p| p.revision()),
                    fence: fence.clone(),
                },
            };
            if filtering && !group_matched && !filter.matches(&entry) {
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
            for (index, (label, detail)) in detail_lines.into_iter().enumerate() {
                member_rows.push(Row::Detail {
                    target: DetailTarget {
                        scope: fence.scope().clone(),
                        collection: collection.id.clone(),
                        member: outbound_id.clone(),
                    },
                    index,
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
        rows.push(Row::Group {
            collection_id: collection.id.clone(),
            title,
            current_line,
            expanded,
            move_up: reorder_revision.filter(|_| position > 0),
            move_down: reorder_revision.filter(|_| position + 1 < visible_count),
            preferences_available: preferences.is_some(),
            fence: fence.clone(),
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
