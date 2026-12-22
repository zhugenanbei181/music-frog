//! The surface's only state: the host's latest snapshot and the typed
//! intents the user asks for go through the functions here. Pages read and
//! change it only through these functions. A global is per surface, so each
//! headless test has its own.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::core_capabilities::{
    CapabilityAccess, CoreCapabilityStatus, CoreOperation,
};
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;
use lurker_core_contract::redact::redact_line;
use lurker_core_ports::error::PortError;
use lurker_core_ports::profile_document_codec::ProfileDocumentSnippetOutcome;
use nsh_core::prelude::*;
use std::future::Future;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// One pure editor snippet splice request sent to the installed host.
///
/// The caret line is one-based and its column counts characters, matching
/// the document codec port; a surface converts its widget caret into this
/// shape and the owner owns the splice and its local validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileSnippetRequest {
    pub identity: ProfileDocumentIdentity,
    pub content: String,
    pub snippet_id: String,
    pub line: usize,
    pub column: usize,
}

/// The host half of the surface: what the desktop composition injects.
///
/// The NSH binary installs one before mounting; headless tests install a
/// fake. A surface with no host installed renders the unobserved state and
/// refuses commands with `Unsupported` rather than inventing a fact.
#[async_trait]
pub trait NshHost: Send + Sync {
    /// Read the canonical snapshot. The host owns every business fact in it.
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError>;
    /// Submit one typed intent. The host owns its execution and readback.
    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError>;

    /// Desktop compares this rendered scope with the live session binding.
    /// Mobile bridges that already fence their requests may use submit.
    /// Return an actual owner result intact, including a refusal and its ID.
    /// After submission, a missing result is not an owner refusal: the
    /// command may already have changed the document or its history.
    async fn submit_rendered(
        &self,
        _scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submit(intent).await
    }

    /// Splice one shared editor snippet into an editor buffer at the
    /// character-based caret through the owner's configured document codec.
    /// Pure: must never touch profile storage or a running runtime. Hosts
    /// without this pure codec path fail closed.
    async fn insert_profile_snippet(
        &self,
        _request: ProfileSnippetRequest,
    ) -> Result<ProfileDocumentSnippetOutcome, PortError> {
        Err(PortError::unsupported(
            Capability::Profiles,
            "profile editor snippets",
        ))
    }
}

/// The host slot plus the latest published snapshot, held behind one signal
/// so a page binding re-renders exactly when the host publishes.
#[derive(Clone, Default)]
pub struct NshHostState {
    host: Option<Arc<dyn NshHost>>,
    snapshot: Option<SurfaceSnapshot>,
}

impl NshHostState {
    /// The surface identity this host publishes. A snapshot authored for a
    /// different surface is refused at publish time; rendering it would put
    /// another surface's name on this window.
    pub const SURFACE: SurfaceKind = crate::SURFACE;

    pub fn new(host: Arc<dyn NshHost>) -> Self {
        Self {
            host: Some(host),
            snapshot: None,
        }
    }

    fn host(&self) -> Option<Arc<dyn NshHost>> {
        self.host.clone()
    }

    fn set_snapshot(&mut self, snapshot: SurfaceSnapshot) {
        debug_assert_eq!(snapshot.surface, Self::SURFACE);
        self.snapshot = Some(snapshot);
    }
}

fn state() -> Signal<NshHostState> {
    global::<NshHostState>()
}

/// Installs the host the desktop composition injects. Called once, before
/// the root mounts; a second install replaces the first, which is how a
/// headless test swaps fakes.
pub fn install_host(host: Arc<dyn NshHost>) {
    state().set(NshHostState::new(host));
    clear_notice();
}

/// The host queued from a non-engine thread (the binary's `main`).
/// Signals live on the engine thread, so `main` cannot install directly;
/// it queues here and the root component installs on the engine thread.
static QUEUED_HOST: Mutex<Option<Arc<dyn NshHost>>> = Mutex::new(None);

/// Queues the host for installation on the engine thread. Safe to call
/// from any thread before the app runs; a second queue replaces the first.
pub fn queue_host(host: Arc<dyn NshHost>) {
    *QUEUED_HOST.lock().unwrap() = Some(host);
}

/// Takes the queued host, installs it and kicks off the first snapshot
/// read. Runs inside the root component's effect: a no-op once no host
/// is queued, so headless starts without one stay unobserved.
pub(crate) fn install_queued_host() {
    let Some(host) = QUEUED_HOST.lock().unwrap().take() else {
        return;
    };
    install_host(host);
    // NSH cancels this task with its root. Poll only the host's mirror,
    // never the network. Await each sample instead of stacking timer jobs.
    spawn(async move {
        loop {
            let _ = refresh().await;
            timer(Duration::from_millis(500)).await;
        }
    });
}

/// Publishes the host's latest snapshot. Anything authored for another
/// surface is dropped with a warning: the surface never renders a foreign
/// read model under its own name.
pub fn publish_snapshot(snapshot: SurfaceSnapshot) {
    if snapshot.surface != NshHostState::SURFACE {
        log::warn!(
            "nsh surface: dropping a snapshot authored for {:?}; this surface is {:?}",
            snapshot.surface,
            NshHostState::SURFACE
        );
        return;
    }
    if !state().with_untracked(|s| s.snapshot.as_ref() == Some(&snapshot)) {
        state().update(|state| state.set_snapshot(snapshot));
    }
}

/// The latest published snapshot, tracked where it is read.
pub fn snapshot() -> Option<SurfaceSnapshot> {
    state().with(|state| state.snapshot.clone())
}

/// Project a small field without cloning the entire logs and metrics tree.
pub(crate) fn read<T>(project: impl FnOnce(Option<&SurfaceSnapshot>) -> T) -> T {
    state().with(|s| project(s.snapshot.as_ref()))
}

/// The installed surface host and a live observed Core activation. A missing
/// activation may be transient and is not a replacement surface host.
pub(crate) fn observed_host_scope() -> Option<(Weak<dyn NshHost>, Option<CoreScope>)> {
    use lurker_core_contract::page::SurfaceOrigin;

    state().with(|state| {
        let host = Arc::downgrade(state.host.as_ref()?);
        let scope = state
            .snapshot
            .as_ref()
            .filter(|snapshot| snapshot.origin == SurfaceOrigin::Live)
            .and_then(|snapshot| snapshot.core.scope());
        Some((host, scope))
    })
}

/// Project the current editor fact and its host/scope as one observation.
pub(crate) fn editor_draft_origin<T>(
    project: impl FnOnce(&SurfaceSnapshot) -> Option<T>,
) -> Option<(Weak<dyn NshHost>, CoreScope, T)> {
    state().with(|state| {
        let host = Arc::downgrade(state.host.as_ref()?);
        let snapshot = state.snapshot.as_ref()?;
        Some((host, snapshot.core.scope()?, project(snapshot)?))
    })
}

/// The snapshot's language preference, or the product default
/// (Simplified Chinese) when no snapshot has been published. Tracked
/// where it is read; pure formatting helpers take the returned locale
/// explicitly instead of reading the signal themselves.
pub(crate) fn locale() -> String {
    read(|snapshot| snapshot.and_then(|s| s.language_settings.preference))
        .map(|preference| preference.as_setting().to_owned())
        .unwrap_or_else(|| "zh-CN".to_owned())
}

/// Resolves one shared-copy key in the snapshot's language, falling
/// back to the product default when no snapshot has been published.
/// Pages render through this so the surface holds no second copy table.
pub fn tr(key: &str) -> String {
    use infiltrator_shared::locales::{Lang, Localizer};
    let locale = locale();
    Lang(&locale).tr(key).into_owned()
}

/// Reads a fresh snapshot from the installed host and publishes it.
/// Without a host this is a typed `Unsupported`, so a caller can show it
/// instead of spinning forever.
pub async fn refresh() -> Result<(), PortError> {
    refresh_snapshot(NoticeDestination::Shell).await
}

async fn refresh_snapshot(notices: NoticeDestination) -> Result<(), PortError> {
    let Some(host) = state().with_untracked(|s| s.host()) else {
        return Err(no_host());
    };
    // A delayed read from the previous host or a superseded request may
    // finish after a post-command read. It must not replace that response.
    let ticket = global::<ReadTicket>();
    let read = Arc::new(());
    ticket.set(ReadTicket(read.clone()));
    let result = host.read_snapshot().await;
    if !current_host(&host) || !ticket.with_untracked(|t| Arc::ptr_eq(&t.0, &read)) {
        return Ok(());
    }
    match result {
        Ok(snapshot) => {
            publish_snapshot(snapshot);
            if notices == NoticeDestination::Shell
                && matches!(notice().get_untracked(), Notice::Read(_))
            {
                clear_notice();
            }
            Ok(())
        }
        Err(error) => {
            if notices == NoticeDestination::Shell
                && !matches!(notice().get_untracked(), Notice::Command(_))
            {
                notice().set(Notice::Read(safe_reason(&error)));
            }
            Err(error)
        }
    }
}

#[derive(Default)]
struct ReadTicket(Arc<()>);

fn current_host(host: &Arc<dyn NshHost>) -> bool {
    state().with_untracked(|s| s.host.as_ref().is_some_and(|h| Arc::ptr_eq(host, h)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoticeDestination {
    Shell,
    Local,
}

#[derive(Clone, Default)]
enum Notice {
    #[default]
    Clear,
    Read(String),
    Command(String),
}

fn notice() -> Signal<Notice> {
    global::<Notice>()
}

pub(crate) fn clear_notice() {
    notice().set(Notice::Clear);
}

pub(crate) fn notice_line() -> Option<String> {
    notice().with(|n| match n {
        Notice::Clear => None,
        Notice::Read(line) | Notice::Command(line) => Some(line.clone()),
    })
}

fn safe_reason(error: &PortError) -> String {
    let message = match error {
        PortError::Rejected(failure) => failure.message.clone(),
        other => other.to_string(),
    };
    redact_line(&message, &[]).chars().take(300).collect()
}

/// The UI can only advertise operations in the current engine's published
/// matrix. This is an affordance, not a substitute for owner authorization.
pub(crate) fn capability(
    snapshot: &SurfaceSnapshot,
    operation: CoreOperation,
) -> Option<CapabilityAccess> {
    let identity = snapshot.core.identity.as_ref()?;
    let page = &snapshot.core_capability_snapshot;
    let matrix = page.data.as_ref()?;
    if !matches!(page.status, PageStatus::Ready)
        || matrix.scope.engine_id != identity.engine
        || matrix.scope.host != snapshot.capabilities.host
    {
        return None;
    }
    match &matrix.resolution(operation)?.status {
        CoreCapabilityStatus::Available { access, .. } => Some(*access),
        _ => None,
    }
}

/// Lock at gesture time, not after the first async poll. The same latch can
/// guard mutually exclusive actions (e.g. rollback vs. checking updates).
pub(crate) fn run_once(busy: Signal<bool>, intent: CommandIntent) {
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    let command = dispatch(intent);
    spawn(async move {
        let _ = command.await;
        busy.set(false);
    });
}

/// Normalize host refusals before any view reducer sees a "success".
/// A failed follow-up read does not turn a completed write into a retry.
pub fn dispatch(intent: CommandIntent) -> impl Future<Output = Result<CommandResult, PortError>> {
    dispatch_with_notices(intent, NoticeDestination::Shell)
}

/// Ask the installed host to splice one shared snippet into an editor
/// buffer. Pure: no snapshot refresh or storage write is requested.
pub(crate) fn insert_profile_snippet(
    request: ProfileSnippetRequest,
) -> impl Future<Output = Result<ProfileDocumentSnippetOutcome, PortError>> {
    let host = state().with_untracked(|state| state.host());
    async move {
        let host = host.ok_or_else(no_host)?;
        if !current_host(&host) {
            return Err(retired_host());
        }
        let result = host.insert_profile_snippet(request).await;
        if !current_host(&host) {
            return Err(retired_host());
        }
        result
    }
}

/// Import failures can include private URLs or file paths. Keep the usual
/// rendered scope and readback, but leave all shell notices untouched.
pub(crate) fn dispatch_profile_import(
    intent: CommandIntent,
) -> impl Future<Output = Result<CommandResult, PortError>> {
    dispatch_with_notices(intent, NoticeDestination::Local)
}

fn dispatch_with_notices(
    intent: CommandIntent,
    notices: NoticeDestination,
) -> impl Future<Output = Result<CommandResult, PortError>> {
    let (host, scope) = state().with_untracked(|s| {
        (
            s.host(),
            s.snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.core.scope()),
        )
    });
    async move {
        let Some(host) = host else {
            let error = no_host();
            if notices == NoticeDestination::Shell {
                notice().set(Notice::Command(safe_reason(&error)));
            }
            return Err(error);
        };
        let result = submit(&host, scope, intent).await;
        if !current_host(&host) {
            return Err(retired_host());
        }
        if notices == NoticeDestination::Shell {
            if let Err(error) = &result {
                notice().set(Notice::Command(safe_reason(error)));
            } else {
                clear_notice();
            }
        }
        let _ = refresh_snapshot(notices).await;
        if !current_host(&host) {
            return Err(retired_host());
        }
        result
    }
}

async fn submit(
    host: &Arc<dyn NshHost>,
    scope: Option<CoreScope>,
    intent: CommandIntent,
) -> Result<CommandResult, PortError> {
    if !current_host(host) {
        return Err(retired_host());
    }
    match host.submit_rendered(scope, intent).await {
        Ok(CommandResult::Rejected { failure, .. }) => Err(PortError::Rejected(failure)),
        other => other,
    }
}

fn retired_host() -> PortError {
    PortError::Rejected(Failure::new(
        ErrorCode::InvalidState,
        "The command belongs to a previous surface host",
        false,
    ))
}

pub mod host_reply;

/// The only custom-node draft fields a surface may submit. The application
/// owner refuses every other key; keeping the same closed set here prevents
/// a surface from offering a write the owner cannot accept.
pub const EDITABLE_PROTOCOL_FIELDS: [&str; 4] =
    ["dialer-proxy", "ca-path", "ca-str", "ca-fingerprint"];

pub(crate) mod local;

/// Acknowledgments are not typed outputs. Validate a page-owned receipt
/// against the original reviewed intent before allowing it to drive the UI.
pub(crate) fn dispatch_local_output(
    scope: CoreScope,
    intent: CommandIntent,
) -> impl Future<Output = Result<CommandOutput, Failure>> {
    let command = local::dispatch_local(scope, intent.clone());
    async move { validated_output(command.await?, &intent) }
}

fn validated_output(
    result: CommandResult,
    intent: &CommandIntent,
) -> Result<CommandOutput, Failure> {
    match result {
        CommandResult::Produced { output, .. } => {
            output.validate_for(intent)?;
            Ok(*output)
        }
        _ => Err(Failure::new(
            ErrorCode::NotReady,
            "command produced no output",
            true,
        )),
    }
}

/// Operations that require a receipt must not accept an acknowledgement
/// or the result of another operation as that receipt.
pub(crate) fn dispatch_output(
    intent: CommandIntent,
) -> impl Future<Output = Result<CommandOutput, Failure>> {
    let command = dispatch_output_terminal(intent);
    async move { command.await.map_err(OutputFailure::into_failure) }
}

/// A rejected write differs from a missing, mismatched or unavailable receipt.
pub(crate) enum OutputFailure {
    Rejected(Failure),
    Unconfirmed(Failure),
}

impl OutputFailure {
    pub(crate) fn into_failure(self) -> Failure {
        match self {
            Self::Rejected(failure) | Self::Unconfirmed(failure) => failure,
        }
    }
}

pub(crate) fn dispatch_output_terminal(
    intent: CommandIntent,
) -> impl Future<Output = Result<CommandOutput, OutputFailure>> {
    // Capture the same host fence as dispatch(), before the task can yield.
    let command = dispatch(intent.clone());
    async move {
        let checked = match command.await {
            Ok(result) => validated_output(result, &intent),
            Err(PortError::Rejected(failure)) => return Err(OutputFailure::Rejected(failure)),
            Err(error) => {
                return Err(OutputFailure::Unconfirmed(Failure::new(
                    ErrorCode::NotReady,
                    safe_reason(&error),
                    true,
                )));
            }
        };
        if let Err(failure) = &checked {
            notice().set(Notice::Command(safe_reason(&PortError::Rejected(
                failure.clone(),
            ))));
        }
        checked.map_err(OutputFailure::Unconfirmed)
    }
}

/// A rejected editor write needs a fresh read of the same owner's verified
/// workspace, not the cached Ready snapshot left behind by a failed refresh.
/// This check does not publish a second snapshot, post a notice or dispatch.
pub(crate) async fn confirm_editor_draft_readback(
    host: &Weak<dyn NshHost>,
    scope: &CoreScope,
    staged_revision: u64,
    same_workspace: impl Fn(&SurfaceSnapshot) -> bool,
) -> bool {
    let Some(host) = host.upgrade().filter(current_host) else {
        return false;
    };
    let matches = |snapshot: &SurfaceSnapshot| {
        snapshot.surface == NshHostState::SURFACE
            && snapshot.core.scope().as_ref() == Some(scope)
            && snapshot.core.failure.is_none()
            && same_workspace(snapshot)
    };
    let live_revision = || {
        state().with_untracked(|state| {
            if !state
                .host
                .as_ref()
                .is_some_and(|live| Arc::ptr_eq(&host, live))
            {
                return None;
            }
            let snapshot = state.snapshot.as_ref()?;
            matches(snapshot).then_some(snapshot.revision)
        })
    };

    // Desktop produces a mirror every 700 ms and NSH observes it on its
    // own 500 ms poll. Await a real publication, not just a fixed delay.
    // The wait only inspects the local signal; it issues no owner reads.
    use nsh_core::time::now;
    let deadline = now() + Duration::from_millis(1500);
    loop {
        let Some(revision) = live_revision().filter(|revision| *revision >= staged_revision) else {
            return false;
        };
        if revision > staged_revision {
            break;
        }
        let at = now();
        if at >= deadline {
            return false;
        }
        timer_until((at + Duration::from_millis(100)).min(deadline)).await;
    }

    let ticket = global::<ReadTicket>();
    let read = ticket.with_untracked(|t| t.0.clone());
    let Ok(fresh) = host.read_snapshot().await else {
        return false;
    };
    current_host(&host)
        && ticket.with_untracked(|t| Arc::ptr_eq(&t.0, &read))
        && fresh.revision > staged_revision
        && matches(&fresh)
        && live_revision().is_some_and(|revision| fresh.revision >= revision)
}

fn no_host() -> PortError {
    PortError::Failed("no host installed on the NSH surface".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::command::{CommandIntent, RequestId};
    use infiltrator_contract::profile_import::ProfileImportNetworkPolicy;
    use infiltrator_contract::subscription_import::SubscriptionImportChannel;
    use infiltrator_contract::surface::HostKind;
    use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
    use nsh_core::element::Runtime;
    use std::sync::Mutex;
    use tokio::runtime::Builder;
    use tokio::sync::Notify;
    use tokio::time::timeout;

    struct FakeHost {
        submitted: Mutex<Vec<CommandIntent>>,
        rendered_scopes: Mutex<Vec<Option<CoreScope>>>,
        snapshot_surface: Mutex<SurfaceKind>,
    }

    impl Default for FakeHost {
        fn default() -> Self {
            Self {
                submitted: Mutex::new(Vec::new()),
                rendered_scopes: Mutex::new(Vec::new()),
                snapshot_surface: Mutex::new(SurfaceKind::NshDesktop),
            }
        }
    }

    #[async_trait]
    impl NshHost for FakeHost {
        async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
            let surface = *self.snapshot_surface.lock().unwrap();
            Ok(SurfaceSnapshot::unavailable(
                surface,
                HostKind::Desktop,
                Failure::unsupported("fake host snapshot"),
            ))
        }

        async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
            self.submitted.lock().unwrap().push(intent);
            Ok(CommandResult::Completed {
                request_id: RequestId(1),
            })
        }

        async fn submit_rendered(
            &self,
            scope: Option<CoreScope>,
            intent: CommandIntent,
        ) -> Result<CommandResult, PortError> {
            self.rendered_scopes.lock().unwrap().push(scope);
            self.submit(intent).await
        }
    }

    #[test]
    fn profile_import_preserves_optional_scope_readback_and_an_unrelated_notice() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let host = Arc::new(FakeHost::default());
        install_host(host.clone());
        let intent = CommandIntent::ImportSubscription {
            profile_id: "synthetic".into(),
            channel: SubscriptionImportChannel::Clipboard,
            source: String::new(),
            network_policy: ProfileImportNetworkPolicy::Direct,
        };
        let command = dispatch_profile_import(intent.clone());
        let unrelated = "An unrelated command's notice";
        notice().set(Notice::Command(unrelated.into()));

        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        assert!(matches!(
            runtime.block_on(command),
            Ok(CommandResult::Completed { .. })
        ));
        assert_eq!(*host.rendered_scopes.lock().unwrap(), [None]);
        assert_eq!(*host.submitted.lock().unwrap(), [intent]);
        assert!(snapshot().is_some(), "the import still refreshes its owner");
        assert_eq!(notice_line().as_deref(), Some(unrelated));
    }

    #[test]
    fn retired_host_is_not_called_and_missing_receipts_are_visible() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let first = Arc::new(FakeHost::default());
        let second = Arc::new(FakeHost::default());
        install_host(first.clone());
        let command = dispatch(CommandIntent::StartCore);
        install_host(second.clone());
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        assert!(runtime.block_on(command).is_err());
        assert!(first.submitted.lock().unwrap().is_empty());
        assert!(second.submitted.lock().unwrap().is_empty());
        let result = runtime.block_on(dispatch_output(CommandIntent::PrepareLogExport));
        assert!(
            result.is_err(),
            "a plain Completed is not an export receipt"
        );
        assert!(notice_line().is_some());
        runtime
            .block_on(dispatch(CommandIntent::StartCore))
            .unwrap();
        assert!(notice_line().is_none());
    }

    struct DelayedHost {
        submitted: Notify,
        release: Notify,
    }

    #[async_trait]
    impl NshHost for DelayedHost {
        async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
            Ok(scoped_snapshot("retired"))
        }

        async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
            self.submitted.notify_one();
            self.release.notified().await;
            Ok(CommandResult::Completed {
                request_id: RequestId(1),
            })
        }
    }

    fn scoped_snapshot(instance: &str) -> SurfaceSnapshot {
        let mut s = SurfaceSnapshot::unavailable(
            NshHostState::SURFACE,
            HostKind::Desktop,
            Failure::unsupported("scope fence test host"),
        );
        s.core.identity = Some(CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new(instance).unwrap(),
            None,
        ));
        s.core.generation = 9;
        s
    }

    #[test]
    fn local_dispatch_discards_a_replaced_host_terminal_even_when_request_ids_repeat() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let first = Arc::new(DelayedHost {
            submitted: Notify::new(),
            release: Notify::new(),
        });
        let second = Arc::new(FakeHost::default());
        install_host(first.clone());
        let previous = scoped_snapshot("retired");
        let previous_scope = previous.core.scope().unwrap();
        publish_snapshot(previous);
        let command = local::dispatch_local(previous_scope.clone(), CommandIntent::StartCore);
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let replace = async {
                first.submitted.notified().await;
                install_host(second.clone());
                let current = scoped_snapshot("current");
                let current_scope = current.core.scope().unwrap();
                publish_snapshot(current);
                let stale = local::dispatch_local(previous_scope, CommandIntent::StartCore).await;
                assert!(matches!(
                    stale,
                    Err(Failure {
                        code: ErrorCode::InvalidState,
                        ..
                    })
                ));
                assert!(second.submitted.lock().unwrap().is_empty());
                assert_eq!(
                    local::dispatch_local(current_scope, CommandIntent::StopCore)
                        .await
                        .unwrap(),
                    CommandResult::Completed {
                        request_id: RequestId(1)
                    },
                );
                first.release.notify_one();
            };
            let (retired, ()) = timeout(Duration::from_secs(3), async {
                tokio::join!(command, replace)
            })
            .await
            .expect("both owner requests must settle");
            assert!(matches!(
                retired,
                Err(Failure {
                    code: ErrorCode::InvalidState,
                    ..
                })
            ));
            assert!(
                notice_line().is_none(),
                "an old terminal must not post a notice"
            );
        });
    }

    #[test]
    fn a_snapshot_for_another_surface_is_refused() {
        // Signals exist only inside a reactive runtime; enter one the way
        // the engine thread does, then drive the async surface from a
        // current-thread runtime so signal reads stay on this thread.
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let fake = Arc::new(FakeHost::default());
        *fake.snapshot_surface.lock().unwrap() = SurfaceKind::SlintDesktop;
        install_host(fake.clone() as Arc<dyn NshHost>);
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            refresh().await.unwrap();
            assert!(
                snapshot().is_none(),
                "a Slint-authored snapshot must not render here"
            );
        });

        *fake.snapshot_surface.lock().unwrap() = SurfaceKind::NshDesktop;
        runtime.block_on(async {
            refresh().await.unwrap();
            assert_eq!(snapshot().unwrap().surface, SurfaceKind::NshDesktop);
            dispatch(CommandIntent::StartCore).await.unwrap();
        });
        assert_eq!(
            fake.submitted.lock().unwrap().len(),
            1,
            "the typed intent reaches the host exactly once"
        );
    }
}
