//! Transient home controls. A command receipt is not the lifecycle readback.

use infiltrator_contract::android_control::VpnOwnerLifecycle;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::core_control::{CoreControlAction, CoreControlLabel};
use infiltrator_contract::shared_copy::SharedCopyKey;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::redact::redact_line;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::{action_for, entry};
use crate::store;
use crate::store::local;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Status {
    Running,
    Stopped,
    Changing,
    Failed(Option<Failure>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Observation {
    scope: CoreScope,
    vpn: Option<(String, u64)>,
    revision: u64,
    status: Status,
}

impl Observation {
    fn read(snapshot: Option<&SurfaceSnapshot>) -> Option<Self> {
        let s = snapshot?;
        let scope = s.core.scope()?;
        if s.surface == SurfaceKind::NshAndroid {
            let owner = s.vpn.android_owner().ok()?;
            let status = if owner.is_running()
                && matches!(
                    s.core.lifecycle,
                    CoreLifecycle::Ready | CoreLifecycle::Running
                ) {
                Status::Running
            } else if owner.is_stopped() {
                Status::Stopped
            } else if let VpnOwnerLifecycle::Failed { failure_message } = &owner.vpn_state {
                Status::Failed(Some(Failure::new(
                    ErrorCode::NotReady,
                    failure_message.clone(),
                    true,
                )))
            } else {
                Status::Changing
            };
            return Some(Self {
                scope,
                vpn: Some((owner.owner_session_id.clone(), owner.vpn_generation.value())),
                revision: owner.revision,
                status,
            });
        }
        Some(Self {
            scope,
            vpn: None,
            revision: s.core.revision,
            status: match s.core.lifecycle {
                CoreLifecycle::Ready | CoreLifecycle::Running => Status::Running,
                CoreLifecycle::Stopped => Status::Stopped,
                CoreLifecycle::Starting | CoreLifecycle::Stopping => Status::Changing,
                CoreLifecycle::Failed => Status::Failed(s.core.failure.clone()),
            },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Attempt {
    sequence: u64,
    intent: CommandIntent,
    observed: Observation,
}

impl Attempt {
    fn owner_matches(&self, next: &Observation) -> bool {
        let previous = &self.observed;
        if !previous.scope.identity.same_instance(&next.scope.identity) {
            return false;
        }
        let was = &previous.scope;
        let now = &next.scope;
        let same_activation =
            was.generation == now.generation && was.session_token == now.session_token;
        let next_generation = |was: u64, now: u64| was.checked_add(1).is_some_and(|new| new == now);
        match (&self.intent, &previous.vpn, &next.vpn) {
            // A lifecycle operation may legitimately advance its own
            // activation or release its own managed session token.
            (CommandIntent::StartCore, None, None) => {
                same_activation || next_generation(was.generation.value(), now.generation.value())
            }
            (CommandIntent::StopCore, None, None) => {
                same_activation || (was.generation == now.generation && now.session_token.is_none())
            }
            (CommandIntent::RestartCore, None, None) => {
                same_activation || next_generation(was.generation.value(), now.generation.value())
            }
            (
                CommandIntent::StartProxy,
                Some((owner, generation)),
                Some((next_owner, next_generation_id)),
            ) => {
                owner == next_owner
                    && (same_activation
                        || next_generation(was.generation.value(), now.generation.value()))
                    && (generation == next_generation_id
                        || next_generation(*generation, *next_generation_id))
            }
            (
                CommandIntent::StartVpn | CommandIntent::StopVpn | CommandIntent::StopProxy,
                Some((owner, generation)),
                Some((next_owner, next_generation_id)),
            ) => {
                same_activation
                    && owner == next_owner
                    && (generation == next_generation_id
                        || (self.intent == CommandIntent::StartVpn
                            && next_generation(*generation, *next_generation_id)))
            }
            _ => false,
        }
    }

    fn confirmed(&self, observation: &Observation) -> bool {
        if self.intent == CommandIntent::RestartCore {
            return observation.status == Status::Running
                && (observation.revision > self.observed.revision
                    || observation.scope.generation > self.observed.scope.generation
                    || observation.scope.session_token != self.observed.scope.session_token);
        }
        matches!(
            (&self.intent, &observation.status),
            (
                CommandIntent::StartCore | CommandIntent::StartVpn | CommandIntent::StartProxy,
                Status::Running
            ) | (
                CommandIntent::StopCore | CommandIntent::StopVpn | CommandIntent::StopProxy,
                Status::Stopped
            )
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Sending(Attempt),
    AwaitingReadback(Attempt),
    Failed(Attempt, Failure),
}

impl Phase {
    fn attempt(&self) -> Option<&Attempt> {
        match self {
            Self::Idle => None,
            Self::Sending(a) | Self::AwaitingReadback(a) | Self::Failed(a, _) => Some(a),
        }
    }

    fn busy(&self) -> bool {
        matches!(self, Self::Sending(_) | Self::AwaitingReadback(_))
    }

    fn observe(self, current: Option<&Observation>) -> Self {
        let Some(attempt) = self.attempt() else {
            return self;
        };
        let Some(current) = current.filter(|s| attempt.owner_matches(s)) else {
            return Self::Idle;
        };
        if matches!(&self, Self::AwaitingReadback(_)) {
            if attempt.confirmed(current) {
                return Self::Idle;
            }
            if let Status::Failed(failure) = &current.status
                && (current.revision > attempt.observed.revision
                    || current.status != attempt.observed.status)
            {
                return Self::Failed(
                    attempt.clone(),
                    failure.clone().unwrap_or_else(|| {
                        Failure::new(
                            ErrorCode::NotReady,
                            store::tr("runtime_detail_failed"),
                            true,
                        )
                    }),
                );
            }
        }
        self
    }
}

pub(super) fn controls() -> impl IntoElement {
    let owner = Owner::current();
    let phase = signal(Phase::Idle);
    let sequence = signal(0_u64);
    let refreshing = signal(false);
    let product_busy = signal(false);
    let observed = computed(|| store::read(Observation::read));
    effect(move || {
        let current = observed.get();
        let before = phase.get_untracked();
        let after = before.clone().observe(current.as_ref());
        if after != before {
            phase.set(after);
        }
    });
    let projected = computed(move || {
        let current = phase.get();
        store::read(|s| {
            let (label, mut intent) = action_for(s, current.busy());
            if intent.is_some() && Observation::read(s).is_none() {
                return ("core_control_unavailable_hint", None);
            }
            let label = if matches!(
                &current,
                Phase::Failed(attempt, failure)
                    if failure.retryable && intent.as_ref() == Some(&attempt.intent)
            ) {
                SharedCopyKey::CommonRetry.key()
            } else {
                label
            };
            if current.busy() {
                intent = None;
            }
            (label, intent)
        })
    });
    let can_restart = computed(move || {
        let busy = phase.with(Phase::busy);
        !busy
            && store::read(|s| {
                let Some(s) = s else {
                    return false;
                };
                s.surface != SurfaceKind::NshAndroid
                    && Observation::read(Some(s)).is_some()
                    && s.capabilities.supports(Capability::CoreLifecycle)
                    && matches!(
                        s.core.lifecycle,
                        CoreLifecycle::Ready | CoreLifecycle::Running
                    )
            })
    });
    let dispatch = move |intent_override: Option<CommandIntent>| {
        if phase.with_untracked(Phase::busy) {
            return;
        }
        let Some((observation, intent)) = store::read(|s| {
            let observation = Observation::read(s)?;
            let intent = intent_override.or_else(|| action_for(s, false).1)?;
            Some((observation, intent))
        }) else {
            return;
        };
        let next = sequence.get_untracked().wrapping_add(1);
        sequence.set(next);
        let attempt = Attempt {
            sequence: next,
            intent,
            observed: observation,
        };
        let command = local::dispatch_local(attempt.observed.scope.clone(), attempt.intent.clone());
        phase.set(Phase::Sending(attempt.clone()));
        owner.run(|| {
            spawn(async move {
                let result = command.await;
                if !phase.with_untracked(|state| {
                    matches!(state, Phase::Sending(active) if active.sequence == attempt.sequence)
                }) {
                    return;
                }
                let terminal = match result {
                    Ok(CommandResult::Completed { .. } | CommandResult::Accepted { .. }) => {
                        Phase::AwaitingReadback(attempt)
                    }
                    Ok(_) => Phase::Failed(
                        attempt,
                        Failure::new(
                            ErrorCode::InvalidState,
                            "Unexpected lifecycle command receipt",
                            false,
                        ),
                    ),
                    Err(failure) => Phase::Failed(attempt, failure),
                };
                phase.set(terminal.observe(store::read(Observation::read).as_ref()));
                let _ = store::refresh().await;
            });
        });
    };
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(
                    button()
                        .test_id("overview-lifecycle")
                        .disabled(move || projected.with(|p| p.1.is_none()))
                        .on_press(move || dispatch(None))
                        .px_4()
                        .py_2()
                        .rounded(|| theme().radius)
                        .bg(move || {
                            if projected.with(|p| p.1.is_none()) {
                                theme().sidebar_accent
                            } else {
                                theme().primary
                            }
                        })
                        .child(text(move || store::tr(projected.with(|p| p.0))).text_color(
                            move || {
                                if projected.with(|p| p.1.is_none()) {
                                    theme().muted_foreground
                                } else {
                                    theme().primary_foreground
                                }
                            },
                        )),
                )
                .child(
                    when(
                        move || can_restart.get(),
                        move || {
                            button()
                                .test_id("overview-restart")
                                .on_press(move || {
                                    dispatch(Some(CoreControlAction::Restart.intent()))
                                })
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().sidebar_accent)
                                .border_1()
                                .border_color(|| theme().border)
                                .child(
                                    text(|| store::tr(CoreControlLabel::Restart.key()))
                                        .text_color(|| theme().foreground),
                                )
                        },
                    )
                    .otherwise(view),
                )
                .child(entry()),
        )
        .child(kernel_controls(product_busy, phase))
        .child(
            when(
                move || phase.with(|p| p != &Phase::Idle),
                move || {
                    view()
                        .flex_col()
                        .gap_2()
                        .child(
                            text(move || {
                                phase.with(|p| match p {
                                    Phase::Idle => String::new(),
                                    Phase::Sending(_) => store::tr("runtime_action_sending"),
                                    Phase::AwaitingReadback(_) => {
                                        store::tr("runtime_action_accepted")
                                    }
                                    Phase::Failed(_, failure) => redact_line(&failure.message, &[])
                                        .chars()
                                        .take(300)
                                        .collect(),
                                })
                            })
                            .test_id("overview-control-feedback")
                            .text_color(move || {
                                if phase.with(|p| matches!(p, Phase::Failed(_, _))) {
                                    theme().destructive
                                } else {
                                    theme().muted_foreground
                                }
                            }),
                        )
                        .child(
                            when(
                                move || phase.with(|p| matches!(p, Phase::AwaitingReadback(_))),
                                move || {
                                    button()
                                        .test_id("overview-control-refresh")
                                        .self_start()
                                        .disabled(move || refreshing.get())
                                        .on_press(move || {
                                            if refreshing.get_untracked() {
                                                return;
                                            }
                                            refreshing.set(true);
                                            owner.run(|| {
                                                spawn(async move {
                                                    let _ = store::refresh().await;
                                                    refreshing.set(false);
                                                })
                                            });
                                        })
                                        .px_3()
                                        .py_2()
                                        .rounded(|| theme().radius)
                                        .bg(|| theme().sidebar_accent)
                                        .child(
                                            text(|| store::tr("refresh"))
                                                .text_color(|| theme().foreground),
                                        )
                                },
                            )
                            .otherwise(view),
                        )
                },
            )
            .otherwise(view),
        )
}

/// Android product-level kernel controls. These are core-lifecycle
/// operations distinct from the proxy toggle: resume starts only the Core,
/// pause stops VPN then Core, restart restarts Core with VPN stopped. Each
/// press submits one typed intent with the rendered scope; success is only
/// ever shown from the owner's next snapshot.
fn kernel_controls(product_busy: Signal<bool>, phase: Signal<Phase>) -> impl IntoElement {
    let core_running = computed(|| {
        store::read(|snapshot| {
            let snapshot = snapshot?;
            (snapshot.surface == SurfaceKind::NshAndroid).then_some(matches!(
                snapshot.core.lifecycle,
                CoreLifecycle::Ready | CoreLifecycle::Running
            ))
        })
    });
    let busy = computed(move || product_busy.get() || phase.with(Phase::busy));
    when(
        move || core_running.get().is_some(),
        move || {
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    button()
                        .test_id("overview-kernel-resume")
                        .disabled(move || busy.get() || core_running.get() == Some(true))
                        .on_press(move || {
                            store::run_once(product_busy, CommandIntent::ResumeKernel)
                        })
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("start_core")).text_color(move || theme().foreground),
                        ),
                )
                .child(
                    button()
                        .test_id("overview-kernel-pause")
                        .disabled(move || busy.get() || core_running.get() != Some(true))
                        .on_press(move || store::run_once(product_busy, CommandIntent::PauseKernel))
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("pause_core")).text_color(move || theme().foreground),
                        ),
                )
                .child(
                    button()
                        .test_id("overview-kernel-restart")
                        .disabled(move || busy.get() || core_running.get() != Some(true))
                        .on_press(move || {
                            store::run_once(product_busy, CommandIntent::RestartKernel)
                        })
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("core_control_restart"))
                                .text_color(move || theme().foreground),
                        ),
                )
        },
    )
    .otherwise(view)
}

#[cfg(test)]
mod android_product_lifecycle_tests {
    use super::super::action_for;
    use super::*;
    use infiltrator_contract::android_control::{
        VpnOwnerCoreReadback, VpnOwnerLifecycle, VpnOwnerReadiness, VpnOwnerResourceFact,
        VpnOwnerResourceKind, VpnOwnerResourceState, VpnOwnerSnapshot,
    };
    use infiltrator_contract::surface::HostKind;
    use infiltrator_contract::vpn::{VpnGeneration, VpnSurfaceObservation};
    use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
    use lurker_core_contract::session::SessionToken;

    fn snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshAndroid,
            HostKind::Android,
            Failure::unsupported("test"),
        );
        snapshot.core.identity = Some(CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new("android-product-test").unwrap(),
            None,
        ));
        snapshot.core.lifecycle = CoreLifecycle::Running;
        snapshot.core.generation = 3;
        snapshot.core.session_token = Some(SessionToken::new(9));
        snapshot.core.failure = None;
        snapshot
    }

    fn owner(running: bool, generation: u64, revision: u64) -> VpnOwnerSnapshot {
        VpnOwnerSnapshot {
            owner_session_id: "android-product-owner".into(),
            revision,
            vpn_generation: VpnGeneration::new(generation),
            vpn_state: if running {
                VpnOwnerLifecycle::Running
            } else {
                VpnOwnerLifecycle::Stopped
            },
            readiness: if running {
                VpnOwnerReadiness::Ready
            } else {
                VpnOwnerReadiness::Stopped
            },
            resources: [
                VpnOwnerResourceKind::PreparedConfiguration,
                VpnOwnerResourceKind::Worker,
                VpnOwnerResourceKind::TunnelDescriptor,
                VpnOwnerResourceKind::RoutingLease,
            ]
            .into_iter()
            .map(|kind| VpnOwnerResourceFact {
                kind,
                state: if running {
                    VpnOwnerResourceState::Held { generation }
                } else {
                    VpnOwnerResourceState::Absent
                },
            })
            .collect(),
            foreground: running,
            mtu: None,
            route_count: u32::from(running),
            dns_servers: Vec::new(),
            ipv6: false,
            core: VpnOwnerCoreReadback::Unavailable {
                failure_message: "not exercised".into(),
            },
        }
    }

    #[test]
    fn the_main_toggle_uses_product_proxy_intents() {
        let mut snapshot = snapshot();
        snapshot.vpn = VpnSurfaceObservation::from_android_owner(owner(false, 8, 4));
        assert_eq!(
            action_for(Some(&snapshot), false).1,
            Some(CommandIntent::StartProxy)
        );
        assert!(action_for(Some(&snapshot), true).1.is_none());
        snapshot.vpn = VpnSurfaceObservation::from_android_owner(owner(true, 8, 5));
        assert_eq!(
            action_for(Some(&snapshot), false).1,
            Some(CommandIntent::StopProxy)
        );
    }

    #[test]
    fn product_proxy_confirmation_requires_the_android_owner_readback() {
        let mut before = snapshot();
        before.vpn = VpnSurfaceObservation::from_android_owner(owner(false, 8, 4));
        let attempt = Attempt {
            sequence: 1,
            intent: CommandIntent::StartProxy,
            observed: Observation::read(Some(&before)).unwrap(),
        };
        let mut after = snapshot();
        after.vpn = VpnSurfaceObservation::from_android_owner(owner(true, 9, 5));
        let observed = Observation::read(Some(&after)).unwrap();
        assert!(attempt.owner_matches(&observed));
        assert!(attempt.confirmed(&observed));

        let stopped = Observation::read(Some(&before)).unwrap();
        assert!(!attempt.confirmed(&stopped));
    }

    #[test]
    fn a_stop_proxy_attempt_keeps_the_same_activation() {
        let mut before = snapshot();
        before.vpn = VpnSurfaceObservation::from_android_owner(owner(true, 8, 4));
        let attempt = Attempt {
            sequence: 1,
            intent: CommandIntent::StopProxy,
            observed: Observation::read(Some(&before)).unwrap(),
        };
        let mut after = snapshot();
        after.vpn = VpnSurfaceObservation::from_android_owner(owner(false, 8, 5));
        let observed = Observation::read(Some(&after)).unwrap();
        assert!(attempt.owner_matches(&observed));
        assert!(attempt.confirmed(&observed));

        after.core.generation = 4;
        let advanced = Observation::read(Some(&after)).unwrap();
        assert!(!attempt.owner_matches(&advanced));
    }
}
