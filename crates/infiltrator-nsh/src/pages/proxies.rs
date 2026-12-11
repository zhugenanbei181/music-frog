//! The Proxies page: proxy groups and their members from the host's
//! outbound inventory and details snapshots. Selection is a typed
//! `SelectOutbound` intent fenced to the inventory revision the user
//! saw; nothing here derives a second selection truth. Batch latency
//! probing uses the owner's published probe settings fenced to the
//! same inventory revision, and its button appears only when that
//! intent can be constructed.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::runtime_settings::RuntimeProbeSettingsState;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::proxies_page_model::proxy_protocol_chip;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::outbound::details::{OutboundObservation, OutboundProtocolObservation};
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundInventoryState, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::probe::{
    OutboundProbeBatchScope, OutboundProbeConcurrency, OutboundSelectionRequest,
    ProbeOutboundBatchRequest,
};
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn proxies() -> NavPage {
    let heading = store::tr("nav_proxies");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    let can_probe = computed(move || {
        let snapshot = store::snapshot();
        snapshot.as_ref().and_then(probe_all_intent).is_some()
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
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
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
    let name_of = |id: &OutboundId| -> String {
        entries
            .iter()
            .find(|entry| &entry.id == id)
            .and_then(|entry| entry.display_name.clone())
            .unwrap_or_else(|| id.value().to_owned())
    };
    let mut rows = Vec::new();
    for collection in collections {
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
        let selectable = collection.availability == SelectionAvailability::Selectable;
        for member_id in &collection.member_ids {
            let detail = details.and_then(|details| details.detail(member_id));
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
            let latency = match detail.and_then(|detail| match detail.current_latency_ms {
                OutboundObservation::Observed(ms) if ms > 0 => Some(ms),
                _ => None,
            }) {
                Some(ms) => format!("{ms} ms"),
                None => "—".to_owned(),
            };
            rows.push(Row::Member {
                collection_id: collection.id.clone(),
                outbound_id: member_id.clone(),
                label: format!("{} · {chip} · {latency}", name_of(member_id)),
                selected: matches!(&collection.selection, OutboundSelectionState::Ready { selected } if selected == member_id),
                selectable,
                revision: inventory.revision(),
            });
        }
    }
    rows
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
    use lurker_core_contract::outbound::probe::OutboundSelectionIntent;
    use lurker_core_contract::page::PageData;

    fn engine() -> EngineId {
        EngineId::new("mihomo").unwrap()
    }

    fn outbound(value: &str) -> OutboundId {
        OutboundId::new(engine(), value).unwrap()
    }

    fn fixture_snapshot() -> SurfaceSnapshot {
        let scope = CoreScope {
            identity: CoreIdentity::new(
                engine(),
                CoreInstanceId::new("test-instance").unwrap(),
                None,
            ),
            generation: CoreGeneration::new(1),
            session_token: None,
        };
        let group = outbound("group-auto");
        let node_a = outbound("node-a");
        let node_b = outbound("node-b");
        let inventory = OutboundInventorySnapshot::new(
            scope,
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

    #[test]
    fn rows_carry_group_current_and_member_selection_facts() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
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
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
