use super::*;
use crate::view::proxies::node_cards::group_icon;
use crate::view::proxies_controls::{SORT_LABEL_KEYS, SORT_ORDERS};
use infiltrator_presentation::proxies_page_model::proxy_protocol_chip;
use lurker_core_contract::outbound::preferences::OutboundSortOrder;

#[test]
fn test_group_icon_mapping() {
    assert_eq!(group_icon("URLTest"), Icon::Zap);
    assert_eq!(group_icon("url-test"), Icon::Zap);
    assert_eq!(group_icon("UrlTest"), Icon::Zap);
    assert_eq!(group_icon("Fallback"), Icon::Shield);
    assert_eq!(group_icon("fallback"), Icon::Shield);
    assert_eq!(group_icon("LoadBalance"), Icon::ListChecks);
    assert_eq!(group_icon("load-balance"), Icon::ListChecks);
    assert_eq!(group_icon("Load-Balance"), Icon::ListChecks);
    assert_eq!(group_icon("Selector"), Icon::Globe);
    assert_eq!(group_icon("selector"), Icon::Globe);
    assert_eq!(group_icon("something_else"), Icon::Globe);
}

#[test]
fn test_proxy_protocol_chip() {
    assert_eq!(proxy_protocol_chip("Shadowsocks"), "Shadowsocks");
    assert_eq!(proxy_protocol_chip("ss"), "Shadowsocks");
    assert_eq!(proxy_protocol_chip("Vless"), "Vless");
    assert_eq!(proxy_protocol_chip("vless"), "Vless");
    assert_eq!(proxy_protocol_chip("vmess"), "VMess");
    assert_eq!(proxy_protocol_chip("VMess"), "VMess");
    assert_eq!(proxy_protocol_chip("Trojan"), "Trojan");
    assert_eq!(proxy_protocol_chip("trojan"), "Trojan");
    assert_eq!(proxy_protocol_chip("Hysteria2"), "Hysteria2");
    assert_eq!(proxy_protocol_chip("hy2"), "Hysteria2");
    assert_eq!(proxy_protocol_chip("wireguard"), "WireGuard");
    assert_eq!(proxy_protocol_chip("tuic"), "Tuic");
    assert_eq!(proxy_protocol_chip("http"), "HTTP");
    assert_eq!(proxy_protocol_chip("socks5"), "SOCKS5");
    assert_eq!(proxy_protocol_chip("snell"), "Snell");
    assert_eq!(proxy_protocol_chip("direct"), "Direct");
    assert_eq!(proxy_protocol_chip("reject"), "Reject");
    assert_eq!(proxy_protocol_chip("custom-proto"), "custom-proto");
    assert_eq!(proxy_protocol_chip(""), "Proxy");
}

#[test]
fn test_sort_options_use_the_shared_typed_order() {
    assert_eq!(SORT_ORDERS.len(), SORT_LABEL_KEYS.len());
    assert_eq!(
        SORT_ORDERS,
        [
            OutboundSortOrder::Default,
            OutboundSortOrder::LatencyAscending,
            OutboundSortOrder::LatencyDescending,
            OutboundSortOrder::NameAscending,
            OutboundSortOrder::NameDescending,
        ]
    );
    assert_eq!(
        SORT_LABEL_KEYS,
        [
            "outbound_sort_default",
            "outbound_sort_latency_ascending",
            "outbound_sort_latency_descending",
            "outbound_sort_name_ascending",
            "outbound_sort_name_descending",
        ]
    );
    assert_eq!(OutboundSortOrder::default(), OutboundSortOrder::Default);
}

/// test-intent: behavior
/// The Core lane's new quietest rung stays visible in both Iced pick lists.
#[test]
fn the_log_level_ladders_show_their_silent_rung() {
    use infiltrator_contract::command::CoreLogLevel;
    use infiltrator_contract::logs::LogLevel;

    assert!(LogLevel::ALL.contains(&LogLevel::Silent));
    assert_eq!(LogLevel::ALL.len(), 6);
    assert_eq!(LogLevel::Silent.label(), "SILENT");
    assert!(CoreLogLevel::ALL.contains(&CoreLogLevel::Silent));
    assert_eq!(CoreLogLevel::ALL.len(), 5);
    assert_eq!(CoreLogLevel::Silent.as_key(), "silent");
}
