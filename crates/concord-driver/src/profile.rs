//! Pure YAML decoding and the managed runtime overlay. Never log the body,
//! parser text, upstream diagnostics or controller credentials.

use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::profile_document::DocumentDiagnosticSnapshot;
use lurker_core_ports::error::PortError;
use serde_yaml_ng::{Mapping, Value};
use std::net::SocketAddr;

fn diagnostic(reason: &str) -> DocumentDiagnosticSnapshot {
    DocumentDiagnosticSnapshot {
        line: None,
        column: None,
        message: reason.into(),
    }
}

pub(super) fn parse(bytes: &[u8]) -> Result<Mapping, DocumentDiagnosticSnapshot> {
    let mut value: Value = serde_yaml_ng::from_slice(bytes).map_err(|error| {
        let location = error.location();
        DocumentDiagnosticSnapshot {
            line: location.as_ref().map(|at| at.line().saturating_sub(1)),
            column: location.as_ref().map(|at| at.column().saturating_sub(1)),
            message: "invalid Concord YAML syntax".into(),
        }
    })?;
    value
        .apply_merge()
        .map_err(|_| diagnostic("invalid Concord YAML merge"))?;
    match value {
        Value::Mapping(mapping) if mapping.keys().all(Value::is_string) => Ok(mapping),
        _ => Err(diagnostic("Concord expects one mapping with string keys")),
    }
}

pub(super) struct ManagedProfile(Mapping);

impl ManagedProfile {
    pub(super) fn new(bytes: &[u8]) -> Result<Self, PortError> {
        let mut mapping = parse(bytes).map_err(|error| configuration(&error.message))?;

        // The desktop port is a local client, not a second VPN owner, a
        // transparent interceptor or a host for public server listeners.
        for section in ["tun", "tuic-server", "mitm", "iptables"] {
            if let Some(value) = mapping.get(section) {
                let enabled = match value {
                    Value::Mapping(fields) => fields
                        .get("enable")
                        .is_some_and(|v| v.as_bool() != Some(false)),
                    Value::Bool(flag) => *flag,
                    Value::Null => false,
                    _ => true,
                };
                if enabled {
                    return Err(configuration(
                        "Concord desktop does not own VPN, interception or server mode",
                    ));
                }
            }
        }
        for key in [
            "listeners",
            "tunnels",
            "redir-port",
            "tproxy-port",
            "ss-config",
            "vmess-config",
        ] {
            if let Some(value) = mapping.get(key)
                && !(value.is_null()
                    || value.as_u64() == Some(0)
                    || value.as_str() == Some("")
                    || value.as_sequence().is_some_and(Vec::is_empty))
            {
                return Err(configuration(
                    "Concord desktop requires local client listeners only",
                ));
            }
        }
        if let Some(listen) = mapping.get("dns").and_then(|dns| dns.get("listen"))
            && !listen.is_null()
            && listen.as_str() != Some("")
            && !listen
                .as_str()
                .and_then(|s| s.parse::<SocketAddr>().ok())
                .is_some_and(|address| address.ip().is_loopback())
        {
            return Err(configuration(
                "Concord DNS must not listen outside loopback",
            ));
        }
        // These keys always belong to the driver, never to the selected
        // subscription. Strip alternatives before supplying the private pair.
        for key in [
            "secret",
            "external-controller",
            "external-controller-tls",
            "external-controller-unix",
            "external-controller-pipe",
            "external-controller-cors",
            "external-ui",
            "external-ui-name",
            "external-ui-url",
        ] {
            mapping.remove(key);
        }
        mapping.insert("allow-lan".into(), false.into());
        mapping.insert("bind-address".into(), "127.0.0.1".into());
        Ok(Self(mapping))
    }

    pub(super) fn render(&self, address: SocketAddr, secret: &str) -> Result<String, PortError> {
        let mut runtime = self.0.clone();
        runtime.insert("external-controller".into(), address.to_string().into());
        runtime.insert("secret".into(), secret.into());
        serde_yaml_ng::to_string(&runtime).map_err(|_| configuration("cannot render Concord YAML"))
    }
}

pub(super) fn configuration(message: &str) -> PortError {
    PortError::Rejected(Failure::new(ErrorCode::Configuration, message, false))
}
