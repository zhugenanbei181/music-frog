//! One member's inspection facts folded from its details
//! observation: the twelve shared fields the other surfaces'
//! inspection modals render, as (label, value) lines. Unobserved
//! facts render the shared unknown word; an unmeasured delay says
//! so instead of reading as a zero measurement.

use super::Lang;
use lurker_core_contract::outbound::details::{
    OutboundDetail, OutboundHealthObservation, OutboundObservation, OutboundProtocolObservation,
    OutboundUdpSupport,
};
use lurker_ui_presentation::copy::TextCatalog;

/// One member's twelve inspection facts as (label, value) lines,
/// folded from its details observation. Unobserved facts render
/// the shared unknown word; an unmeasured delay says so instead of
/// reading as a zero measurement. Mirrors the other surfaces'
/// inspection field set over the same typed detail.
pub(super) fn detail_lines(
    lang: &Lang<'_>,
    detail: Option<&OutboundDetail>,
) -> Vec<(String, String)> {
    let word = |key: &str| -> String { lang.text(key).into_owned() };
    let unknown = word("proxy_inspection_unknown");
    let millis = |value: Option<u32>| {
        value
            .map(|value| format!("{value} ms"))
            .unwrap_or_else(|| unknown.clone())
    };
    let Some(detail) = detail else {
        return [
            ("proxy_inspection_protocol", unknown.clone()),
            ("modal_server_addr", unknown.clone()),
            ("modal_port", unknown.clone()),
            ("modal_cipher", unknown.clone()),
            ("modal_udp", unknown.clone()),
            ("proxy_inspection_health", unknown.clone()),
            (
                "proxy_inspection_delay",
                word("proxy_inspection_unmeasured"),
            ),
            ("proxy_inspection_rtt_min", unknown.clone()),
            ("proxy_inspection_rtt_max", unknown.clone()),
            ("proxy_inspection_rtt_avg", unknown.clone()),
            ("proxy_inspection_egress", unknown.clone()),
            ("proxy_inspection_egress_time", unknown),
        ]
        .into_iter()
        .map(|(key, value)| (word(key), value))
        .collect();
    };
    let rtt = match &detail.rtt {
        OutboundObservation::Observed(stats) => Some(stats),
        OutboundObservation::Unknown | OutboundObservation::Unsupported => None,
    };
    let latest_egress = match &detail.historical_egress {
        OutboundObservation::Observed(samples) => samples.last(),
        OutboundObservation::Unknown | OutboundObservation::Unsupported => None,
    };
    let protocol = match &detail.protocol {
        OutboundProtocolObservation::Reported(protocol) => detail
            .protocol_display_name
            .clone()
            .unwrap_or_else(|| protocol.value().to_owned()),
        OutboundProtocolObservation::Unknown | OutboundProtocolObservation::Unsupported => {
            unknown.clone()
        }
    };
    let server = match &detail.endpoint {
        OutboundObservation::Observed(endpoint) => endpoint.host.clone(),
        OutboundObservation::Unknown | OutboundObservation::Unsupported => unknown.clone(),
    };
    let port = match &detail.endpoint {
        OutboundObservation::Observed(endpoint) => match endpoint.port {
            OutboundObservation::Observed(port) => port.to_string(),
            OutboundObservation::Unknown | OutboundObservation::Unsupported => unknown.clone(),
        },
        OutboundObservation::Unknown | OutboundObservation::Unsupported => unknown.clone(),
    };
    let cipher = match &detail.cipher {
        OutboundObservation::Observed(cipher) => detail
            .cipher_display_name
            .clone()
            .unwrap_or_else(|| cipher.value().to_owned()),
        OutboundObservation::Unknown | OutboundObservation::Unsupported => unknown.clone(),
    };
    let udp = match detail.udp {
        OutboundUdpSupport::Supported => word("proxy_inspection_supported"),
        OutboundUdpSupport::Unsupported => word("proxy_inspection_disabled"),
        OutboundUdpSupport::Unknown => unknown.clone(),
    };
    let health = match detail.health {
        OutboundHealthObservation::Healthy => word("proxy_inspection_alive"),
        OutboundHealthObservation::Unhealthy => word("proxy_inspection_dead"),
        OutboundHealthObservation::Unknown | OutboundHealthObservation::Unsupported => {
            unknown.clone()
        }
    };
    let delay = match detail.current_latency_ms {
        OutboundObservation::Observed(0) => word("proxy_inspection_unconfirmed_zero"),
        OutboundObservation::Observed(ms) => format!("{ms} ms"),
        OutboundObservation::Unknown => word("proxy_inspection_unmeasured"),
        OutboundObservation::Unsupported => unknown.clone(),
    };
    let egress = latest_egress
        .map(|sample| match &sample.country {
            Some(country) => format!("{} ({country})", sample.ip),
            None => sample.ip.clone(),
        })
        .unwrap_or_else(|| unknown.clone());
    let egress_time = latest_egress
        .and_then(|sample| sample.observed_at_epoch_ms)
        .map(|epoch| format!("{epoch} ms"))
        .unwrap_or_else(|| unknown.clone());
    [
        ("proxy_inspection_protocol", protocol),
        ("modal_server_addr", server),
        ("modal_port", port),
        ("modal_cipher", cipher),
        ("modal_udp", udp),
        ("proxy_inspection_health", health),
        ("proxy_inspection_delay", delay),
        (
            "proxy_inspection_rtt_min",
            millis(rtt.and_then(|stats| stats.min_ms)),
        ),
        (
            "proxy_inspection_rtt_max",
            millis(rtt.and_then(|stats| stats.max_ms)),
        ),
        (
            "proxy_inspection_rtt_avg",
            millis(rtt.and_then(|stats| stats.avg_ms)),
        ),
        ("proxy_inspection_egress", egress),
        ("proxy_inspection_egress_time", egress_time),
    ]
    .into_iter()
    .map(|(key, value)| (word(key), value))
    .collect()
}
