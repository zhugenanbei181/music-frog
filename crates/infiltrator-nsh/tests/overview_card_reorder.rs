//! test-intent: behavior
//! Drive the mounted NSH Overview card reorder controls against a synthetic
//! owner: an owner rejection must put the refusal in the shell notice and
//! keep the published order untouched until an accepted move reads back.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::overview_layout::{
    OverviewCardKind, OverviewCardMoveDirection, OverviewLayoutSnapshot,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const DOWN_TRAFFIC: &str = "id:overview-card-down-traffic";
const NOTICE: &str = "text:/fixture overview move refused/";
const DEFAULT: [&str; 6] = [
    "traffic",
    "metrics",
    "active_exit",
    "public_ip",
    "topology",
    "quota",
];

#[derive(Clone)]
enum Reply {
    Accept,
    Reject(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    reply: Mutex<Reply>,
}

impl Owner {
    fn accept(&self) {
        *self.reply.lock().unwrap() = Reply::Accept;
    }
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
        self.submitted
            .lock()
            .unwrap()
            .push((scope.clone(), intent.clone()));
        let mut snapshot = self.snapshot.lock().unwrap();
        assert_eq!(scope, snapshot.core.scope());
        let CommandIntent::MoveOverviewCard { kind, direction } = intent else {
            panic!("the reorder control must only move a card, got {intent:?}");
        };
        if let Reply::Reject(failure) = &*self.reply.lock().unwrap() {
            return Ok(CommandResult::Rejected {
                request_id: RequestId(snapshot.revision),
                failure: failure.clone(),
            });
        }
        let mut layout = snapshot.overview_layout.clone();
        assert!(layout.move_card(kind, direction));
        snapshot.overview_layout = layout.clone();
        snapshot.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision),
            output: Box::new(CommandOutput::OverviewLayoutApplied(layout)),
        })
    }
}

fn fixture(reply: Reply) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic Overview reorder owner"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("overview-reorder-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 8;
    snapshot.core.failure = None;
    snapshot.overview_layout = OverviewLayoutSnapshot::default();
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        reply: Mutex::new(reply),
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

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = Size {
        width: px(1100.),
        height: px(900.),
    };
    let mut app = Headless::start(config).unwrap();
    wait_ready(&mut app);
    app.wait_for(DOWN_TRAFFIC).unwrap();
    app.wait_until("the owner card order is painted", WAIT, |screen| {
        drawn_cards(screen) == DEFAULT
    })
    .unwrap();
    app
}

fn wait_for_order(app: &mut Headless, expected: &[&str]) {
    app.wait_until("the owner card order is painted", WAIT, |screen| {
        drawn_cards(screen) == expected
    })
    .unwrap_or_else(|error| panic!("{error}; painted cards: {:?}", drawn_cards(app.screen())));
}

#[test]
fn mounted_overview_refused_card_move_keeps_the_published_order_and_shows_the_notice() {
    let owner = fixture(Reply::Reject(Failure::new(
        ErrorCode::Network,
        "fixture overview move refused",
        true,
    )));
    let expected_scope = owner.snapshot.lock().unwrap().core.scope();
    let mut app = start(owner.clone());

    app.press(DOWN_TRAFFIC).unwrap();
    app.wait_until("the owner received the refused move", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[0].0, expected_scope);
        assert_eq!(
            calls[0].1,
            CommandIntent::MoveOverviewCard {
                kind: OverviewCardKind::Traffic,
                direction: OverviewCardMoveDirection::Down,
            }
        );
    }
    app.wait_for(NOTICE).unwrap();
    wait_for_order(&mut app, &DEFAULT);
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);

    owner.accept();
    app.press(DOWN_TRAFFIC).unwrap();
    app.wait_until("the owner received the retried move", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    app.wait_for_gone(NOTICE, WAIT).unwrap();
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
    assert_eq!(owner.submitted.lock().unwrap().len(), 2);
}
