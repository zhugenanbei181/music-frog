//! The existing filter's in-flight receipt is not evidence for another Core.

use super::{
    A_DRAFT, APPLY, FIRST, MOUNT, Owner, Published, REPLACEMENT, WAIT, draft, filter_draft,
    open_filter, published, workspace,
};
use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::subscription_filter_result::{FilterReport, SubscriptionFilterApplied};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::App;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentRevision, ProfileSidecarRevision,
};
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Size, px};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::oneshot;

const A_PENDING: &str = "text:Saving filter settings…";
const A_REPORT: &str = "text:Filter applied: 7/11 nodes passed, 0 renamed, 0 deduplicated";

struct HeldOwner {
    inner: Owner,
    release: Mutex<Option<oneshot::Receiver<()>>>,
    returned: AtomicBool,
}

fn a_intent() -> CommandIntent {
    CommandIntent::SaveSubscriptionFilter {
        workspace_identity: workspace(),
        filter: filter_draft(A_DRAFT),
    }
}

#[async_trait]
impl NshHost for HeldOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        self.inner.read_snapshot().await
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the real Apply gesture must have a rendered scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        {
            let mut state = self.inner.0.lock().unwrap();
            assert_eq!(scope, state.snapshot.core.scope());
            assert_eq!(intent, a_intent());
            state.attempts.push((scope, intent));
        }
        let release = self.release.lock().unwrap().take().expect("one A request");
        release
            .await
            .map_err(|error| PortError::Failed(error.to_string()))?;

        // This is the admitted A result, not a mutation or readback for B.
        let mut applied = workspace();
        applied.sidecar_revision = ProfileSidecarRevision::Present(
            ProfileDocumentRevision::new("synthetic-retired-filter-result").unwrap(),
        );
        self.returned.store(true, Ordering::SeqCst);
        Ok(CommandResult::Produced {
            request_id: RequestId::new(1),
            output: Box::new(CommandOutput::SubscriptionFilterApplied(
                SubscriptionFilterApplied {
                    workspace_identity: applied,
                    report: FilterReport {
                        total_input: 11,
                        passed: 7,
                        ..Default::default()
                    },
                },
            )),
        })
    }
}

#[test]
fn an_admitted_filter_receipt_cannot_paint_the_replacement_core() {
    let _mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
    let (release, held) = oneshot::channel();
    let snapshot = published();
    let a_scope = snapshot.core.scope().unwrap();
    let owner = Arc::new(HeldOwner {
        inner: Owner(Mutex::new(Published {
            snapshot,
            attempts: Vec::new(),
        })),
        release: Mutex::new(Some(held)),
        returned: AtomicBool::new(false),
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(960.0),
    })
    .unwrap();
    app.wait_for("id:shell-side-profiles").unwrap();
    app.press("id:shell-side-profiles").unwrap();
    app.wait_for(FIRST).unwrap();
    open_filter(&mut app);
    draft(&mut app, A_DRAFT);
    app.press(APPLY).unwrap();
    app.wait_for(A_PENDING).unwrap();
    app.wait_until(
        "the A request really reached the synthetic owner",
        WAIT,
        |_| !owner.inner.0.lock().unwrap().attempts.is_empty(),
    )
    .unwrap();
    let only_request = [(Some(a_scope), a_intent())];
    assert_eq!(owner.inner.0.lock().unwrap().attempts, only_request);

    let b_scope = owner.inner.replace_activation();
    app.wait_for(REPLACEMENT).unwrap();
    app.wait_for_gone(FIRST, WAIT).unwrap();
    release.send(()).unwrap();
    app.wait_until("the held typed A result was released under B", WAIT, |_| {
        owner.returned.load(Ordering::SeqCst)
    })
    .unwrap();
    app.wait(Duration::from_millis(100)).unwrap();

    assert!(
        !app.screen().matches(A_REPORT).unwrap(),
        "a typed filter result for A painted a successful Apply under the B card"
    );
    assert!(!app.screen().matches(A_PENDING).unwrap());
    let state = owner.inner.0.lock().unwrap();
    assert_eq!(
        state.attempts, only_request,
        "no automatic retry or B write"
    );
    assert_eq!(state.snapshot.core.scope(), Some(b_scope));
    let card = &state
        .snapshot
        .pages
        .profiles
        .data
        .as_ref()
        .unwrap()
        .profiles[0];
    assert_eq!(card.filter_source, Ok(workspace()));
    assert!(card.filter.is_empty());
}
