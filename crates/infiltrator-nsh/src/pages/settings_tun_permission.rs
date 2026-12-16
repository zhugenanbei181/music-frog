//! The Android permission check asks the same VPN owner as the Slint
//! surface. It only checks consent; it does not start a service, elevate
//! NSH, or assert desktop TUN permissions from an Android result.

use infiltrator_contract::android_control::{VpnOwnerLifecycle, VpnOwnerReadiness};
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::vpn::VpnGeneration;
use infiltrator_presentation::host_network_projection::vpn;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::store;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    scope: CoreScope,
    owner_session: String,
    vpn_generation: VpnGeneration,
}

fn target(s: Option<&SurfaceSnapshot>) -> Option<Target> {
    let s = s?;
    let owner = s.vpn.android_owner().ok()?;
    if s.capabilities.host != HostKind::Android
        || !s.capabilities.supports(Capability::VpnService)
        || s.validate_vpn_owner_core_binding().is_err()
        || owner.readiness == VpnOwnerReadiness::Unavailable
        || matches!(&owner.vpn_state, VpnOwnerLifecycle::Unavailable { .. })
    {
        return None;
    }
    Some(Target {
        scope: s.core.scope()?,
        owner_session: owner.owner_session_id.clone(),
        vpn_generation: owner.vpn_generation,
    })
}

fn owner_revision(s: Option<&SurfaceSnapshot>) -> Option<u64> {
    Some(s?.vpn.android_owner().ok()?.revision)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Permission {
    #[default]
    Idle,
    Review(Target),
    Checking(Target),
    Failed(Failure),
    Granted(Option<u64>),
    Unconfirmed,
}

pub(super) fn panel() -> impl IntoElement {
    let state = signal(Permission::Idle);
    let current = computed(|| store::read(target));
    let revision = computed(|| store::read(owner_revision));
    let page = Owner::current();
    effect(move || {
        // Different Android owner process, generation, or Core: discard
        // review/result and never resubmit to the new owner automatically.
        let latest = current.get();
        if !state.with_untracked(
            |phase| matches!(phase, Permission::Review(target) if Some(target) != latest.as_ref()),
        ) {
            state.set(Permission::Idle);
        }
    });
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .bg(|| theme().card)
        .rounded(|| theme().radius)
        .child(
            text(|| store::tr("settings_tun_permission_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            text(|| {
                store::read(|s| match s {
                    Some(s) if s.capabilities.host != HostKind::Android => {
                        store::tr("settings_tun_permission_android_only")
                    }
                    Some(s) => redact_line(&vpn(&s.vpn, &Lang(&store::locale())).status, &[]),
                    None => store::tr("shell_readout_unknown"),
                })
            })
            .test_id("settings-tun-permission-readback")
            .text_color(|| theme().muted_foreground),
        )
        .child(
            button()
                .test_id("settings-tun-permission-open")
                .disabled(move || {
                    current.with(Option::is_none)
                        || state.with(|phase| {
                            matches!(phase, Permission::Review(_) | Permission::Checking(_))
                        })
                })
                .on_press(move || {
                    if !state.with(|phase| {
                        matches!(phase, Permission::Review(_) | Permission::Checking(_))
                    }) && let Some(target) = store::read(target)
                    {
                        state.set(Permission::Review(target));
                    }
                })
                .self_start()
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .child(
                    text(|| store::tr("settings_tun_permission_check"))
                        .text_color(|| theme().foreground),
                ),
        )
        .child(
            text(move || match state.get() {
                Permission::Review(expected) if current.with(|v| v.as_ref() == Some(&expected)) => {
                    store::tr("settings_tun_permission_review")
                }
                Permission::Review(_) => store::tr("settings_tun_permission_changed"),
                Permission::Checking(_) => store::tr("runtime_action_sending"),
                Permission::Failed(failure) => interpolate(
                    &store::tr("settings_tun_permission_failed"),
                    &[("reason", &redact_line(&failure.message, &[]))],
                ),
                Permission::Granted(observed) if observed == revision.get() => {
                    store::tr("settings_tun_permission_granted")
                }
                Permission::Unconfirmed => store::tr("settings_tun_permission_unconfirmed"),
                Permission::Idle if current.with(Option::is_none) => {
                    store::tr("common_unavailable")
                }
                Permission::Granted(_) | Permission::Idle => String::new(),
            })
            .test_id("settings-tun-permission-status")
            .text_color(|| theme().foreground),
        )
        .child(
            when(
                move || state.with(|phase| matches!(phase, Permission::Review(_))),
                move || {
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(review_button(
                            "settings-tun-permission-confirm",
                            "common_confirm",
                            move || confirm(state, page),
                            move || {
                                !state.with(|phase| {
                                    matches!(
                                        phase,
                                        Permission::Review(expected)
                                            if current.with(|v| v.as_ref() == Some(expected))
                                    )
                                })
                            },
                        ))
                        .child(review_button(
                            "settings-tun-permission-cancel",
                            "btn_cancel",
                            move || {
                                if state.with(|phase| matches!(phase, Permission::Review(_))) {
                                    state.set(Permission::Idle);
                                }
                            },
                            || false,
                        ))
                },
            )
            .otherwise(view),
        )
}

fn review_button(
    id: &str,
    copy: &'static str,
    press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement + 'static {
    button()
        .test_id(id)
        .on_press(press)
        .disabled(disabled)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(text(move || store::tr(copy)).text_color(|| theme().foreground))
}

fn confirm(state: Signal<Permission>, page: Owner) {
    let Permission::Review(expected) = state.get_untracked() else {
        return;
    };
    if store::read(target).as_ref() != Some(&expected) {
        return;
    }
    state.set(Permission::Checking(expected.clone()));
    let dispatch = store::dispatch(CommandIntent::CheckVpnAuthorization);
    page.run(|| {
        spawn(async move {
            let result = dispatch.await;
            if store::read(target).as_ref() != Some(&expected)
                || state.get_untracked() != Permission::Checking(expected)
            {
                return;
            }
            state.set(match result {
                Ok(CommandResult::Completed { .. }) => {
                    Permission::Granted(store::read(owner_revision))
                }
                Err(error) => Permission::Failed(error.into()),
                Ok(_) => Permission::Unconfirmed,
            });
        })
    });
}
