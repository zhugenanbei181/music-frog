//! The inline log export review belongs to the actual Core scope shown when
//! Prepare was pressed, not to whichever owner the Logs page shows later.

use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::logs::LogSession;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::log_export_actions::{LogExportActions, LogExportPending};
use infiltrator_presentation::log_export_projection::project_log_export;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::SurfaceOrigin;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

fn observed_scope(snapshot: Option<&SurfaceSnapshot>) -> Option<CoreScope> {
    let snapshot = snapshot.filter(|snapshot| snapshot.origin == SurfaceOrigin::Live)?;
    let scope = snapshot.core.scope()?;
    scope.session_token.filter(|token| token.is_valid())?;
    Some(scope)
}

#[derive(Clone, PartialEq, Eq)]
struct ReviewKey {
    scope: CoreScope,
    // Each review starts its shared operation count over. A pending receipt
    // must also belong to this particular opening of the panel.
    opening: u64,
}

#[derive(Clone, PartialEq, Eq)]
struct Review {
    key: ReviewKey,
    actions: LogExportActions,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct State {
    last_opening: u64,
    review: Option<Review>,
}

#[derive(Clone, Copy)]
pub(super) struct ExportWorkbench {
    state: Signal<State>,
    scope: Memo<Option<CoreScope>>,
    page: Owner,
}

impl ExportWorkbench {
    pub(super) fn new() -> Self {
        let this = Self {
            state: signal(State::default()),
            scope: computed(|| store::read(observed_scope)),
            page: Owner::current(),
        };
        effect(move || {
            let live = this.scope.get();
            let retire = this.state.with_untracked(|state| {
                state
                    .review
                    .as_ref()
                    .is_some_and(|review| live.as_ref() != Some(&review.key.scope))
            });
            if retire {
                // Dispose locally; never send a speculative Cancel to a
                // replacement owner. The artifact still belongs to its owner.
                this.state.update(|state| state.review = None);
            }
        });
        this
    }

    pub(super) fn control(self) -> impl IntoElement {
        dynamic(move || {
            let rendered = self.scope.get();
            button()
                .test_id("logs-export")
                .disabled(rendered.is_none())
                .on_press(move || {
                    if let Some(scope) = rendered.clone() {
                        self.open(scope);
                    }
                })
                .px_3()
                .py_1()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .border_1()
                .border_color(move || {
                    if self.state.with(|state| state.review.is_some()) {
                        theme().primary
                    } else {
                        theme().border
                    }
                })
                .child(ui_widgets::action_label(
                    IconSemantic::ArrowUp,
                    TextRole::Caption,
                    || theme().foreground,
                    || store::tr("logs_export_action"),
                ))
        })
    }

    pub(super) fn panel(self) -> impl IntoElement {
        dynamic(move || {
            let live = self.scope.get()?;
            let review = self.state.with(|state| {
                state
                    .review
                    .as_ref()
                    .filter(|review| review.key.scope == live)
                    .cloned()
            })?;
            Some(export_panel(self, review))
        })
    }

    fn open(self, scope: CoreScope) {
        if !store::read(|s| {
            s.is_some_and(|s| s.pages.logs.data.is_some())
                && observed_scope(s).as_ref() == Some(&scope)
        }) {
            return;
        }
        let mut state = self.state.get_untracked();
        if state
            .review
            .as_ref()
            .is_some_and(|review| review.key.scope == scope)
        {
            return;
        }
        state.last_opening = state
            .last_opening
            .checked_add(1)
            .expect("log export review identity exhausted");
        let key = ReviewKey {
            scope,
            opening: state.last_opening,
        };
        let mut actions = LogExportActions::default();
        let pending = actions.show().expect("a fresh export can prepare");
        state.review = Some(Review {
            key: key.clone(),
            actions,
        });
        self.state.set(state);
        self.run_pending(key, pending);
    }

    fn transition(
        self,
        key: &ReviewKey,
        step: fn(&mut LogExportActions) -> Option<LogExportPending>,
    ) {
        if store::read(observed_scope).as_ref() != Some(&key.scope) {
            return;
        }
        let mut state = self.state.get_untracked();
        let Some(review) = state.review.as_mut().filter(|review| &review.key == key) else {
            return;
        };
        let pending = step(&mut review.actions);
        if !review.actions.is_open() {
            state.review = None;
        }
        self.state.set(state);
        if let Some(pending) = pending {
            self.run_pending(key.clone(), pending);
        }
    }

    fn pending_is_current(self, key: &ReviewKey, operation: u64) -> bool {
        store::read(observed_scope).as_ref() == Some(&key.scope)
            && self.state.with_untracked(|state| {
                state
                    .review
                    .as_ref()
                    .filter(|review| &review.key == key)
                    .and_then(|review| review.actions.pending())
                    .is_some_and(|pending| pending.operation == operation)
            })
    }

    fn run_pending(self, key: ReviewKey, pending: LogExportPending) {
        // Bind the current host and the rendered scope synchronously on
        // the gesture, not when the future eventually runs.
        let command = store::dispatch_local_output(key.scope.clone(), pending.intent);
        let operation = pending.operation;
        self.page.run(|| {
            spawn(async move {
                if !self.pending_is_current(&key, operation) {
                    return;
                }
                let result = prepared_for(&key.scope, command.await);
                if !self.pending_is_current(&key, operation) {
                    return;
                }
                self.state.update(|state| {
                    if let Some(review) = state.review.as_mut().filter(|review| review.key == key) {
                        review.actions.finish(operation, result);
                        if !review.actions.is_open() {
                            state.review = None;
                        }
                    }
                });
            });
        });
    }
}

fn prepared_for(
    scope: &CoreScope,
    outcome: Result<CommandOutput, Failure>,
) -> Result<CommandOutput, Failure> {
    if let Ok(CommandOutput::LogExportPrepared(summary)) = &outcome
        && LogSession::from_core_scope(scope.clone()).as_ref() != Some(&summary.identity.session)
    {
        return Err(Failure::new(
            ErrorCode::InvalidState,
            "Log export was prepared for a different Core session",
            false,
        ));
    }
    outcome
}

/// The inline export panel: the shared projection's status,
/// details and receipt path, with its confirm/retry/cancel-close
/// availability. Pending phases render no action buttons.
fn export_panel(workbench: ExportWorkbench, review: Review) -> impl IntoElement {
    let projection = project_log_export(&review.actions, &Lang(&store::locale()));
    let has_receipt = review.actions.receipt().is_some();
    let mut panel = view()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("logs_export_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(text(projection.status).text_color(move || theme().foreground));
    if !projection.details.is_empty() {
        panel = panel.child(text(projection.details).text_color(move || theme().muted_foreground));
    }
    if !projection.path.is_empty() {
        panel = panel.child(text(projection.path).text_color(move || theme().muted_foreground));
    }
    let mut actions = view().flex_row().flex_wrap().gap_2();
    if projection.close {
        let key = review.key.clone();
        let label_key = if has_receipt {
            "logs_export_close"
        } else {
            "logs_export_cancel"
        };
        actions = actions.child(
            button()
                .test_id("logs-export-cancel")
                .on_press(move || workbench.transition(&key, LogExportActions::cancel))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .child(text(move || store::tr(label_key)).text_color(move || theme().foreground)),
        );
    }
    if projection.confirm {
        let key = review.key.clone();
        actions = actions.child(
            button()
                .test_id("logs-export-confirm")
                .on_press(move || workbench.transition(&key, LogExportActions::confirm))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr("logs_export_confirm"))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    if projection.retry {
        let key = review.key;
        actions = actions.child(
            button()
                .test_id("logs-export-retry")
                .on_press(move || workbench.transition(&key, LogExportActions::retry))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr("logs_export_retry"))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    panel.child(actions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::command::CommandIntent;
    use infiltrator_contract::log_export::{LogExportIdentity, LogExportSummary};
    use lurker_core_contract::identity::{CoreGeneration, CoreIdentity, CoreInstanceId, EngineId};
    use lurker_core_contract::session::SessionToken;

    fn scope() -> CoreScope {
        CoreScope {
            identity: CoreIdentity::new(
                EngineId::mihomo(),
                CoreInstanceId::new("fixture-log-export").unwrap(),
                None,
            ),
            generation: CoreGeneration::new(7),
            session_token: Some(SessionToken::new(52)),
        }
    }

    fn prepared(scope: &CoreScope) -> CommandOutput {
        CommandOutput::LogExportPrepared(LogExportSummary {
            identity: LogExportIdentity {
                session: LogSession::from_core_scope(scope.clone()).unwrap(),
                sequence: 1,
                sha256: "a".repeat(64),
            },
            records: 2,
            bytes: 40,
            first_record: Some(1),
            last_record: Some(2),
        })
    }

    #[test]
    fn prepare_receipt_requires_the_rendered_core_session() {
        let origin = scope();
        let mut replacement = origin.clone();
        replacement.session_token = Some(SessionToken::new(53));
        let output = prepared(&origin);
        assert_eq!(
            prepared_for(&replacement, Ok(output.clone()))
                .unwrap_err()
                .code,
            ErrorCode::InvalidState
        );
        assert_eq!(prepared_for(&origin, Ok(output.clone())), Ok(output));
    }

    #[test]
    fn export_actions_walk_prepare_review_save_through_the_shared_machine() {
        let mut actions = LogExportActions::default();
        let pending = actions.show().unwrap();
        assert_eq!(pending.intent, CommandIntent::PrepareLogExport);
        let origin = scope();
        let output = prepared(&origin);
        let summary = output.clone().into_log_export_summary().unwrap();
        assert!(actions.finish(pending.operation, prepared_for(&origin, Ok(output))));
        assert!(actions.can_confirm());
        assert_eq!(
            actions.confirm().unwrap().intent,
            CommandIntent::SaveLogExport {
                identity: summary.identity,
            }
        );
    }
}
