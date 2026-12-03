//! Live runtime configuration: query non-routing controller settings and
//! patch TUN/sniffer toggles through the runtime gateway.

use crate::port_conflict_application::application;
use crate::state::AppState;
use crate::state::runtime::{RuntimePatchRefusal, TunServiceInstallState};
use crate::types::app::ToastStatus;
use crate::types::message::bus::Message;
use crate::types::runtime::RuntimePatchSnapshot;
use iced::Task;
use infiltrator_application::runtime_configuration_application::RuntimeConfigurationApplication;
use infiltrator_application::runtime_control_projection::{
    ipv6_observation, lan_security_observation, runtime_control,
};
use infiltrator_application::service_mode_application::ServiceModeApplication;
use infiltrator_contract::lan::LanSharingSnapshot;
use infiltrator_contract::runtime_control::RuntimeControlStatus;
use infiltrator_contract::service_mode::{ServiceModeSnapshot, ServiceModeState};
use infiltrator_contract::system_toggle::{SystemToggle, SystemToggleState};
use infiltrator_contract::tun::TunStack;
use infiltrator_desktop::tun_service::TunServiceManager;
use infiltrator_ports::host_runtime::TunServiceStatus;
use infiltrator_ports::runtime_configuration::{
    ConfigurationObservation, LanSharingConfiguration, ObservedValue,
};
use infiltrator_presentation::dns_page_model::DnsOperation;
use infiltrator_presentation::system_toggle_projection;
use infiltrator_shared::i18n_interpolator::localize;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::error::ErrorCode;
use lurker_core_contract::error::{Failure, InfiltratorError};
use lurker_core_contract::identity::CoreScope;
use tokio::task::spawn_blocking;

impl AppState {
    fn runtime_configuration_scope(&self) -> Result<CoreScope, Failure> {
        self.runtime.core_lifecycle.scope().ok_or_else(|| {
            Failure::new(
                ErrorCode::NotReady,
                "live configuration requires an observed Core scope",
                false,
            )
        })
    }

    fn configuration_failure(&mut self, failure: Failure) -> Task<Message> {
        let error = InfiltratorError::Config(failure.message);
        self.set_error(&error);
        Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
    }

    pub(crate) fn runtime_unavailable(&mut self, operation: &str) -> Task<Message> {
        let copy_locale = self.shell.lang.clone();
        let error = InfiltratorError::Internal(localize(
            &copy_locale,
            "runtime_action_requires_core",
            &[("operation", operation.to_owned())],
        ));
        self.set_error(&error);
        Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
    }

    fn begin_runtime_patch(&mut self) -> Option<u64> {
        if self.runtime.runtime_patch_stage.is_applying()
            || self
                .runtime
                .routing_intent_actions
                .pending_change()
                .is_some()
        {
            return None;
        }
        if self.runtime.runtime.is_some() {
            let snapshot = RuntimePatchSnapshot {
                ipv6_enabled: self.runtime.ipv6_routing.enabled,
                tun_enabled: self.runtime.tun_enabled,
                tun_stack: self.editor.tun_stack.clone(),
                tun_stack_selector: self.runtime.tun_stack_config.active_stack.clone(),
                tun_auto_route: self.editor.tun_auto_route,
                tun_strict_route: self.editor.tun_strict_route,
                sniffer_enabled: self.editor.sniffer_enabled,
            };
            match self.runtime.begin_runtime_patch(snapshot) {
                Ok(()) => {}
                // Another patch still owns the stage; it stays in flight.
                Err(RuntimePatchRefusal::AlreadyApplying) => return None,
            }
            self.runtime.runtime_patch_token = self.runtime.runtime_patch_token.wrapping_add(1);
        }
        Some(self.runtime.runtime_patch_token)
    }

    fn restore_runtime_patch(&mut self) {
        if let Some(previous) = self.runtime.take_runtime_patch_snapshot() {
            self.runtime.ipv6_routing.enabled = previous.ipv6_enabled;
            self.runtime.tun_enabled = previous.tun_enabled;
            self.runtime.system_toggles = self
                .runtime
                .system_toggles
                .clone()
                .with_tun_readback(previous.tun_enabled);
            self.editor.tun_stack = previous.tun_stack;
            self.runtime.tun_stack_config.active_stack = previous.tun_stack_selector;
            self.editor.tun_auto_route = previous.tun_auto_route;
            self.editor.tun_strict_route = previous.tun_strict_route;
            self.editor.sniffer_enabled = previous.sniffer_enabled;
            self.refresh_tray();
        }
    }

    fn patch_tun_enabled(&mut self, enabled: bool) -> Task<Message> {
        let copy_locale = self.shell.lang.clone();
        let Some(rt) = self.runtime.runtime.clone() else {
            if enabled {
                let error = InfiltratorError::Privilege(
                    Lang(&copy_locale)
                        .tr("tun_start_requires_core")
                        .into_owned(),
                );
                self.set_error(&error);
                return Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error));
            }
            return Task::none();
        };
        let Some(token) = self.begin_runtime_patch() else {
            return Task::none();
        };
        let scope = match self.runtime_configuration_scope() {
            Ok(scope) => scope,
            Err(failure) => {
                let error = InfiltratorError::Config(failure.message);
                self.set_error(&error);
                return Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error));
            }
        };
        let generation = rt.lifecycle_port().generation();
        self.runtime.tun_enabled = Some(enabled);
        self.runtime.system_toggles = self
            .runtime
            .system_toggles
            .clone()
            .with_legacy_tun(Some(enabled))
            .with_pending(SystemToggle::Tun, enabled);
        self.refresh_tray();
        let configuration_ports = rt.runtime_configuration_ports();
        Task::perform(
            async move {
                RuntimeConfigurationApplication::new(scope, configuration_ports)
                    .set_tun_enabled(enabled)
                    .await
                    .map(|_| ())
                    .map_err(|failure| InfiltratorError::Config(failure.message))
            },
            move |result| Message::RuntimePatchResult(result, token, generation),
        )
    }

    pub(crate) fn install_or_start_tun_service(
        &mut self,
        status: TunServiceStatus,
    ) -> Task<Message> {
        let copy_locale = self.shell.lang.clone();
        let Some(runtime) = self.runtime.runtime.clone() else {
            return Task::done(Message::ShowToast(
                Lang(&copy_locale)
                    .tr("tun_prepare_requires_core")
                    .into_owned(),
                ToastStatus::Error,
            ));
        };
        self.shell.error_msg = None;
        self.editor.reset_dns_operation(DnsOperation::SaveTun);
        let binary = runtime.core_binary_path();
        self.runtime.tun_service_status = Some(status);
        self.runtime.service_mode = legacy_service_snapshot(status);
        self.runtime.tun_service_install_state = TunServiceInstallState::Installing;
        if let Some(service_mode) = runtime.service_mode_port() {
            return Task::perform(
                async move {
                    ServiceModeApplication::new(service_mode)
                        .prepare()
                        .await
                        .map_err(|failure| InfiltratorError::Privilege(failure.message))
                },
                Message::ServiceModePrepared,
            );
        }
        Task::perform(
            async move {
                spawn_blocking(move || match status {
                    TunServiceStatus::InstalledStopped => TunServiceManager::start_service(),
                    TunServiceStatus::NotInstalled | TunServiceStatus::MissingPrivilege => {
                        TunServiceManager::install_service(&binary)
                    }
                    TunServiceStatus::InstalledAndRunning | TunServiceStatus::Unsupported => Ok(()),
                })
                .await
                .map_err(|error| InfiltratorError::Privilege(error.to_string()))?
                .map_err(|error| InfiltratorError::Privilege(error.to_string()))
            },
            Message::TunServiceInstalled,
        )
    }

    /// Runtime config fetch and live patch toggles. Unmatched messages fall
    /// through to the next domain in the `update_core` chain.
    pub(super) fn update_core_runtime_config(&mut self, message: Message) -> Task<Message> {
        let copy_locale = self.shell.lang.clone();
        match message {
            Message::FetchRuntimeConfig => {
                if let Some(rt) = self.runtime.runtime.clone() {
                    let generation = rt.lifecycle_port().generation();
                    let scope = match self.runtime_configuration_scope() {
                        Ok(scope) => scope,
                        Err(failure) => {
                            return Task::done(Message::RuntimeConfigFetched(
                                Err(failure),
                                generation,
                            ));
                        }
                    };
                    let configuration_ports = rt.runtime_configuration_ports();
                    Task::perform(
                        async move {
                            RuntimeConfigurationApplication::new(scope, configuration_ports)
                                .observe_readout()
                                .await
                        },
                        move |result| Message::RuntimeConfigFetched(result, generation),
                    )
                } else {
                    Task::none()
                }
            }
            Message::RuntimeConfigFetched(result, generation) => {
                if generation != self.runtime.runtime_generation {
                    return Task::none();
                }
                match result {
                    Ok(config) => {
                        let observed = runtime_control(Some(&Ok(config.clone())));
                        self.runtime.runtime_control = observed.clone();
                        if let Some(ipv6) = ipv6_observation(&config) {
                            self.runtime.ipv6_routing = ipv6;
                        }
                        // The LAN sharing and LAN security drafts are owned
                        // by the shared settings page model: the observation
                        // becomes the committed baseline of the draft. The
                        // readback carries the owner's configuration revision,
                        // so a write can be fenced against the observation it
                        // was derived from.
                        // The LAN sharing readback is one observation: a read
                        // that knows the port but not the bind address is not
                        // a confirmed configuration, so the whole readback
                        // stays unobserved rather than being half-published.
                        let lan_sharing = lan_sharing_observation(&config.lan_sharing);
                        self.runtime
                            .settings_model
                            .observe_lan_sharing(lan_sharing.as_ref());
                        if let Some(security) = lan_security_observation(&config) {
                            let security_modified =
                                self.runtime.settings_model.lan_security_modified();
                            self.runtime.settings_model.observe_lan_security(&security);
                            if !security_modified {
                                self.runtime.settings_text.lan_allowed_ips =
                                    security.allowed_ips.join(", ");
                                self.runtime.settings_text.lan_disallowed_ips =
                                    security.disallowed_ips.join(", ");
                                self.runtime.settings_text.lan_skip_auth_prefixes =
                                    security.skip_auth_prefixes.join(", ");
                            }
                        }
                        self.runtime.tun_enabled = observed.tun_enabled;
                        self.runtime.system_toggles = self
                            .runtime
                            .system_toggles
                            .clone()
                            .with_tun_readback(observed.tun_enabled);
                        if let ObservedValue::Reported(nameserver) = &config.dns.value.nameserver {
                            self.editor.dns_nameservers = nameserver.clone();
                        }
                        if let ObservedValue::Reported(fallback) = &config.dns.value.fallback {
                            self.editor.dns_fallback_servers = fallback.clone();
                        }
                        if let ObservedValue::Reported(mode) = &config.dns.value.enhanced_mode {
                            self.editor.dns_enhanced_mode = mode.clone();
                        }
                        if let ObservedValue::Reported(stack) = &config.tun.value.stack {
                            self.editor.tun_stack = stack.clone();
                        }
                        if let ObservedValue::Reported(auto_route) = &config.tun.value.auto_route {
                            self.editor.tun_auto_route = *auto_route;
                        }
                        if let ObservedValue::Reported(strict_route) =
                            &config.tun.value.strict_route
                        {
                            self.editor.tun_strict_route = *strict_route;
                        }
                        if let ObservedValue::Reported(enabled) = &config.sniffer.value.enabled {
                            self.editor.sniffer_enabled = *enabled;
                        }
                        self.refresh_tray();
                    }
                    Err(failure) => {
                        self.runtime.runtime_control.status = RuntimeControlStatus::Failed {
                            failure: failure.clone(),
                        };
                        self.runtime.system_toggles.tun = SystemToggleState::Failed {
                            failure: failure.clone(),
                        };
                        self.shell.error_msg = Some(failure.message);
                    }
                }
                Task::none()
            }
            Message::SetIpv6Routing(enabled) => {
                let Some(rt) = self.runtime.runtime.clone() else {
                    return self.runtime_unavailable(
                        Lang(&copy_locale).tr("runtime_action_ipv6").as_ref(),
                    );
                };
                let Some(token) = self.begin_runtime_patch() else {
                    return Task::none();
                };
                let scope = match self.runtime_configuration_scope() {
                    Ok(scope) => scope,
                    Err(failure) => return self.configuration_failure(failure),
                };
                let generation = rt.lifecycle_port().generation();
                self.runtime.ipv6_routing.enabled = enabled;
                let configuration_ports = rt.runtime_configuration_ports();
                Task::perform(
                    async move {
                        RuntimeConfigurationApplication::new(scope, configuration_ports)
                            .set_ipv6_routing(enabled)
                            .await
                            .map(|_| ())
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    move |result| Message::RuntimePatchResult(result, token, generation),
                )
            }
            Message::SetTunEnabled(enabled) => {
                if self.runtime.runtime.is_none() {
                    return self
                        .runtime_unavailable(Lang(&copy_locale).tr("runtime_action_tun").as_ref());
                }
                let toggle_snapshot = self
                    .runtime
                    .system_toggles
                    .clone()
                    .with_legacy_tun(self.runtime.tun_enabled);
                if let Err(failure) =
                    system_toggle_projection::intent(&toggle_snapshot, SystemToggle::Tun, enabled)
                {
                    let error = InfiltratorError::Privilege(failure.message);
                    self.set_error(&error);
                    return Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error));
                }
                self.runtime.system_toggles = toggle_snapshot;
                if enabled && let Some(runtime) = self.runtime.runtime.clone() {
                    let status = runtime.tun_service_status();
                    self.runtime.tun_service_status = Some(status);
                    match status {
                        TunServiceStatus::InstalledAndRunning => {}
                        TunServiceStatus::InstalledStopped
                        | TunServiceStatus::NotInstalled
                        | TunServiceStatus::MissingPrivilege => {
                            return self.install_or_start_tun_service(status);
                        }
                        TunServiceStatus::Unsupported => {
                            let error = InfiltratorError::Privilege(
                                Lang(&copy_locale)
                                    .tr("tun_service_unavailable")
                                    .into_owned(),
                            );
                            self.set_error(&error);
                            return Task::done(Message::ShowToast(
                                error.to_string(),
                                ToastStatus::Error,
                            ));
                        }
                    }
                }
                self.patch_tun_enabled(enabled)
            }
            Message::InstallTunService => {
                let Some(runtime) = self.runtime.runtime.clone() else {
                    let error = InfiltratorError::Privilege(
                        Lang(&copy_locale)
                            .tr("tun_prepare_requires_core")
                            .into_owned(),
                    );
                    self.set_error(&error);
                    return Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error));
                };
                let status = runtime.tun_service_status();
                self.runtime.tun_service_status = Some(status);
                match status {
                    TunServiceStatus::InstalledAndRunning => Task::done(Message::ShowToast(
                        Lang(&copy_locale).tr("tun_service_ready").into_owned(),
                        ToastStatus::Success,
                    )),
                    TunServiceStatus::InstalledStopped
                    | TunServiceStatus::NotInstalled
                    | TunServiceStatus::MissingPrivilege => {
                        self.install_or_start_tun_service(status)
                    }
                    TunServiceStatus::Unsupported => {
                        let error = InfiltratorError::Privilege(
                            Lang(&copy_locale)
                                .tr("tun_service_unavailable")
                                .into_owned(),
                        );
                        self.set_error(&error);
                        Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                    }
                }
            }
            Message::RefreshTunServiceStatus => {
                let Some(runtime) = self.runtime.runtime.clone() else {
                    self.runtime.tun_service_status = None;
                    return Task::none();
                };
                let status_runtime = runtime.clone();
                Task::perform(
                    spawn_blocking(move || status_runtime.tun_service_status()),
                    |result| match result {
                        Ok(status) => Message::TunServiceStatusLoaded(Ok(status)),
                        Err(error) => Message::TunServiceStatusLoaded(Err(
                            InfiltratorError::Privilege(error.to_string()),
                        )),
                    },
                )
            }
            Message::TunServiceStatusLoaded(result) => {
                match result {
                    Ok(status) => self.runtime.tun_service_status = Some(status),
                    Err(error) => self.set_error(&error),
                }
                Task::none()
            }
            Message::TunServiceInstalled(result) => {
                self.runtime.tun_service_install_state = TunServiceInstallState::Idle;
                match result {
                    Ok(()) => {
                        self.runtime.tun_service_status = self
                            .runtime
                            .runtime
                            .as_ref()
                            .map(|runtime| runtime.tun_service_status());
                        self.patch_tun_enabled(true)
                    }
                    Err(error) => {
                        self.set_error(&error);
                        Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                    }
                }
            }
            Message::ServiceModePrepared(result) => {
                self.runtime.tun_service_install_state = TunServiceInstallState::Idle;
                match result {
                    Ok(snapshot) => {
                        self.runtime.service_mode = snapshot;
                        self.runtime.tun_service_status = Some(tun_status(snapshot.state));
                        self.patch_tun_enabled(true)
                    }
                    Err(error) => {
                        self.set_error(&error);
                        Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                    }
                }
            }
            Message::RepairPortConflicts => {
                let application = match application() {
                    Ok(application) => application,
                    Err(error) => {
                        self.set_error(&error);
                        return Task::done(Message::ShowToast(
                            error.to_string(),
                            ToastStatus::Error,
                        ));
                    }
                };
                Task::perform(
                    async move {
                        application
                            .repair()
                            .await
                            .map_err(|failure| InfiltratorError::Privilege(failure.message))
                    },
                    Message::PortConflictsRepaired,
                )
            }
            Message::PortConflictsRepaired(result) => match result {
                Ok(snapshot) => {
                    let had_conflicts = self.runtime.port_conflicts.has_conflicts();
                    self.runtime.port_conflicts = snapshot;
                    let message = if had_conflicts && !self.runtime.port_conflicts.has_conflicts() {
                        Lang(&copy_locale).tr("port_conflict_repaired").into_owned()
                    } else {
                        Lang(&copy_locale).tr("port_check_completed").into_owned()
                    };
                    Task::done(Message::ShowToast(message.to_owned(), ToastStatus::Success))
                }
                Err(error) => {
                    self.set_error(&error);
                    Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                }
            },
            Message::SetTunStack(stack) => {
                let parsed = match TunStack::parse(&stack) {
                    Some(stack) if stack.is_live_supported() => stack,
                    Some(stack) => {
                        let error = InfiltratorError::Config(format!(
                            "TUN stack {} is reference-only",
                            stack.as_str()
                        ));
                        self.set_error(&error);
                        return Task::done(Message::ShowToast(
                            error.to_string(),
                            ToastStatus::Error,
                        ));
                    }
                    None => {
                        let error = InfiltratorError::Config(
                            "unsupported tun stack: expected gvisor, system, or mixed".to_owned(),
                        );
                        self.set_error(&error);
                        return Task::done(Message::ShowToast(
                            error.to_string(),
                            ToastStatus::Error,
                        ));
                    }
                };
                let Some(rt) = self.runtime.runtime.clone() else {
                    return self.runtime_unavailable(
                        Lang(&copy_locale).tr("runtime_action_tun_stack").as_ref(),
                    );
                };
                let Some(token) = self.begin_runtime_patch() else {
                    return Task::none();
                };
                let scope = match self.runtime_configuration_scope() {
                    Ok(scope) => scope,
                    Err(failure) => return self.configuration_failure(failure),
                };
                let generation = rt.lifecycle_port().generation();
                self.editor.tun_stack = parsed.as_str().to_owned();
                self.runtime.tun_stack_config.active_stack = parsed.as_str().to_owned();
                let configuration_ports = rt.runtime_configuration_ports();
                Task::perform(
                    async move {
                        RuntimeConfigurationApplication::new(scope, configuration_ports)
                            .set_tun_stack(parsed)
                            .await
                            .map(|_| ())
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    move |result| Message::RuntimePatchResult(result, token, generation),
                )
            }
            Message::SetTunAutoRoute(enabled) => {
                let Some(rt) = self.runtime.runtime.clone() else {
                    return self.runtime_unavailable(
                        Lang(&copy_locale)
                            .tr("runtime_action_tun_auto_route")
                            .as_ref(),
                    );
                };
                let Some(token) = self.begin_runtime_patch() else {
                    return Task::none();
                };
                let scope = match self.runtime_configuration_scope() {
                    Ok(scope) => scope,
                    Err(failure) => return self.configuration_failure(failure),
                };
                let generation = rt.lifecycle_port().generation();
                self.editor.tun_auto_route = enabled;
                if !enabled {
                    self.editor.tun_strict_route = false;
                }
                let configuration_ports = rt.runtime_configuration_ports();
                Task::perform(
                    async move {
                        RuntimeConfigurationApplication::new(scope, configuration_ports)
                            .set_tun_auto_route(enabled)
                            .await
                            .map(|_| ())
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    move |result| Message::RuntimePatchResult(result, token, generation),
                )
            }
            Message::SetTunStrictRoute(enabled) => {
                let Some(rt) = self.runtime.runtime.clone() else {
                    return self.runtime_unavailable(
                        Lang(&copy_locale)
                            .tr("runtime_action_tun_strict_route")
                            .as_ref(),
                    );
                };
                let Some(token) = self.begin_runtime_patch() else {
                    return Task::none();
                };
                let scope = match self.runtime_configuration_scope() {
                    Ok(scope) => scope,
                    Err(failure) => return self.configuration_failure(failure),
                };
                let generation = rt.lifecycle_port().generation();
                self.editor.tun_strict_route = enabled;
                if enabled {
                    self.editor.tun_auto_route = true;
                }
                let configuration_ports = rt.runtime_configuration_ports();
                Task::perform(
                    async move {
                        RuntimeConfigurationApplication::new(scope, configuration_ports)
                            .set_tun_strict_route(enabled)
                            .await
                            .map(|_| ())
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    move |result| Message::RuntimePatchResult(result, token, generation),
                )
            }
            Message::SetSnifferEnabled(enabled) => {
                let Some(rt) = self.runtime.runtime.clone() else {
                    return self.runtime_unavailable(
                        Lang(&copy_locale).tr("runtime_action_sniffer").as_ref(),
                    );
                };
                let Some(token) = self.begin_runtime_patch() else {
                    return Task::none();
                };
                let scope = match self.runtime_configuration_scope() {
                    Ok(scope) => scope,
                    Err(failure) => return self.configuration_failure(failure),
                };
                let generation = rt.lifecycle_port().generation();
                self.editor.sniffer_enabled = enabled;
                let configuration_ports = rt.runtime_configuration_ports();
                Task::perform(
                    async move {
                        RuntimeConfigurationApplication::new(scope, configuration_ports)
                            .set_sniffer_enabled(enabled)
                            .await
                            .map(|_| ())
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    move |result| Message::RuntimePatchResult(result, token, generation),
                )
            }
            Message::RuntimePatchResult(result, token, generation) => {
                if token != self.runtime.runtime_patch_token
                    || generation != self.runtime.runtime_generation
                {
                    return Task::none();
                }
                match result {
                    Ok(_) => {
                        self.runtime.settle_runtime_patch();
                        Task::done(Message::FetchRuntimeConfig)
                    }
                    Err(error) => {
                        self.restore_runtime_patch();
                        self.set_error(&error);
                        Task::none()
                    }
                }
            }
            Message::OperationResult(result) => match result {
                Ok(_) => Task::done(Message::FetchRuntimeConfig),
                Err(e) => {
                    self.set_error(&e);
                    Task::none()
                }
            },
            other => self.update_core_rules(other),
        }
    }
}

/// The LAN sharing readback, as one fact.
///
/// The three configuration values are one observation: a read that knows the
/// port but not the bind address is not a confirmed configuration, so the
/// whole readback stays unobserved rather than being half-published.
fn lan_sharing_observation(
    observation: &ConfigurationObservation<LanSharingConfiguration>,
) -> Option<LanSharingSnapshot> {
    let enabled = match &observation.value.enabled {
        ObservedValue::Reported(value) => *value,
        ObservedValue::Unreported => return None,
    };
    let mixed_port = match &observation.value.mixed_port {
        ObservedValue::Reported(value) => *value,
        ObservedValue::Unreported => return None,
    };
    let bind_address = match &observation.value.bind_address {
        ObservedValue::Reported(value) => value.clone(),
        ObservedValue::Unreported => return None,
    };
    Some(LanSharingSnapshot::new(
        observation.revision.value(),
        enabled,
        mixed_port,
        bind_address,
    ))
}

fn tun_status(state: ServiceModeState) -> TunServiceStatus {
    match state {
        ServiceModeState::Ready => TunServiceStatus::InstalledAndRunning,
        ServiceModeState::InstalledStopped => TunServiceStatus::InstalledStopped,
        ServiceModeState::NotInstalled => TunServiceStatus::NotInstalled,
        ServiceModeState::MissingPrivilege => TunServiceStatus::MissingPrivilege,
        ServiceModeState::Unsupported | ServiceModeState::Unavailable => {
            TunServiceStatus::Unsupported
        }
    }
}

fn legacy_service_snapshot(status: TunServiceStatus) -> ServiceModeSnapshot {
    ServiceModeSnapshot {
        platform: Default::default(),
        state: match status {
            TunServiceStatus::InstalledAndRunning => ServiceModeState::Ready,
            TunServiceStatus::InstalledStopped => ServiceModeState::InstalledStopped,
            TunServiceStatus::NotInstalled => ServiceModeState::NotInstalled,
            TunServiceStatus::MissingPrivilege => ServiceModeState::MissingPrivilege,
            TunServiceStatus::Unsupported => ServiceModeState::Unsupported,
        },
    }
}
