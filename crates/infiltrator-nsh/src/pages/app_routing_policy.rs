//! The NSH App Routing policy editor's local typed draft and action feedback.
//!
//! The owner's mode and per-app rules stay in the published snapshot and the
//! shared `AppRoutingPageModel`; this module owns only the surface-local
//! staged rule draft and the typed phase of one submitted policy action.
//! Owner writes still go through the typed `SetAppRoutingMode` / `SetAppRule`
//! intents, and refresh asks the installed host for a fresh read.

use crate::store;
use infiltrator_contract::app_routing::{AppRoutingMode, AppRoutingRule};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::app_routing_page_model::AppRoutingPageModel;
use infiltrator_presentation::routing_projection::{mode_key, rule_key};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum RuleDraft {
    #[default]
    Empty,
    Staged {
        app_id: String,
        label: String,
        rule: AppRoutingRule,
    },
}

impl RuleDraft {
    fn is_staged(&self) -> bool {
        matches!(self, Self::Staged { .. })
    }

    fn staged(&self) -> Option<(String, AppRoutingRule)> {
        match self {
            Self::Staged {
                app_id,
                rule,
                label: _,
            } => Some((app_id.clone(), *rule)),
            Self::Empty => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PolicyAction {
    Mode(AppRoutingMode),
    Rule {
        app_id: String,
        rule: AppRoutingRule,
    },
    Refresh,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum PolicyFeedback {
    #[default]
    Observed,
    Pending {
        token: u64,
        action: PolicyAction,
    },
    Updated {
        action: PolicyAction,
    },
    Refused {
        failure: Failure,
    },
    Discarded,
}

/// One local policy-editor state: a staged rule draft and the typed phase of
/// the last submitted policy action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PolicyState {
    draft: RuleDraft,
    feedback: PolicyFeedback,
    next_token: u64,
}

impl PolicyState {
    pub(super) fn is_pending(&self) -> bool {
        matches!(self.feedback, PolicyFeedback::Pending { .. })
    }

    pub(super) fn stage_rule(&mut self, app_id: &str, label: &str, rule: AppRoutingRule) {
        if self.is_pending() {
            return;
        }
        self.draft = RuleDraft::Staged {
            app_id: app_id.to_owned(),
            label: label.to_owned(),
            rule,
        };
    }

    fn cancel(&mut self) -> bool {
        if self.is_pending() || !self.draft.is_staged() {
            return false;
        }
        self.draft = RuleDraft::Empty;
        self.feedback = PolicyFeedback::Discarded;
        true
    }

    fn begin(&mut self, action: PolicyAction) -> Option<u64> {
        if self.is_pending() {
            return None;
        }
        self.next_token = self.next_token.wrapping_add(1);
        let token = self.next_token;
        self.feedback = PolicyFeedback::Pending { token, action };
        Some(token)
    }

    fn refuse(&mut self, failure: Failure) {
        if !self.is_pending() {
            self.feedback = PolicyFeedback::Refused { failure };
        }
    }

    fn finish(&mut self, token: u64, result: Result<(), Failure>) -> bool {
        let action = match &self.feedback {
            PolicyFeedback::Pending {
                token: pending,
                action,
            } if *pending == token => action.clone(),
            PolicyFeedback::Observed
            | PolicyFeedback::Pending { .. }
            | PolicyFeedback::Updated { .. }
            | PolicyFeedback::Refused { .. }
            | PolicyFeedback::Discarded => return false,
        };
        match result {
            Ok(()) => {
                if matches!(action, PolicyAction::Rule { .. }) {
                    self.draft = RuleDraft::Empty;
                }
                self.feedback = PolicyFeedback::Updated { action };
            }
            Err(failure) => {
                self.feedback = PolicyFeedback::Refused { failure };
            }
        }
        true
    }
}

/// The typed reason the published routing policy cannot be edited right now.
///
/// The page status is the single owner of this fact; surfaces never infer
/// support from a missing snapshot or a default mode.
pub(super) fn policy_refusal(snapshot: Option<&SurfaceSnapshot>) -> Option<Failure> {
    let Some(snapshot) = snapshot else {
        return Some(Failure::new(
            ErrorCode::NotReady,
            "the application routing policy has not been observed yet",
            true,
        ));
    };
    match &snapshot.pages.app_routing.status {
        PageStatus::Ready | PageStatus::Empty => None,
        PageStatus::Loading => Some(Failure::new(
            ErrorCode::NotReady,
            "the application routing policy has not been observed yet",
            true,
        )),
        PageStatus::Unavailable { failure } | PageStatus::Failed { failure } => {
            Some(failure.clone())
        }
    }
}

pub(super) fn policy_available(snapshot: Option<&SurfaceSnapshot>) -> bool {
    policy_refusal(snapshot).is_none()
}

fn action_intent(action: &PolicyAction) -> Option<CommandIntent> {
    let model = AppRoutingPageModel::default();
    match action {
        PolicyAction::Mode(mode) => Some(model.set_mode_intent(*mode)),
        PolicyAction::Rule { app_id, rule } => Some(model.set_app_rule_intent(app_id, *rule)),
        PolicyAction::Refresh => None,
    }
}

fn dispatch_action(state: Signal<PolicyState>, action: PolicyAction) {
    if state.with_untracked(PolicyState::is_pending) {
        return;
    }
    if !matches!(action, PolicyAction::Refresh)
        && let Some(failure) = store::read(policy_refusal)
    {
        state.update(|model| model.refuse(failure));
        return;
    }
    let mut token = None;
    state.update(|model| {
        token = model.begin(action.clone());
    });
    let Some(token) = token else {
        return;
    };
    match action.clone() {
        PolicyAction::Refresh => {
            spawn(async move {
                let result = store::refresh().await.map_err(Failure::from);
                state.update(|model| {
                    let _ = model.finish(token, result);
                });
            });
        }
        other => {
            let Some(intent) = action_intent(&other) else {
                return;
            };
            spawn(async move {
                let result = store::dispatch(intent)
                    .await
                    .map(|_| ())
                    .map_err(Failure::from);
                state.update(|model| {
                    let _ = model.finish(token, result);
                });
            });
        }
    }
}

pub(super) fn refresh(state: Signal<PolicyState>) {
    dispatch_action(state, PolicyAction::Refresh);
}

pub(super) fn set_mode(state: Signal<PolicyState>, mode: AppRoutingMode) {
    dispatch_action(state, PolicyAction::Mode(mode));
}

fn draft_copy(locale: &str, state: &PolicyState) -> String {
    let lang = Lang(locale);
    match &state.draft {
        RuleDraft::Empty => String::new(),
        RuleDraft::Staged { label, rule, .. } => {
            let rule = lang.text(rule_key((*rule).into()));
            interpolate(
                lang.text("app_routing_policy_rule_draft").as_ref(),
                &[("app", label.as_str()), ("rule", rule.as_ref())],
            )
        }
    }
}

fn applied_value(locale: &str, action: &PolicyAction) -> String {
    let lang = Lang(locale);
    match action {
        PolicyAction::Mode(mode) => lang.text(mode_key((*mode).into())).into_owned(),
        PolicyAction::Rule { rule, .. } => lang.text(rule_key((*rule).into())).into_owned(),
        PolicyAction::Refresh => lang.text("app_routing_policy_refreshed").into_owned(),
    }
}

pub(super) fn feedback_line(
    locale: &str,
    snapshot: Option<&SurfaceSnapshot>,
    state: &PolicyState,
) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("routing_intent_state_unobserved").into_owned();
    };
    match &snapshot.pages.app_routing.status {
        PageStatus::Ready | PageStatus::Empty => {}
        PageStatus::Loading => return lang.text("surface_loading").into_owned(),
        PageStatus::Unavailable { failure } => {
            return interpolate(
                lang.text("surface_host_unavailable").as_ref(),
                &[("message", failure.message.as_str())],
            );
        }
        PageStatus::Failed { failure } => {
            return interpolate(
                lang.text("surface_read_failed").as_ref(),
                &[("message", failure.message.as_str())],
            );
        }
    }
    match &state.feedback {
        PolicyFeedback::Observed => lang.text("app_routing_policy_observed").into_owned(),
        PolicyFeedback::Pending { .. } => lang.text("app_routing_policy_pending").into_owned(),
        PolicyFeedback::Updated { action } => match action {
            PolicyAction::Refresh => lang.text("app_routing_policy_refreshed").into_owned(),
            _ => {
                let value = applied_value(locale, action);
                interpolate(
                    lang.text("app_routing_policy_applied").as_ref(),
                    &[("value", value.as_str())],
                )
            }
        },
        PolicyFeedback::Refused { failure } => interpolate(
            lang.text("app_routing_policy_failed").as_ref(),
            &[("reason", failure.message.as_str())],
        ),
        PolicyFeedback::Discarded => lang.text("app_routing_policy_discarded").into_owned(),
    }
}

/// The staged rule draft bar with its typed apply/cancel actions.
pub(super) fn draft_bar(state: Signal<PolicyState>) -> impl IntoElement {
    when(
        move || state.with(|model| model.draft.is_staged()),
        move || {
            view()
                .test_id("routing-rule-draft")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .p_3()
                .rounded(move || theme().radius)
                .bg(move || theme().card)
                .border_1()
                .border_color(move || theme().border)
                .child(
                    text(move || {
                        let locale = store::locale();
                        state.with(|model| draft_copy(&locale, model))
                    })
                    .flex_1()
                    .text_color(move || theme().foreground),
                )
                .child(
                    button()
                        .test_id("routing-rule-apply")
                        .disabled(move || {
                            !store::read(policy_available) || state.with(PolicyState::is_pending)
                        })
                        .on_press(move || {
                            if let Some((app_id, rule)) = state.with(|model| model.draft.staged()) {
                                dispatch_action(state, PolicyAction::Rule { app_id, rule });
                            }
                        })
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("common_confirm"))
                                .text_color(move || theme().foreground),
                        ),
                )
                .child(
                    button()
                        .test_id("routing-rule-cancel")
                        .disabled(move || state.with(PolicyState::is_pending))
                        .on_press(move || {
                            state.update(|model| {
                                let _ = model.cancel();
                            });
                        })
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("btn_cancel")).text_color(move || theme().foreground),
                        ),
                )
        },
    )
    .otherwise(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::HostKind;
    use infiltrator_contract::surface_snapshot::AppRoutingPageSnapshot;
    use lurker_core_contract::page::PageData;

    #[test]
    fn the_policy_refusal_comes_from_the_published_page_status() {
        let mut snapshot = SurfaceSnapshot::unavailable(
            crate::SURFACE,
            HostKind::Desktop,
            Failure::unsupported("fixture host"),
        );
        snapshot.pages.app_routing =
            PageData::unavailable(Failure::unsupported("this host cannot route applications"));
        assert_eq!(
            policy_refusal(Some(&snapshot)).map(|failure| failure.code),
            Some(ErrorCode::Unsupported)
        );
        assert!(!policy_available(Some(&snapshot)));
        snapshot.pages.app_routing = PageData::ready(AppRoutingPageSnapshot {
            mode: AppRoutingMode::ProxyAll,
            include_system: false,
            apps: Vec::new(),
            uwp_loopback: Default::default(),
        });
        assert!(policy_refusal(Some(&snapshot)).is_none());
        assert!(policy_available(Some(&snapshot)));
        assert_eq!(
            policy_refusal(None).map(|failure| failure.code),
            Some(ErrorCode::NotReady)
        );
    }

    #[test]
    fn the_rule_draft_ignores_pending_edits_and_cancel_writes_nothing() {
        let mut state = PolicyState::default();
        state.stage_rule("app-chat", "Chat", AppRoutingRule::Block);
        assert!(state.draft.is_staged());
        let token = state
            .begin(PolicyAction::Rule {
                app_id: "app-chat".to_owned(),
                rule: AppRoutingRule::Block,
            })
            .expect("first submission starts");
        assert!(state.is_pending());
        state.stage_rule("app-chat", "Chat", AppRoutingRule::Direct);
        assert!(!state.cancel());
        assert!(state.draft.staged() == Some(("app-chat".to_owned(), AppRoutingRule::Block)));
        assert!(!state.finish(token + 1, Ok(())));
        assert!(state.finish(token, Ok(())));
        assert!(!state.draft.is_staged());
        assert!(matches!(
            state.feedback,
            PolicyFeedback::Updated {
                action: PolicyAction::Rule { .. }
            }
        ));
        state.stage_rule("app-chat", "Chat", AppRoutingRule::Direct);
        assert!(state.cancel());
        assert!(matches!(state.feedback, PolicyFeedback::Discarded));
    }

    #[test]
    fn a_refused_rule_write_keeps_the_staged_draft() {
        let mut state = PolicyState::default();
        state.stage_rule("app-chat", "Chat", AppRoutingRule::Block);
        let token = state
            .begin(PolicyAction::Rule {
                app_id: "app-chat".to_owned(),
                rule: AppRoutingRule::Block,
            })
            .expect("first submission starts");
        assert!(state.finish(
            token,
            Err(Failure::new(ErrorCode::Permission, "write refused", false))
        ));
        assert!(state.draft.is_staged());
        assert!(matches!(state.feedback, PolicyFeedback::Refused { .. }));
        assert!(!state.is_pending());
    }
}
