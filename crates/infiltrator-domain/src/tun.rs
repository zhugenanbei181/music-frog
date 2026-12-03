use crate::error::DomainError;
use infiltrator_contract::profile_configuration::TunProfileConfiguration;
use infiltrator_contract::tun::TunStack;

pub fn validate_tun_config(config: &TunProfileConfiguration) -> Result<(), DomainError> {
    if let Some(stack) = config.stack.as_ref() {
        let parsed = TunStack::parse(stack);
        if parsed.is_none_or(|value| !value.is_live_supported()) {
            return Err(DomainError::invalid(format!(
                "unsupported tun stack: {}",
                stack
            )));
        }
    }
    if let Some(dns_hijack) = config.dns_hijack.as_ref() {
        for entry in dns_hijack {
            if entry.trim().is_empty() {
                return Err(DomainError::invalid("dns-hijack contains empty entry"));
            }
        }
    }
    if let Some(mtu) = config.mtu
        && mtu == 0
    {
        return Err(DomainError::invalid("mtu must be greater than 0"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::profile_configuration::TunProfilePatch;
    use infiltrator_contract::tun::{TunDnsMode, TunDnsModeUpdate, TunStackUpdate};

    #[test]
    fn test_validate_tun_rejects_stack() {
        let config = TunProfileConfiguration {
            stack: Some("invalid".to_string()),
            ..TunProfileConfiguration::default()
        };
        assert!(validate_tun_config(&config).is_err());
    }

    #[test]
    fn test_apply_patch() {
        let mut config = TunProfileConfiguration::default();
        let patch = TunProfilePatch {
            enable: Some(true),
            stack: TunStackUpdate::Set(TunStack::Gvisor),
            mtu: Some(1500),
            ..TunProfilePatch::default()
        };
        config.apply_patch(patch);
        assert_eq!(config.enable, Some(true));
        assert_eq!(config.stack, Some("gvisor".to_string()));
        assert_eq!(config.mtu, Some(1500));
    }

    #[test]
    fn test_apply_partial_patch_preserves_existing() {
        let mut config = TunProfileConfiguration {
            enable: Some(true),
            stack: Some("system".to_string()),
            mtu: Some(1400),
            ..TunProfileConfiguration::default()
        };

        let patch = TunProfilePatch {
            enable: Some(false),
            // Stack defaults to Keep; mtu is also left untouched.
            ..TunProfilePatch::default()
        };

        config.apply_patch(patch);

        assert_eq!(config.enable, Some(false));
        // Should preserve existing values
        assert_eq!(config.stack, Some("system".to_string()));
        assert_eq!(config.mtu, Some(1400));
    }

    #[test]
    fn dns_mode_is_preserved_and_has_distinct_keep_clear_set_effects() {
        let mut config = TunProfileConfiguration {
            dns_mode: Some(TunDnsMode::Hijack),
            ..TunProfileConfiguration::default()
        };
        config.apply_patch(TunProfilePatch {
            dns_mode: TunDnsModeUpdate::Keep,
            ..TunProfilePatch::default()
        });
        assert_eq!(config.dns_mode, Some(TunDnsMode::Hijack));

        config.apply_patch(TunProfilePatch {
            dns_mode: TunDnsModeUpdate::Set(TunDnsMode::Native),
            ..TunProfilePatch::default()
        });
        assert_eq!(config.dns_mode, Some(TunDnsMode::Native));

        config.apply_patch(TunProfilePatch {
            dns_mode: TunDnsModeUpdate::Clear,
            ..TunProfilePatch::default()
        });
        assert_eq!(config.dns_mode, None);
    }

    #[test]
    fn test_validate_tun_accepts_all_current_mihomo_stacks() {
        for stack in ["gvisor", "system", "mixed"] {
            let config = TunProfileConfiguration {
                stack: Some(stack.to_owned()),
                ..TunProfileConfiguration::default()
            };
            assert!(validate_tun_config(&config).is_ok(), "{stack}");
        }
    }

    #[test]
    fn test_validate_tun_config_errors() {
        // Invalid stack
        let config = TunProfileConfiguration {
            stack: Some("lwip".to_string()),
            ..TunProfileConfiguration::default()
        };
        assert!(validate_tun_config(&config).is_err());

        // Zero MTU
        let config = TunProfileConfiguration {
            mtu: Some(0),
            ..TunProfileConfiguration::default()
        };
        assert!(validate_tun_config(&config).is_err());

        // Empty dns_hijack
        let config = TunProfileConfiguration {
            dns_hijack: Some(vec![" ".to_string()]),
            ..TunProfileConfiguration::default()
        };
        assert!(validate_tun_config(&config).is_err());
    }
}
