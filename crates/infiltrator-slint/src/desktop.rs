use super::age_action::execute_slint_age_action;
use super::*;
use infiltrator_contract::command::CommandResult;
use infiltrator_contract::core_identity::CoreCommandRequest;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_contract::tray_menu::{TrayMenuCapabilities, TrayMenuContext, TraySpec};
use infiltrator_contract::tray_status::{TrayEvent, TrayIconColorMode, TraySupport};
use infiltrator_desktop::product::{
    DesktopProductSession, DesktopProductSessionActionFailure, DesktopProductSessionBinding,
    DesktopProductSessionHandle,
};
use infiltrator_desktop::tray::DesktopTrayHost;
use infiltrator_presentation::tray_projection::build_tray_spec;
use infiltrator_shared::autostart::is_autostart_enabled;
use std::sync::Arc;

struct SlintDesktopTrayHost(DesktopTrayHost);

impl SlintTrayHost for SlintDesktopTrayHost {
    fn push(&self, spec: TraySpec) {
        self.0.push(spec);
    }

    fn drain(&self) -> Vec<TrayEvent> {
        self.0.drain()
    }

    fn support(&self) -> TraySupport {
        self.0.support()
    }
}

struct DesktopProductHost {
    session: DesktopProductSessionHandle,
}

impl SlintProductHost for DesktopProductHost {
    fn surface_kind(&self) -> SurfaceKind {
        SurfaceKind::SlintDesktop
    }

    fn read_snapshot(&self) -> Result<SurfaceSnapshot, Failure> {
        Ok(self.binding()?.surface_pump.current())
    }

    fn execute(
        &self,
        snapshot: Option<&SurfaceSnapshot>,
        action: SlintAction,
    ) -> Result<(), Failure> {
        self.execute_typed(snapshot, action).map(|_| ())
    }

    fn execute_typed(
        &self,
        snapshot: Option<&SurfaceSnapshot>,
        action: SlintAction,
    ) -> Result<CommandOutput, Failure> {
        match action {
            SlintAction::SetAutostart(enabled) => {
                // The registration lives in the operating system, so the
                // typed command asks the host owner to write it. The surface
                // never touches the platform itself.
                let snapshot = snapshot.ok_or_else(no_snapshot)?;
                self.execute_commands(
                    snapshot.core.scope(),
                    [CommandIntent::SetAutostart { enabled }],
                )
            }
            SlintAction::Command(intent) => {
                let snapshot = snapshot.ok_or_else(no_snapshot)?;
                self.execute_commands(snapshot.core.scope(), [intent])
            }
            SlintAction::Sequence(intents) => {
                let snapshot = snapshot.ok_or_else(no_snapshot)?;
                self.execute_commands(snapshot.core.scope(), intents)
            }
            action => {
                execute_slint_age_action(self, snapshot, action)?;
                Ok(CommandOutput::Unit)
            }
        }
    }

    fn autostart_enabled(&self) -> Option<bool> {
        Some(is_autostart_enabled("MusicFrogInfiltrator"))
    }
}

impl DesktopProductHost {
    // A cross-engine switch replaces both the command target and the read
    // model. Resolve the live binding on each access; never retain a stale
    // Arc or replay a command under a newer scope than the rendered one.
    fn binding(&self) -> Result<DesktopProductSessionBinding, Failure> {
        self.session.binding().map_err(|error| match error {
            DesktopProductSessionActionFailure::Core(failure)
            | DesktopProductSessionActionFailure::SessionUnavailable(failure) => failure,
            DesktopProductSessionActionFailure::OwnerSwitch(error) => {
                Failure::new(ErrorCode::NotReady, error.to_string(), true)
            }
        })
    }

    /// Runs the shared commands and reports the typed readback of the last one.
    fn execute_commands(
        &self,
        scope: Option<CoreScope>,
        intents: impl IntoIterator<Item = CommandIntent>,
    ) -> Result<CommandOutput, Failure> {
        let mut scope = scope.ok_or_else(no_snapshot)?;
        let mut output = CommandOutput::Unit;
        for intent in intents {
            let (request_id, receiver) =
                self.binding()?
                    .application
                    .dispatch_scoped_tracked(CoreCommandRequest {
                        scope: scope.clone(),
                        intent,
                    });
            let outcome = receiver.recv().map_err(|_| {
                Failure::new(
                    ErrorCode::Internal,
                    format!("Core command {request_id:?} ended without a result"),
                    true,
                )
            })?;
            if let Some(next_scope) = outcome.scope {
                scope = next_scope;
            }
            match outcome.result {
                CommandResult::Completed { .. } | CommandResult::Accepted { .. } => {}
                CommandResult::Produced {
                    output: produced, ..
                } => output = *produced,
                CommandResult::Rejected { failure, .. } => return Err(failure),
            }
        }
        Ok(output)
    }
}

fn no_snapshot() -> Failure {
    Failure::new(
        ErrorCode::NotReady,
        "The shared owner has not published an active Core identity",
        true,
    )
}

pub fn run() -> anyhow::Result<()> {
    let session = DesktopProductSession::open(SurfaceKind::SlintDesktop)?.into_shared();
    let host = Arc::new(DesktopProductHost {
        session: session.clone(),
    });
    let initial_spec = build_tray_spec(
        &TrayMenuContext {
            surface: SurfaceKind::SlintDesktop,
            lang: "zh-CN".into(),
            capabilities: TrayMenuCapabilities::shared_desktop(),
            ..TrayMenuContext::default()
        },
        TrayIconColorMode::Colored,
    );
    let tray: Option<Box<dyn SlintTrayHost>> =
        DesktopTrayHost::start(initial_spec, TrayIconColorMode::Colored)
            .ok()
            .map(|th| Box::new(SlintDesktopTrayHost(th)) as Box<dyn SlintTrayHost>);

    let result = run_with_host_prepared_and_tray(host, |_, _| {}, tray)
        .map_err(|error| anyhow::anyhow!(error.to_string()));
    session
        .close()
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    result
}
