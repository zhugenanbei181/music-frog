//! Controller writes use the owner revision and only policy handles. No
//! control can read or write secret material. Probe results and PAC state
//! are displayed from the host independently of in-flight actions.
use crate::components::field::styled_input;
use crate::components::ui;
use crate::components::ui_widgets;
use crate::pages::probe_settings;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::controller_policy::{
    ControllerBinding, ControllerEndpointIntent, ControllerSecretIntent,
};
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::mtu::MtuProbeState;
use infiltrator_contract::pac::PacServiceState;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::system_proxy::SystemProxyRecoveryStatus;
use infiltrator_presentation::host_network_projection::pac;
use infiltrator_presentation::network_status_projection::{
    roaming_route, roaming_status, system_proxy_status,
};
use infiltrator_presentation::settings_page_model::SettingsPageModel;
use infiltrator_presentation::settings_status_projection::{
    format_controller_auth, format_ipv6, format_mtu,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

pub(super) fn runtime_probe_settings() -> impl IntoElement {
    probe_settings::settings_panel()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ControllerSeed {
    scope: CoreScope,
    revision: u64,
    port: u16,
}

fn controller_seed(snapshot: Option<&SurfaceSnapshot>) -> Option<ControllerSeed> {
    let s = snapshot?;
    if !matches!(s.pages.settings.status, PageStatus::Ready) {
        return None;
    }
    let settings = s.pages.settings.data.as_ref()?;
    Some(ControllerSeed {
        scope: s.core.scope()?,
        revision: settings.controller_revision,
        port: settings.controller_port?,
    })
}

fn binding(raw: &str) -> Option<ControllerBinding> {
    ControllerBinding::http_loopback(raw.trim().parse().ok()?).ok()
}

fn write(seed: &ControllerSeed, raw: &str, managed: bool) -> Option<CommandIntent> {
    let binding = binding(raw)?;
    if !managed && binding == (ControllerBinding::HttpLoopback { port: seed.port }) {
        return None;
    }
    let intent = ControllerEndpointIntent {
        expected_revision: seed.revision,
        binding,
        secret: if managed {
            ControllerSecretIntent::Managed
        } else {
            ControllerSecretIntent::Preserve
        },
    };
    intent.validate().ok()?;
    Some(CommandIntent::ApplyControllerEndpoint { intent })
}

pub(super) fn controller() -> impl IntoElement {
    let page = Owner::current();
    let seed = computed(|| store::read(controller_seed));
    let port = signal(String::new());
    let managed = signal(false);
    let busy = signal(false);
    let verified = signal(None::<ControllerSeed>);
    effect(move || {
        port.set(seed.with(|s| s.as_ref().map(|s| s.port.to_string()).unwrap_or_default()));
        managed.set(false);
    });
    let command = computed(move || seed.with(|s| write(s.as_ref()?, &port.get(), managed.get())));
    let modes = move || {
        let mut modes = view().flex_row().flex_wrap().gap_2();
        for (choice, key) in [
            (false, "settings_controller_secret_preserve"),
            (true, "settings_controller_secret_managed"),
        ] {
            modes = modes.child(
                button()
                    .selected(move || managed.get() == choice)
                    .disabled(move || busy.get())
                    .on_press(move || {
                        managed.set(choice);
                        verified.set(None);
                    })
                    .px_3()
                    .py_2()
                    .rounded(|| theme().radius)
                    .bg(move || {
                        if managed.get() == choice {
                            theme().primary
                        } else {
                            theme().sidebar_accent
                        }
                    })
                    .child(text(move || store::tr(key)).text_color(move || {
                        if managed.get() == choice {
                            theme().primary_foreground
                        } else {
                            theme().foreground
                        }
                    })),
            );
        }
        modes
    };
    view()
        .flex_col()
        .p_3()
        .gap_2()
        .bg(|| theme().card)
        .rounded(|| theme().radius)
        .child(
            text(|| store::tr("settings_controller_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text(|| store::tr("settings_controller_auth_title"))
                        .text_color(|| theme().muted_foreground),
                )
                .child(
                    text(|| {
                        store::read(|s| {
                            s.map(|s| {
                                format_controller_auth(&s.controller_auth, &Lang(&store::locale()))
                            })
                            .unwrap_or_else(|| store::tr("shell_readout_unknown"))
                        })
                    })
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(|| theme().foreground),
                ),
        )
        .child(
            when(
                move || seed.with(Option::is_some),
                move || {
                    view()
                        .flex_col()
                        .gap_2()
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    text(|| store::tr("settings_controller_port_label"))
                                        .text_color(|| theme().foreground),
                                )
                                .child(ui_widgets::numeric_action_label(
                                    IconSemantic::Plug,
                                    TextRole::NumericSmall,
                                    || theme().muted_foreground,
                                    move || {
                                        seed.with(|s| {
                                            s.as_ref()
                                                .map(|s| s.port.to_string())
                                                .unwrap_or_default()
                                        })
                                    },
                                )),
                        )
                        .child(
                            styled_input()
                                .test_id("controller-port")
                                .value(move || port.get())
                                .on_change(move |v: &str| {
                                    port.set(v.to_owned());
                                    verified.set(None);
                                })
                                .px_3()
                                .py_2(),
                        )
                        .child(
                            when(
                                move || binding(&port.get()).is_none(),
                                || {
                                    text(|| store::tr("settings_admin_invalid_port"))
                                        .text_color(|| theme().destructive)
                                },
                            )
                            .otherwise(view),
                        )
                        .child(modes())
                        .child(
                            text(|| store::tr("settings_controller_secret_hint"))
                                .text_color(|| theme().muted_foreground),
                        )
                        .child(
                            button()
                                .test_id("controller-apply")
                                .self_start()
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().primary)
                                .disabled(move || busy.get() || command.with(Option::is_none))
                                .on_press(move || {
                                    let Some(reviewed) = seed.get() else {
                                        return;
                                    };
                                    if busy.get()
                                        || store::read(controller_seed).as_ref() != Some(&reviewed)
                                    {
                                        return;
                                    }
                                    let Some(intent) = write(&reviewed, &port.get(), managed.get())
                                    else {
                                        return;
                                    };
                                    // Capture the host and rendered scope on the press.
                                    let command = store::dispatch_output(intent);
                                    busy.set(true);
                                    verified.set(None);
                                    // The Ready controls may go away without ending the Settings page.
                                    page.run(|| {
                                        spawn(async move {
                                            if store::read(controller_seed).as_ref()
                                                == Some(&reviewed)
                                                && let Ok(CommandOutput::ControllerEndpointApplied(
                                                    receipt,
                                                )) = command.await
                                                && store::read(|s| s?.core.scope()).as_ref()
                                                    == Some(&reviewed.scope)
                                                && let Some(port) = receipt.observation.port()
                                            {
                                                verified.set(Some(ControllerSeed {
                                                    scope: reviewed.scope,
                                                    revision: receipt.observation.revision,
                                                    port,
                                                }));
                                            }
                                            busy.set(false);
                                        });
                                    });
                                })
                                .child(
                                    text(|| store::tr("settings_controller_apply"))
                                        .text_color(|| theme().primary_foreground),
                                ),
                        )
                        .child(
                            when(
                                move || {
                                    verified.with(|v| {
                                        v.as_ref().is_some_and(|readback| {
                                            seed.with(|s| s.as_ref() == Some(readback))
                                        })
                                    })
                                },
                                || {
                                    text(|| store::tr("settings_controller_apply_success"))
                                        .text_color(|| theme().foreground)
                                },
                            )
                            .otherwise(view),
                        )
                },
            )
            .otherwise(|| {
                text(|| store::tr("common_unavailable")).text_color(|| theme().muted_foreground)
            }),
        )
}

fn can_probe(snapshot: Option<&SurfaceSnapshot>) -> bool {
    snapshot.is_some_and(|s| {
        s.capabilities.supports(Capability::Tun)
            && !matches!(
                s.mtu.state,
                MtuProbeState::Probing | MtuProbeState::Unsupported
            )
    })
}

pub(super) fn network() -> impl IntoElement {
    let probe = signal(false);
    let ipv6_busy = signal(false);
    let ipv6 = computed(|| store::read(|s| s?.pages.settings.data.as_ref()?.ipv6_routing));
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .bg(|| theme().card)
        .rounded(|| theme().radius)
        .child(
            text(|| store::tr("settings_mtu_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            text(|| {
                store::read(|s| {
                    s.map(|s| format_mtu(&s.mtu, &Lang(&store::locale())))
                        .unwrap_or_else(|| store::tr("shell_readout_unknown"))
                })
            })
            .text_color(|| theme().muted_foreground),
        )
        .child(
            button()
                .test_id("tun-mtu-probe")
                .self_start()
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .disabled(move || probe.get() || !store::read(can_probe))
                .on_press(move || {
                    if store::read(can_probe) {
                        store::run_once(probe, CommandIntent::ProbeTunMtu);
                    }
                })
                .child(
                    text(|| store::tr("settings_mtu_probe_action")).text_color(move || {
                        if store::read(can_probe) {
                            theme().foreground
                        } else {
                            theme().muted_foreground
                        }
                    }),
                ),
        )
        .child(
            text(|| store::tr("settings_ipv6_routing"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            button()
                .self_start()
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .disabled(move || {
                    ipv6_busy.get()
                        || ipv6.with(Option::is_none)
                        || !store::read(|s| {
                            s.is_some_and(|s| s.capabilities.supports(Capability::Ipv6Routing))
                        })
                })
                .on_press(move || {
                    if let Some(current) = ipv6.get() {
                        store::run_once(
                            ipv6_busy,
                            CommandIntent::SetIpv6Routing {
                                enabled: !current.enabled,
                            },
                        );
                    }
                })
                .child(
                    text(move || format_ipv6(ipv6.get().as_ref(), &Lang(&store::locale())))
                        .text_color(|| theme().foreground),
                ),
        )
}

/// The host's own recovery facts: the system proxy's recorded startup
/// recovery and the roaming interface observation.
///
/// The retry and the repair are typed owner commands; this section renders
/// the owner's status and offers the command only while the owner records a
/// recoverable failure.
pub(super) fn recovery() -> impl IntoElement {
    let proxy_busy = signal(false);
    let roaming_busy = signal(false);
    let snapshot = computed(store::snapshot);
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .bg(|| theme().card)
        .rounded(|| theme().radius)
        .child(
            text(|| store::tr("settings_system_proxy_status_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            text(move || {
                let locale = store::locale();
                let lang = Lang(&locale);
                match snapshot.get().as_ref() {
                    Some(snapshot) => system_proxy_status(
                        &snapshot.system_proxy,
                        &snapshot.system_proxy_recovery,
                        &lang,
                    ),
                    None => lang.text("system_proxy_status_unknown").into_owned(),
                }
            })
            .test_id("settings-system-proxy-status")
            .text_color(|| theme().muted_foreground),
        )
        .child(
            button()
                .test_id("settings-system-proxy-recover")
                .self_start()
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .disabled(move || {
                    proxy_busy.get() || !proxy_recovery_failed(snapshot.get().as_ref())
                })
                .on_press(move || {
                    if proxy_recovery_failed(snapshot.get().as_ref()) {
                        store::run_once(proxy_busy, CommandIntent::RecoverSystemProxy);
                    }
                })
                .child(text(|| store::tr("common_retry")).text_color(move || theme().foreground)),
        )
        .child(
            text(|| store::tr("net_roam_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            text(move || {
                let locale = store::locale();
                let lang = Lang(&locale);
                match snapshot.get().as_ref() {
                    Some(snapshot) => roaming_status(&snapshot.network_roaming.status, &lang),
                    None => lang.text("net_roam_status_unknown").into_owned(),
                }
            })
            .test_id("settings-network-roaming-status")
            .text_color(|| theme().muted_foreground),
        )
        .child(
            text(move || {
                let locale = store::locale();
                let lang = Lang(&locale);
                match snapshot.get().as_ref() {
                    Some(snapshot) => roaming_route(&snapshot.network_roaming, &lang),
                    None => lang.text("net_roam_no_event").into_owned(),
                }
            })
            .test_id("settings-network-roaming-route")
            .text_color(|| theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    button()
                        .test_id("settings-network-roaming-refresh")
                        .px_3()
                        .py_2()
                        .rounded(|| theme().radius)
                        .bg(|| theme().sidebar_accent)
                        .disabled(move || {
                            roaming_busy.get()
                                || !store::read(|s| {
                                    s.is_some_and(|s| {
                                        s.capabilities.supports(Capability::NetworkRoaming)
                                    })
                                })
                        })
                        .on_press(move || {
                            store::run_once(roaming_busy, CommandIntent::RefreshNetworkRoaming);
                        })
                        .child(
                            text(|| store::tr("refresh")).text_color(move || theme().foreground),
                        ),
                )
                .child(
                    button()
                        .test_id("settings-network-roaming-repair")
                        .px_3()
                        .py_2()
                        .rounded(|| theme().radius)
                        .bg(|| theme().sidebar_accent)
                        .disabled(move || {
                            roaming_busy.get()
                                || !store::read(|s| {
                                    s.is_some_and(|s| {
                                        s.capabilities.supports(Capability::NetworkRoaming)
                                    })
                                })
                        })
                        .on_press(move || {
                            store::run_once(roaming_busy, CommandIntent::RepairNetworkRoutes);
                        })
                        .child(
                            text(|| store::tr("net_roam_btn_reconnect"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
}

/// Whether the owner recorded a system-proxy startup recovery failure.
fn proxy_recovery_failed(snapshot: Option<&SurfaceSnapshot>) -> bool {
    snapshot.is_some_and(|snapshot| {
        matches!(
            snapshot.system_proxy_recovery.status,
            SystemProxyRecoveryStatus::Failed { .. }
        )
    })
}

pub(super) fn pac_editor() -> impl IntoElement {
    let source = computed(|| {
        store::read(|s| {
            let s = s?;
            Some((s.core.scope()?, s.pages.settings.data.as_ref()?.pac.clone()))
        })
    });
    let can_edit = computed(move || {
        source.with(|v| {
            v.as_ref()
                .is_some_and(|(_, p)| !matches!(p.state, PacServiceState::Unavailable { .. }))
        }) && store::read(|s| s.is_some_and(|s| s.capabilities.supports(Capability::PacService)))
    });
    let busy = signal(false);
    let enabled = signal(false);
    let domains = signal(String::new());
    effect(move || {
        if let Some((_, snapshot)) = source.get() {
            enabled.set(matches!(snapshot.state, PacServiceState::Running { .. }));
            domains.set(snapshot.bypass_domains.join(", "));
        }
    });
    let intent = computed(move || {
        let (_, snapshot) = source.get()?;
        let mut model = SettingsPageModel::default();
        model.observe_pac(&snapshot);
        model.edit_pac(|draft| {
            draft.enabled = enabled.get();
            draft.bypass_domains = domains
                .get()
                .split([',', ';', '\n'])
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
                .collect();
        });
        model.pac_intent()
    });
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .bg(|| theme().card)
        .rounded(|| theme().radius)
        .child(
            text(|| store::tr("settings_pac_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            text(move || {
                source.with(|source| {
                    source
                        .as_ref()
                        .map(|(_, p)| pac(p, &Lang(&store::locale())))
                        .unwrap_or_else(|| store::tr("shell_readout_unknown"))
                })
            })
            .text_color(|| theme().muted_foreground),
        )
        .child(
            when(
                move || can_edit.get(),
                move || {
                    view()
                        .flex_col()
                        .gap_2()
                        .child(
                            button()
                                .self_start()
                                .selected(move || enabled.get())
                                .disabled(move || busy.get())
                                .on_press(move || enabled.update(|v| *v = !*v))
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().sidebar_accent)
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            text(|| store::tr("pac_enable_service"))
                                                .text_color(|| theme().foreground),
                                        )
                                        .child(ui::reactive_badge(
                                            move || {
                                                store::tr(if enabled.get() {
                                                    "enabled"
                                                } else {
                                                    "disabled"
                                                })
                                            },
                                            move || {
                                                if enabled.get() {
                                                    ui::Tone::Success
                                                } else {
                                                    ui::Tone::Neutral
                                                }
                                            },
                                        )),
                                ),
                        )
                        .child(
                            text(|| store::tr("settings_pac_bypass_label"))
                                .text_color(|| theme().muted_foreground),
                        )
                        .child(
                            styled_input()
                                .test_id("pac-bypass")
                                .value(move || domains.get())
                                .on_change(move |v: &str| domains.set(v.to_owned()))
                                .px_3()
                                .py_2(),
                        )
                        .child(
                            button()
                                .self_start()
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().primary)
                                .disabled(move || busy.get() || intent.with(Option::is_none))
                                .on_press(move || {
                                    if let Some(command) = intent.get() {
                                        store::run_once(busy, command);
                                    }
                                })
                                .child(
                                    text(|| store::tr("settings_pac_apply_action"))
                                        .text_color(|| theme().primary_foreground),
                                ),
                        )
                },
            )
            .otherwise(view),
        )
}

#[cfg(test)]
mod tests {
    use super::super::tests::fixture_snapshot;
    use super::*;
    use infiltrator_contract::capability::{Availability, CapabilityStatus};
    use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};

    #[test]
    fn controller_edit_requires_observed_port_and_exact_revision() {
        let mut s = fixture_snapshot();
        s.core.identity = Some(CoreIdentity::new(
            EngineId::new("engine").unwrap(),
            CoreInstanceId::new("test").unwrap(),
            None,
        ));
        assert!(controller_seed(Some(&s)).is_none());
        let page = s.pages.settings.data.as_mut().unwrap();
        page.controller_port = Some(8080);
        page.controller_revision = 31;
        let seed = controller_seed(Some(&s)).unwrap();
        for raw in ["", "0", "65536", "127.0.0.1:9090", "8080"] {
            assert!(write(&seed, raw, false).is_none());
        }
        assert_eq!(
            write(&seed, " 9090 ", true),
            Some(CommandIntent::ApplyControllerEndpoint {
                intent: ControllerEndpointIntent {
                    expected_revision: 31,
                    binding: ControllerBinding::HttpLoopback { port: 9090 },
                    secret: ControllerSecretIntent::Managed
                }
            })
        );
        s.pages.settings.data.as_mut().unwrap().controller_revision += 1;
        assert_ne!(Some(seed), controller_seed(Some(&s)));
    }

    #[test]
    fn probe_requires_capability_and_cannot_reenter_or_override_unsupported() {
        let mut s = fixture_snapshot();
        assert!(!can_probe(Some(&s)));
        s.capabilities.entries = vec![CapabilityStatus {
            capability: Capability::Tun,
            availability: Availability::Supported,
        }];
        s.mtu.state = MtuProbeState::Unknown;
        assert!(can_probe(Some(&s)));
        for state in [MtuProbeState::Probing, MtuProbeState::Unsupported] {
            s.mtu.state = state;
            assert!(!can_probe(Some(&s)));
        }
    }
}
