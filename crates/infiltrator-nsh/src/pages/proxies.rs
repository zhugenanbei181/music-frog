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
    OutboundInventoryState, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundFavoriteState, OutboundGroupExpansion, OutboundHealthFilter, OutboundSortOrder,
    OutboundUiPreferenceIntent, OutboundUiPreferenceRequest,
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

pub(crate) fn proxies() -> NavPage {
    let heading = store::tr("nav_proxies");
    let query = signal(String::new());
    let rows = computed(move || {
        let snapshot = store::snapshot();
        let filter = FilterQuery::parse(&query.get());
        rows_for(&store::locale(), snapshot.as_ref(), &filter)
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
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_proxies"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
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
                                let Some(intent) = snapshot.as_ref().and_then(probe_all_intent)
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
            view()
                .flex_1()
                .gap_2()
                .p_4()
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
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        summary_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| match row.get_untracked() {
                        Row::Group {
                            collection_id,
                            title,
                            current_line,
                            expanded,
                        } => view()
                            .flex_col()
                            .gap_1()
                            .pt_3()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        text(title)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(move || theme().foreground),
                                    )
                                    .child(group_toggle_button(collection_id, expanded)),
                            )
                            .child(text(current_line).text_color(move || theme().muted_foreground)),
                        Row::Notice { text: notice } => {
                            view().child(text(notice).text_color(move || theme().muted_foreground))
                        }
                        Row::Member {
                            collection_id,
                            outbound_id,
                            label,
                            selected,
                            selectable,
                            favorite,
                            probeable,
                            revision,
                        } => view()
                            .flex_row()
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
                            .child(
                                when(
                                    move || probeable,
                                    move || probe_button(outbound_id.clone(), revision),
                                )
                                .otherwise(view),
                            ),
                    },
                )),
        )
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
        .bg(move || theme().sidebar_accent)
        .child(text(label).text_color(move || theme().foreground));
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
    },
    Member {
        collection_id: OutboundId,
        outbound_id: OutboundId,
        label: String,
        selected: bool,
        selectable: bool,
        favorite: bool,
        probeable: bool,
        revision: SnapshotRevision,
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
                ..
            } => format!("member:{collection_id:?}:{outbound_id:?}"),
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
    let mut switcher = view().flex_row().gap_2();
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

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh proxies: dispatch failed: {error}");
        }
    });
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
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>, filter: &FilterQuery) -> Vec<Row> {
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
            let entry = MemberEntry {
                facts,
                row: Row::Member {
                    collection_id: collection.id.clone(),
                    outbound_id: member_id.clone(),
                    label: format!("{} · {chip} · {latency}", name_of(member_id)),
                    selected: matches!(&collection.selection, OutboundSelectionState::Ready { selected } if selected == member_id),
                    selectable,
                    favorite,
                    probeable,
                    revision: inventory.revision(),
                },
            };
            if filtering && !filter.matches(&entry) {
                continue;
            }
            members.push(entry);
        }
        model.sort_members(&mut members);
        let member_rows: Vec<Row> = members.into_iter().map(|member| member.row).collect();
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
            title: name_of(&collection.id),
            current_line,
            expanded,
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
