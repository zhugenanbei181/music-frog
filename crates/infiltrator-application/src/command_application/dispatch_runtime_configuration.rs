//! Runtime configuration write commands for `CommandApplication`.
//!
//! TUN, LAN, IPv6 and DNS writes all resolve a validated Core scope and then
//! delegate to `RuntimeConfigurationApplication`. Keeping the scope gate and
//! the write arms together preserves one owner for that contract.

use super::*;
use crate::runtime_configuration_application::RuntimeConfigurationApplication;
use infiltrator_contract::dns::DnsSettingsPatch;
use infiltrator_contract::lan::LanCredentials;
use infiltrator_contract::tun::TunStack;
use infiltrator_ports::runtime_configuration::LanAuthenticationUpdate;
use lurker_core_contract::error::ErrorCode;
use lurker_core_contract::identity::CoreScope;

/// Explicit binary toggle for runtime configuration writes.
///
/// `CommandIntent` carries the wire-level boolean; this typed value is the
/// only form accepted by the write helpers so a phase-like boolean never
/// leaks across the owner boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RuntimeToggle {
    Enabled,
    Disabled,
}

impl RuntimeToggle {
    pub(super) const fn from_enabled(enabled: bool) -> Self {
        if enabled {
            Self::Enabled
        } else {
            Self::Disabled
        }
    }

    pub(super) const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

impl CommandApplication {
    pub(super) fn configuration_for_scope(
        &self,
        scope: Option<&CoreScope>,
    ) -> Result<RuntimeConfigurationApplication, Failure> {
        let scope = scope.ok_or_else(|| {
            Failure::new(
                ErrorCode::NotReady,
                "Core configuration command has no validated scope",
                false,
            )
        })?;
        Ok(RuntimeConfigurationApplication::new(
            scope.clone(),
            self.runtime_configuration_ports()?,
        ))
    }

    pub(super) async fn execute_apply_dns_settings(
        &self,
        patch: DnsSettingsPatch,
    ) -> Result<(), Failure> {
        self.configuration()?
            .apply_dns_settings_with_access(self.profile_access(), patch)
            .await
            .map(|_| ())
    }

    pub(super) async fn execute_set_tun_stack(
        &self,
        scope: Option<&CoreScope>,
        stack: TunStack,
    ) -> Result<(), Failure> {
        self.configuration_for_scope(scope)?
            .set_tun_stack(stack)
            .await
            .map(|_| ())
    }

    pub(super) async fn execute_toggle_tun(
        &self,
        scope: Option<&CoreScope>,
        toggle: RuntimeToggle,
    ) -> Result<(), Failure> {
        self.configuration_for_scope(scope)?
            .set_tun_enabled(toggle.is_enabled())
            .await
            .map(|_| ())
    }

    pub(super) async fn execute_set_tun_auto_route(
        &self,
        scope: Option<&CoreScope>,
        toggle: RuntimeToggle,
    ) -> Result<(), Failure> {
        self.configuration_for_scope(scope)?
            .set_tun_auto_route(toggle.is_enabled())
            .await
            .map(|_| ())
    }

    pub(super) async fn execute_set_tun_strict_route(
        &self,
        scope: Option<&CoreScope>,
        toggle: RuntimeToggle,
    ) -> Result<(), Failure> {
        self.configuration_for_scope(scope)?
            .set_tun_strict_route(toggle.is_enabled())
            .await
            .map(|_| ())
    }

    pub(super) async fn execute_probe_tun_mtu(
        &self,
        scope: Option<&CoreScope>,
    ) -> Result<(), Failure> {
        let configuration_ports = self.runtime_configuration_ports()?;
        let scope = scope.ok_or_else(|| {
            Failure::new(
                ErrorCode::NotReady,
                "TUN MTU apply has no validated Core scope",
                false,
            )
        })?;
        let snapshot = self
            .mtu()?
            .probe_and_apply(configuration_ports, scope.clone())
            .await;
        match snapshot.state {
            MtuProbeState::Ready => Ok(()),
            MtuProbeState::Unsupported => Err(Failure::unsupported(
                "current host does not expose physical-link MTU probing",
            )),
            MtuProbeState::Failed { failure } => Err(failure),
            MtuProbeState::Unknown | MtuProbeState::Probing => Err(Failure::new(
                ErrorCode::InvalidState,
                "MTU probe did not reach a terminal state",
                true,
            )),
        }
    }

    pub(super) async fn execute_set_lan_sharing(
        &self,
        scope: Option<&CoreScope>,
        toggle: RuntimeToggle,
        mixed_port: u16,
        bind_address: String,
    ) -> Result<(), Failure> {
        self.configuration_for_scope(scope)?
            .set_lan_sharing(toggle.is_enabled(), mixed_port, &bind_address)
            .await
            .map(|_| ())
    }

    pub(super) async fn execute_set_lan_security(
        &self,
        scope: Option<&CoreScope>,
        allowed_ips: Vec<String>,
        disallowed_ips: Vec<String>,
        skip_auth_prefixes: Vec<String>,
        authentication: RuntimeToggle,
        credentials: Option<LanCredentials>,
    ) -> Result<(), Failure> {
        self.configuration_for_scope(scope)?
            .set_lan_security(
                &allowed_ips,
                &disallowed_ips,
                &skip_auth_prefixes,
                if authentication.is_enabled() {
                    let credentials = credentials.ok_or_else(|| {
                        Failure::new(
                            ErrorCode::InvalidInput,
                            "LAN authentication requires credentials",
                            false,
                        )
                    })?;
                    LanAuthenticationUpdate::Enabled(credentials)
                } else {
                    LanAuthenticationUpdate::Disabled
                },
            )
            .await
            .map(|_| ())
    }

    pub(super) async fn execute_set_ipv6_routing(
        &self,
        scope: Option<&CoreScope>,
        toggle: RuntimeToggle,
    ) -> Result<(), Failure> {
        self.configuration_for_scope(scope)?
            .set_ipv6_routing(toggle.is_enabled())
            .await
            .map(|_| ())
    }
}
