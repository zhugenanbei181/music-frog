//! test-intent: behavior
//! Use the mounted NSH Overview arrows and the owner's returned card order.
//! Only a synthetic owner: no core, no network, no real files.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::overview_layout::{
    OverviewCardKind, OverviewCardMoveDirection, OverviewLayoutSnapshot,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const BAND: &str = "id:overview-cards-band";

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the Overview must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let mut snapshot = self.snapshot.lock().unwrap();
        let mut layout = snapshot.overview_layout.clone();
        match &intent {
            CommandIntent::MoveOverviewCard { kind, direction } => {
                assert!(layout.move_card(*kind, *direction));
            }
            CommandIntent::ResetOverviewCardOrder => {
                assert!(!layout.locked);
                layout.reset_to_default();
            }
            CommandIntent::SetOverviewLayoutLock { locked } => {
                assert!(layout.set_locked(*locked));
            }
            other => panic!("unexpected Overview layout command {other:?}"),
        }
        snapshot.overview_layout = layout.clone();
        snapshot.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision),
            output: Box::new(CommandOutput::OverviewLayoutApplied(layout)),
        })
    }
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic Overview layout owner"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("overview-layout-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 7;
    snapshot.core.failure = None;
    snapshot.overview_layout = OverviewLayoutSnapshot::default();
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

fn drawn_cards(screen: &Screen) -> Vec<String> {
    let mut cards: Vec<_> = screen
        .layout_nodes()
        .into_iter()
        .filter(|node| !node.hidden)
        .filter_map(|node| {
            let id = node.test_id?;
            let kind = id.strip_prefix("overview-card-")?;
            if kind.contains('-') {
                return None;
            }
            Some((kind.to_owned(), node.bounds.origin.y.0))
        })
        .collect();
    cards.sort_by(|a, b| a.1.total_cmp(&b.1));
    cards.into_iter().map(|(kind, _)| kind).collect()
}

fn start() -> (Headless, Arc<Owner>) {
    let owner = fixture();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = Size {
        width: px(1100.),
        height: px(900.),
    };
    let app = Headless::start(config).unwrap();
    (app, owner)
}

fn wait_for_order(app: &mut Headless, expected: &[&str]) {
    app.wait_until("the owner card order is painted", WAIT, |screen| {
        drawn_cards(screen) == expected
    })
    .unwrap_or_else(|error| panic!("{error}; painted cards: {:?}", drawn_cards(app.screen())));
}

fn wait_ready(app: &mut Headless) {
    app.wait_until("the owner snapshot is published", WAIT, |screen| {
        screen
            .accessibility(Some("text:锁定卡片布局"))
            .ok()
            .flatten()
            .is_some()
    })
    .unwrap();
}

const DEFAULT: [&str; 6] = [
    "traffic",
    "metrics",
    "active_exit",
    "public_ip",
    "topology",
    "quota",
];

#[test]
fn mounted_overview_moves_cards_only_through_the_owner_readback() {
    let (mut app, owner) = start();
    wait_ready(&mut app);
    wait_for_order(&mut app, &DEFAULT);
    // A boundary move is not offered at all.
    assert!(app.press("id:overview-card-up-traffic").is_err());
    assert!(app.press("id:overview-card-down-quota").is_err());

    app.press("id:overview-card-down-traffic").unwrap();
    app.wait_until("the owner received the move", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        let (scope, intent) = &calls[0];
        let expected = owner.snapshot.lock().unwrap().core.scope();
        assert_eq!(scope.as_ref(), expected.as_ref());
        assert_eq!(
            *intent,
            CommandIntent::MoveOverviewCard {
                kind: OverviewCardKind::Traffic,
                direction: OverviewCardMoveDirection::Down,
            }
        );
    }
    wait_for_order(
        &mut app,
        &[
            "metrics",
            "traffic",
            "active_exit",
            "public_ip",
            "topology",
            "quota",
        ],
    );

    app.press("id:overview-layout-reset").unwrap();
    app.wait_until("the owner received the reset", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[1].1,
        CommandIntent::ResetOverviewCardOrder
    );
    wait_for_order(&mut app, &DEFAULT);
}

#[test]
fn locked_layout_disables_every_move_until_the_owner_unlocks_it() {
    let (mut app, owner) = start();
    wait_ready(&mut app);
    wait_for_order(&mut app, &DEFAULT);
    app.press("id:overview-layout-lock").unwrap();
    app.wait_until("the owner received the lock", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0].1,
        CommandIntent::SetOverviewLayoutLock { locked: true }
    );
    assert!(owner.snapshot.lock().unwrap().overview_layout.locked);
    let lock_label = "id:overview-layout-lock".to_owned();
    app.wait_until("the locked layout is painted", WAIT, |_| {
        owner.snapshot.lock().unwrap().overview_layout.locked
    })
    .unwrap();
    assert!(app.press("id:overview-card-down-traffic").is_err());
    assert!(owner.submitted.lock().unwrap().len() == 1);

    app.press(&lock_label).unwrap();
    app.wait_until("the owner received the unlock", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[1].1,
        CommandIntent::SetOverviewLayoutLock { locked: false }
    );
}

#[test]
fn the_card_band_is_visible_in_the_mounted_overview() {
    let (mut app, _owner) = start();
    app.wait_until("the card band is mounted", WAIT, |screen| {
        screen
            .layout_nodes()
            .iter()
            .any(|node| node.test_id.as_deref() == Some(BAND.trim_start_matches("id:")))
    })
    .unwrap();
}
