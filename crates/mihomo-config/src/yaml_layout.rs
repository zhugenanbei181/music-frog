//! Mihomo/Clash YAML layout facts owned by the Mihomo adapter.
//!
//! The neutral formatter only accepts an explicit layout policy. This module
//! is the single source of the canonical top-level key order for Mihomo and
//! builds the policy the adapter hands to that formatter.

use infiltrator_domain::yaml_edit::layout_policy::YamlLayoutPolicy;

/// Canonical Clash/Mihomo top-level key order. Keys outside this table keep
/// their relative order after the known ones; that is the documented layout
/// rule, not a claim that the table is exhaustive.
pub const CLASH_TOP_LEVEL_ORDER: &[&str] = &[
    "port",
    "socks-port",
    "redir-port",
    "tproxy-port",
    "mixed-port",
    "allow-lan",
    "bind-address",
    "mode",
    "log-level",
    "ipv6",
    "external-controller",
    "external-controller-tls",
    "external-controller-cors",
    "external-ui",
    "external-ui-name",
    "external-ui-url",
    "secret",
    "interface-name",
    "routing-mark",
    "tcp-concurrent",
    "unified-delay",
    "find-process-mode",
    "global-client-fingerprint",
    "keep-alive-interval",
    "keep-alive-idle",
    "geodata-mode",
    "geodata-loader",
    "geox-url",
    "geosite-matcher",
    "dns",
    "hosts",
    "sniffer",
    "tun",
    "listeners",
    "authentication",
    "skip-auth-prefixes",
    "profile",
    "proxies",
    "proxy-groups",
    "proxy-providers",
    "rule-providers",
    "rules",
    "sub-rules",
    "script",
    "experimental",
];

/// The explicit formatter layout policy for Mihomo documents.
pub fn clash_layout_policy() -> YamlLayoutPolicy {
    YamlLayoutPolicy::ReorderTopLevelKeys(CLASH_TOP_LEVEL_ORDER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_domain::yaml_edit::format::format_yaml;

    #[test]
    fn policy_carries_the_adapter_owned_clash_order() {
        assert_eq!(
            clash_layout_policy(),
            YamlLayoutPolicy::ReorderTopLevelKeys(CLASH_TOP_LEVEL_ORDER)
        );
        for key in [
            "mixed-port",
            "mode",
            "dns",
            "rules",
            "proxy-providers",
            "rule-providers",
        ] {
            assert!(CLASH_TOP_LEVEL_ORDER.contains(&key), "{key} must be known");
        }
    }

    #[test]
    fn formatter_reorders_only_with_the_injected_policy() {
        let input = "rules:\n  - MATCH,DIRECT\nmode: rule\nmixed-port: 7890\n";
        let ordered = format_yaml(input, clash_layout_policy()).expect("format with Clash policy");
        assert!(ordered.reordered_top_level_keys);
        assert!(ordered.content.starts_with("mixed-port: 7890\n"));

        let preserved =
            format_yaml(input, YamlLayoutPolicy::PreserveTopLevelOrder).expect("format preserved");
        assert!(!preserved.reordered_top_level_keys);
        assert_eq!(preserved.content, input);
    }
}
