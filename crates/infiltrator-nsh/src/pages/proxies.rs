//! The Proxies page: proxy groups and their members from the host's
//! outbound inventory and details snapshots. Selection is a typed
//! `SelectOutbound` intent fenced to the inventory revision the user
//! saw; nothing here derives a second selection truth. Batch latency
//! probing uses the owner's published probe settings fenced to the
//! same inventory revision, and its button appears only when that
//! intent can be constructed. Ordering is the owner's published sort
//! preference applied through the shared page model, and the sort
//! switcher writes that preference back revision-fenced.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::runtime_settings::RuntimeProbeSettingsState;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::filter_query::FilterQuery;
use infiltrator_presentation::proxies_page_model::{
    PROXY_SORT_OPTIONS, ProxiesPageModel, ProxyFilterTarget, proxy_protocol_chip,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::outbound::details::{
    OutboundDetail, OutboundFeature, OutboundObservation, OutboundProtocolObservation,
    OutboundUdpSupport,
};
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundInventoryState, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundSortOrder, OutboundUiPreferenceIntent, OutboundUiPreferenceRequest,
};
use lurker_core_contract::outbound::probe::{
    OutboundProbeBatchScope, OutboundProbeConcurrency, OutboundSelectionRequest,
    ProbeOutboundBatchRequest,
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
                            title,
                            current_line,
                            ..
                        } => view()
                            .flex_col()
                            .gap_1()
                            .pt_3()
                            .child(
                                text(title)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || theme().foreground),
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
                            revision,
                        } => view().child(member_row(MemberRowProps {
                            collection_id,
                            outbound_id,
                            label,
                            selected,
                            selectable,
                            revision,
                        })),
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
    },
    Member {
        collection_id: OutboundId,
        outbound_id: OutboundId,
        label: String,
        selected: bool,
        selectable: bool,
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
    let preferences = snapshot.outbound_ui_preferences.data.as_ref()?;
    let request = OutboundUiPreferenceRequest::new(
        preferences.revision(),
        OutboundUiPreferenceIntent::SetSortOrder(order),
    )
    .ok()?;
    Some(CommandIntent::ApplyOutboundUiPreference { request })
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
    let mut rows = Vec::new();
    for collection in collections {
        let selectable = collection.availability == SelectionAvailability::Selectable;
        let mut members: Vec<MemberEntry> = Vec::new();
        for member_id in &collection.member_ids {
            let detail = details.and_then(|details| details.detail(member_id));
            let favorite = preferences
                .is_some_and(|preferences| preferences.favorite_outbound_ids.contains(member_id));
            let facts = MemberFacts::from_detail(member_id, &name_of(member_id), detail, favorite);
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
                    revision: inventory.revision(),
                },
            };
            if filtering && !filter.matches(&entry) {
                continue;
            }
            members.push(entry);
        }
        // The shared model owns the ordering rule (favourites first,
        // then the published dimension); this page only adapts facts
        // onto it. Without published preferences the model keeps the
        // inventory's own sequence.
        let mut model = ProxiesPageModel::default();
        if let Some(preferences) = preferences {
            model.observe_preferences(preferences);
        }
        model.sort_members(&mut members);
        let member_rows: Vec<Row> = members.into_iter().map(|member| member.row).collect();
        if filtering && member_rows.is_empty() {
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
        });
        rows.extend(member_rows);
    }
    if filtering && rows.is_empty() {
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
mod tests {
    use super::*;
    use infiltrator_contract::runtime_settings::RuntimeProbeSettings;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::{
        CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, EngineId,
    };
    use lurker_core_contract::outbound::details::OutboundSnapshot;
    use lurker_core_contract::outbound::inventory::{
        OutboundInventorySnapshot, OutboundSelectionSet,
    };
    use lurker_core_contract::outbound::preferences::{
        OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
    };
    use lurker_core_contract::outbound::probe::OutboundSelectionIntent;
    use lurker_core_contract::page::PageData;

    fn engine() -> EngineId {
        EngineId::new("mihomo").unwrap()
    }

    fn outbound(value: &str) -> OutboundId {
        OutboundId::new(engine(), value).unwrap()
    }

    fn scope() -> CoreScope {
        CoreScope {
            identity: CoreIdentity::new(
                engine(),
                CoreInstanceId::new("test-instance").unwrap(),
                None,
            ),
            generation: CoreGeneration::new(1),
            session_token: None,
        }
    }

    fn fixture_snapshot() -> SurfaceSnapshot {
        let group = outbound("group-auto");
        let node_a = outbound("node-a");
        let node_b = outbound("node-b");
        let inventory = OutboundInventorySnapshot::new(
            scope(),
            SnapshotRevision::new(7),
            OutboundInventoryState::Ready {
                entries: vec![
                    OutboundSnapshot {
                        id: group.clone(),
                        display_name: Some("Auto".to_owned()),
                    },
                    OutboundSnapshot {
                        id: node_a.clone(),
                        display_name: Some("Node A".to_owned()),
                    },
                    OutboundSnapshot {
                        id: node_b,
                        display_name: None,
                    },
                ],
                collections: vec![OutboundSelectionSet {
                    id: group,
                    member_ids: vec![node_a.clone(), outbound("node-b")],
                    hidden: Default::default(),
                    availability: SelectionAvailability::Selectable,
                    preferred: Default::default(),
                    selection: OutboundSelectionState::Ready { selected: node_a },
                }],
            },
        )
        .unwrap();
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.outbound_inventory = PageData {
            status: PageStatus::Ready,
            data: Some(inventory),
        };
        snapshot.probe_settings = RuntimeProbeSettingsState::Available {
            settings: RuntimeProbeSettings::new("https://probe.example.test/check", 5000).unwrap(),
        };
        snapshot
    }

    fn snapshot_with_published_sort() -> SurfaceSnapshot {
        let mut snapshot = fixture_snapshot();
        let preferences = OutboundUiPreferencesSnapshot::new(
            scope(),
            SnapshotRevision::new(3),
            OutboundUiPreferencesValues {
                favorite_outbound_ids: vec![outbound("node-b")],
                sort_order: OutboundSortOrder::NameDescending,
                ..Default::default()
            },
        )
        .unwrap();
        snapshot.outbound_ui_preferences = PageData {
            status: PageStatus::Ready,
            data: Some(preferences),
        };
        snapshot
    }

    #[test]
    fn rows_carry_group_current_and_member_selection_facts() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot), &FilterQuery::MatchAll);
        assert_eq!(rows.len(), 3);
        match &rows[0] {
            Row::Group {
                title,
                current_line,
                ..
            } => {
                assert_eq!(title, "Auto");
                assert!(current_line.contains("Node A"), "{current_line}");
            }
            other => panic!("first row must be the group header: {other:?}"),
        }
        match &rows[1] {
            Row::Member {
                label,
                selected,
                selectable,
                ..
            } => {
                assert!(label.starts_with("Node A"), "{label}");
                assert!(*selected);
                assert!(*selectable);
            }
            other => panic!("second row must be the selected member: {other:?}"),
        }
        match &rows[2] {
            Row::Member {
                label, selected, ..
            } => {
                // No display name observed: the opaque ID is the honest name.
                assert!(label.starts_with("node-b"), "{label}");
                assert!(!*selected);
            }
            other => panic!("third row must be the unselected member: {other:?}"),
        }
        assert!(
            summary_line("zh-CN", Some(&snapshot)).contains('3'),
            "summary counts all three observed entries"
        );
    }

    #[test]
    fn selection_intent_is_fenced_to_the_rendered_revision() {
        let intent = selection_intent(
            SnapshotRevision::new(7),
            &outbound("group-auto"),
            &outbound("node-b"),
        )
        .unwrap();
        match intent {
            CommandIntent::SelectOutbound { request } => {
                assert_eq!(request.collection_id(), &outbound("group-auto"));
                assert_eq!(
                    request.intent(),
                    &OutboundSelectionIntent::Select(outbound("node-b"))
                );
            }
            other => panic!("expected a selection intent: {other:?}"),
        }
    }

    #[test]
    fn probe_intent_is_fenced_to_inventory_and_published_settings() {
        let snapshot = fixture_snapshot();
        let intent = probe_all_intent(&snapshot).unwrap();
        match intent {
            CommandIntent::ProbeOutboundBatch { request } => {
                assert_eq!(request.target_scope(), &OutboundProbeBatchScope::All);
                assert_eq!(
                    request.expected_inventory_revision(),
                    SnapshotRevision::new(7)
                );
                assert_eq!(request.test_url(), "https://probe.example.test/check");
                assert_eq!(request.timeout_ms(), 5000);
            }
            other => panic!("expected a batch probe intent: {other:?}"),
        }
        let mut bare = fixture_snapshot();
        bare.probe_settings = RuntimeProbeSettingsState::Unavailable {
            failure: Failure::unsupported("no settings"),
        };
        assert_eq!(probe_all_intent(&bare), None);
    }

    #[test]
    fn search_filters_members_and_reports_the_empty_result() {
        let snapshot = fixture_snapshot();
        let filtered = rows_for("zh-CN", Some(&snapshot), &FilterQuery::parse("Node A"));
        assert_eq!(filtered.len(), 2, "{filtered:?}");
        assert!(matches!(filtered[1], Row::Member { .. }));
        let none = rows_for("zh-CN", Some(&snapshot), &FilterQuery::parse("zzz-nothing"));
        assert_eq!(none.len(), 1);
        assert!(matches!(none[0], Row::Notice { .. }), "{none:?}");
        // A latency bound never matches an unmeasured member.
        let bound = rows_for("zh-CN", Some(&snapshot), &FilterQuery::parse("<9999"));
        assert!(matches!(bound[0], Row::Notice { .. }), "{bound:?}");
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None, &FilterQuery::MatchAll).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }

    #[test]
    fn published_sort_orders_favourites_first() {
        let snapshot = snapshot_with_published_sort();
        let rows = rows_for("zh-CN", Some(&snapshot), &FilterQuery::MatchAll);
        assert_eq!(rows.len(), 3);
        match &rows[1] {
            Row::Member {
                label, selected, ..
            } => {
                // The favourite leads even under name-descending order,
                // where its name alone would trail the selected node.
                assert!(label.starts_with("node-b"), "{label}");
                assert!(!*selected);
            }
            other => panic!("second row must be the favourite member: {other:?}"),
        }
        match &rows[2] {
            Row::Member {
                label, selected, ..
            } => {
                assert!(label.starts_with("Node A"), "{label}");
                assert!(*selected, "selection facts survive reordering");
            }
            other => panic!("third row must be the selected member: {other:?}"),
        }
    }

    #[test]
    fn sort_intent_is_fenced_to_the_preferences_revision() {
        let snapshot = snapshot_with_published_sort();
        let intent = sort_intent(&snapshot, OutboundSortOrder::LatencyAscending).unwrap();
        match intent {
            CommandIntent::ApplyOutboundUiPreference { request } => {
                assert_eq!(request.expected_revision(), SnapshotRevision::new(3));
                assert_eq!(
                    request.intent(),
                    &OutboundUiPreferenceIntent::SetSortOrder(OutboundSortOrder::LatencyAscending)
                );
            }
            other => panic!("expected a preference intent: {other:?}"),
        }
        assert_eq!(
            sort_intent(&fixture_snapshot(), OutboundSortOrder::Default),
            None,
            "no published preferences, no guessed intent"
        );
    }
}
