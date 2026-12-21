//! test-intent: behavior
//! Drive the mounted NSH Proxies group headers through the owner's published
//! expansion preferences and inventory refresh. Only a synthetic owner:
//! no node, controller or network is involved.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::details::OutboundSnapshot;
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundGroupVisibility, OutboundInventorySnapshot, OutboundInventoryState,
    OutboundSelectionSet, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundGroupExpansion, OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot,
    OutboundUiPreferencesValues,
};
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const NAV: &str = "id:shell-side-proxies";
type Expansion = (SnapshotRevision, OutboundId, OutboundGroupExpansion);

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn ids(names: &[&str]) -> Vec<OutboundId> {
    names.iter().map(|id| outbound(id)).collect()
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<Expansion>>,
}

impl Owner {
    fn observe(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
    }
}

fn inventory(
    scope: CoreScope,
    revision: u64,
    groups: &[(&str, &[&str])],
) -> OutboundInventorySnapshot {
    let mut names: Vec<&str> = Vec::new();
    for &(group, members) in groups {
        if !names.contains(&group) {
            names.push(group);
        }
        for &member in members {
            if !names.contains(&member) {
                names.push(member);
            }
        }
    }
    let entries = names
        .into_iter()
        .map(|name| OutboundSnapshot {
            id: outbound(name),
            display_name: Some(name.into()),
        })
        .collect();
    let collections = groups
        .iter()
        .map(|&(group, members)| OutboundSelectionSet {
            id: outbound(group),
            member_ids: ids(members),
            hidden: OutboundGroupVisibility::Visible,
            availability: SelectionAvailability::Selectable,
            selection: OutboundSelectionState::Ready {
                selected: outbound(members[0]),
            },
            preferred: Default::default(),
        })
        .collect();
    OutboundInventorySnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries,
            collections,
        },
    )
    .unwrap()
}

fn fixture(groups: &[(&str, &[&str])], collapsed: &[&str]) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic owner"),
    );
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("proxies-group-expanded-fixture").unwrap(),
        None,
    ));
    snapshot.core.session_token = Some(SessionToken::new(42));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(inventory(scope.clone(), 17, groups));
    snapshot.outbound_ui_preferences = PageData::ready(
        OutboundUiPreferencesSnapshot::new(
            scope,
            SnapshotRevision::new(11),
            OutboundUiPreferencesValues {
                collapsed_group_ids: ids(collapsed),
                ..Default::default()
            },
        )
        .unwrap(),
    );
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("group expansion bypassed the rendered Core scope")
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::ApplyOutboundUiPreference { request } = intent else {
            panic!("expected a typed group preference write, got {intent:?}");
        };
        let (group_id, expansion) = match request.intent() {
            OutboundUiPreferenceIntent::SetGroupExpansion {
                group_id,
                expansion,
            } => (group_id.clone(), expansion.clone()),
            other => panic!("expected SetGroupExpansion, received {other:?}"),
        };
        {
            let current = self.snapshot.lock().unwrap();
            assert_eq!(current.core.scope(), rendered);
            assert_eq!(
                current
                    .outbound_ui_preferences
                    .data
                    .as_ref()
                    .unwrap()
                    .revision(),
                request.expected_revision()
            );
        }
        self.submitted.lock().unwrap().push((
            request.expected_revision(),
            group_id.clone(),
            expansion.clone(),
        ));
        let mut current = self.snapshot.lock().unwrap();
        let scope = current.core.scope().unwrap();
        let mut values = OutboundUiPreferencesValues::default();
        if expansion == OutboundGroupExpansion::Collapsed {
            values.collapsed_group_ids = vec![group_id];
        }
        let readback = OutboundUiPreferencesSnapshot::new(
            scope,
            SnapshotRevision::new(request.expected_revision().value() + 1),
            values,
        )
        .unwrap();
        current.outbound_ui_preferences = PageData::ready(readback.clone());
        current.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(current.revision),
            output: Box::new(CommandOutput::OutboundUiPreferencesApplied(readback)),
        })
    }
}

fn mount(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(780.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(NAV).unwrap();
    app.press(NAV).unwrap();
    app.wait_for("id:proxies-rows").unwrap();
    app
}

#[test]
fn mounted_proxies_group_toggle_expands_and_collapses_through_the_owner() {
    let owner = fixture(&[("alpha", &["m1", "m2"])], &["alpha"]);
    let mut app = mount(owner.clone());
    app.wait_for("id:proxies-group-title-alpha").unwrap();
    app.wait_for("text:Expand").unwrap();
    assert!(!app.screen().matches("id:proxies-member-alpha-m1").unwrap());
    assert!(!app.screen().matches("id:proxies-member-alpha-m2").unwrap());

    app.press("text:Expand").unwrap();
    app.wait_until("the owner received the expand intent", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        let (revision, group, expansion) = calls[0].clone();
        assert_eq!(revision, SnapshotRevision::new(11));
        assert_eq!(group, outbound("alpha"));
        assert_eq!(expansion, OutboundGroupExpansion::Expanded);
    }
    app.wait_for("id:proxies-member-alpha-m1").unwrap();
    app.wait_for("id:proxies-member-alpha-m2").unwrap();
    app.wait_for("text:Collapse").unwrap();

    app.press("text:Collapse").unwrap();
    app.wait_until("the owner received the collapse intent", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        let (revision, group, expansion) = calls[1].clone();
        assert_eq!(revision, SnapshotRevision::new(12));
        assert_eq!(group, outbound("alpha"));
        assert_eq!(expansion, OutboundGroupExpansion::Collapsed);
    }
    app.wait_for_gone("id:proxies-member-alpha-m1", WAIT)
        .unwrap();
    app.wait_for_gone("id:proxies-member-alpha-m2", WAIT)
        .unwrap();
    app.wait_for_gone("text:Collapse", WAIT).unwrap();
    app.wait_for("text:Expand").unwrap();
}

#[test]
fn mounted_proxies_group_list_tracks_owner_added_and_removed_groups() {
    let owner = fixture(&[("alpha", &["m1"])], &[]);
    let mut app = mount(owner.clone());
    app.wait_for("id:proxies-group-title-alpha").unwrap();
    app.wait_for("id:proxies-member-alpha-m1").unwrap();

    owner.observe(|snapshot| {
        let scope = snapshot.core.scope().unwrap();
        snapshot.outbound_inventory = PageData::ready(inventory(
            scope,
            18,
            &[("alpha", &["m1"]), ("beta", &["m2"])],
        ));
        snapshot.revision += 1;
    });
    app.run_for(Duration::from_millis(1200)).unwrap();
    app.wait_for("id:proxies-group-title-beta").unwrap();
    app.wait_for("id:proxies-member-beta-m2").unwrap();
    app.wait_for("id:proxies-group-title-alpha").unwrap();

    owner.observe(|snapshot| {
        let scope = snapshot.core.scope().unwrap();
        snapshot.outbound_inventory = PageData::ready(inventory(scope, 19, &[("beta", &["m2"])]));
        snapshot.revision += 1;
    });
    app.run_for(Duration::from_millis(1200)).unwrap();
    app.wait_for_gone("id:proxies-group-title-alpha", WAIT)
        .unwrap();
    app.wait_for_gone("id:proxies-member-alpha-m1", WAIT)
        .unwrap();
    app.wait_for("id:proxies-group-title-beta").unwrap();
    app.wait_for("id:proxies-member-beta-m2").unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}
