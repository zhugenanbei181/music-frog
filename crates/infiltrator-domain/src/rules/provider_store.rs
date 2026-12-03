//! Rule-provider declarations and honest payload deconstruction
//! (DUAL-11-06/07).
//!
//! Everything here is pure: the caller supplies the profile declaration and
//! the bytes it read, and gets back real [`RuleDefinition`] values with an honest
//! skipped count. Nothing fabricates a rule when a source is missing.

use super::{RuleDefinition, RuleProviderSection};
use crate::mrs::unpack_mrs_to_rule_entries;
use infiltrator_contract::profile_configuration::{
    ProviderBehavior, ProviderFormat, RuleProviderDeclaration,
};
use std::str::from_utf8;

/// Refuse to load an absurd cache file instead of exhausting memory.
pub const MAX_PROVIDER_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Flatten the profile's `rule-providers` mapping in declaration order.
pub fn parse_rule_provider_declarations(
    providers: &RuleProviderSection,
) -> Vec<RuleProviderDeclaration> {
    providers
        .iter()
        .map(|(name, value)| RuleProviderDeclaration::from_value(name, value))
        .collect()
}

/// The real rules read out of one provider payload.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderDeconstruction {
    pub entries: Vec<RuleDefinition>,
    /// Non-comment payload lines that were rejected (empty/unsupported).
    pub skipped: usize,
    /// Rules the payload contained before mapping.
    pub considered: usize,
}

/// Map provider payload lines to routing rules for `behavior`.
///
/// * `domain` payloads carry bare domains → `DOMAIN-SUFFIX,<domain>,<target>`
/// * `ipcidr` payloads carry CIDRs → `IP-CIDR[6],<cidr>,<target>`
/// * `classical` payloads carry complete rules → the target is appended when
///   the line has exactly one field, otherwise the rule is kept verbatim
///
/// Returns the mapped entries and the number of lines that produced nothing.
pub fn unpack_provider_rules_with_behavior(
    rules: &[String],
    behavior: ProviderBehavior,
    target: &str,
) -> (Vec<RuleDefinition>, usize) {
    let target = target.trim();
    let mut entries = Vec::new();
    let mut skipped = 0usize;
    for raw in rules {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            skipped += 1;
            continue;
        }
        let rule = match behavior {
            ProviderBehavior::Domain => format!("DOMAIN-SUFFIX,{line},{target}"),
            ProviderBehavior::IpCidr => {
                if line.contains(':') {
                    format!("IP-CIDR6,{line},{target}")
                } else {
                    format!("IP-CIDR,{line},{target}")
                }
            }
            ProviderBehavior::Classical | ProviderBehavior::Unknown => {
                if line.contains(',') {
                    let fields = line.split(',').count();
                    if fields == 2 {
                        format!("{line},{target}")
                    } else {
                        line.to_owned()
                    }
                } else {
                    format!("DOMAIN-SUFFIX,{line},{target}")
                }
            }
        };
        entries.push(RuleDefinition {
            rule,
            enabled: true,
        });
    }
    (entries, skipped)
}

fn payload_lines_from_yaml(bytes: &[u8]) -> Result<Vec<String>, String> {
    let doc: serde_yaml_ng::Value =
        serde_yaml_ng::from_slice(bytes).map_err(|error| format!("provider yaml: {error}"))?;
    let sequences = ["payload", "rules"];
    let mut lines = Vec::new();
    let mapping = doc
        .as_mapping()
        .ok_or_else(|| "provider yaml is not a mapping with a payload field".to_owned())?;
    for key in sequences {
        let Some(value) = mapping.get(serde_yaml_ng::Value::String(key.to_owned())) else {
            continue;
        };
        let Some(items) = value.as_sequence() else {
            continue;
        };
        for item in items {
            if let Some(line) = item.as_str() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    lines.push(trimmed.to_owned());
                }
            }
        }
    }
    if lines.is_empty() {
        return Err("provider yaml declares no payload/rules entries".to_owned());
    }
    Ok(lines)
}

fn payload_lines_from_text(bytes: &[u8]) -> Result<Vec<String>, String> {
    let text = from_utf8(bytes).map_err(|error| format!("provider text: {error}"))?;
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("//"))
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        return Err("provider text contains no rules".to_owned());
    }
    Ok(lines)
}

/// Turn a provider's raw bytes into real rule entries for `target`.
///
/// `format: mrs` goes through the binary deconstructor; `yaml`/`text` go
/// through the behaviour-aware mapping. An unknown format is retried as YAML
/// and then as text so a mis-declared `format` still reads real rules.
pub fn deconstruct_provider_payload(
    bytes: &[u8],
    declaration: &RuleProviderDeclaration,
    target: &str,
) -> Result<ProviderDeconstruction, String> {
    if bytes.is_empty() {
        return Err(format!(
            "provider {} has an empty payload",
            declaration.name
        ));
    }
    if bytes.len() as u64 > MAX_PROVIDER_FILE_BYTES {
        return Err(format!(
            "provider {} payload is {} bytes, above the {} byte safety cap",
            declaration.name,
            bytes.len(),
            MAX_PROVIDER_FILE_BYTES
        ));
    }
    let lines = match declaration.format {
        ProviderFormat::Mrs => {
            let entries = unpack_mrs_to_rule_entries(bytes, target)
                .map_err(|error| format!("provider mrs: {error}"))?;
            return Ok(ProviderDeconstruction {
                considered: entries.len(),
                entries,
                skipped: 0,
            });
        }
        ProviderFormat::Yaml => payload_lines_from_yaml(bytes)?,
        ProviderFormat::Text => payload_lines_from_text(bytes)?,
        ProviderFormat::Unknown => match payload_lines_from_yaml(bytes) {
            Ok(lines) => lines,
            Err(yaml_error) => payload_lines_from_text(bytes)
                .map_err(|text_error| format!("{yaml_error}; {text_error}"))?,
        },
    };
    let considered = lines.len();
    let (entries, skipped) =
        unpack_provider_rules_with_behavior(&lines, declaration.behavior, target);
    if entries.is_empty() {
        return Err(format!(
            "provider {} payload produced no usable rules",
            declaration.name
        ));
    }
    Ok(ProviderDeconstruction {
        entries,
        skipped,
        considered,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(test)]
    use crate::mrs::Behavior;
    #[cfg(test)]
    use crate::mrs::MAGIC_STANDARD_MRS;
    #[cfg(test)]
    use crate::mrs::build_mrs_bytes;
    use serde_json::Value;
    use serde_json::json;

    fn declaration(name: &str, value: Value) -> RuleProviderDeclaration {
        RuleProviderDeclaration::from_value(name, &value)
    }

    #[test]
    fn declaration_flattens_real_profile_fields() {
        let decl = declaration(
            "ads",
            json!({
                "type": "http",
                "behavior": "domain",
                "format": "mrs",
                "url": "https://example.com/ads.mrs",
                "interval": 86400
            }),
        );
        assert_eq!(decl.provider_type, "http");
        assert_eq!(decl.behavior, ProviderBehavior::Domain);
        assert_eq!(decl.format, ProviderFormat::Mrs);
        assert_eq!(decl.url.as_deref(), Some("https://example.com/ads.mrs"));
        assert!(!decl.is_inline());
        assert!(decl.is_remote());

        let inline = declaration(
            "local",
            json!({ "type": "inline", "payload": ["a.com", " ", "b.com"] }),
        );
        assert!(inline.is_inline());
        assert_eq!(inline.format, ProviderFormat::Text);
        assert_eq!(inline.payload, vec!["a.com".to_owned(), "b.com".to_owned()]);
    }

    #[test]
    fn behaviour_maps_payload_lines_to_real_rules() {
        let (domain, skipped) = unpack_provider_rules_with_behavior(
            &["a.com".to_owned(), "# c".to_owned(), "".to_owned()],
            ProviderBehavior::Domain,
            "PROXY",
        );
        assert_eq!(domain.len(), 1);
        assert_eq!(domain[0].rule, "DOMAIN-SUFFIX,a.com,PROXY");
        assert_eq!(skipped, 2);

        let (cidr, _) = unpack_provider_rules_with_behavior(
            &["10.0.0.0/8".to_owned(), "2001:db8::/32".to_owned()],
            ProviderBehavior::IpCidr,
            "DIRECT",
        );
        assert_eq!(cidr[0].rule, "IP-CIDR,10.0.0.0/8,DIRECT");
        assert_eq!(cidr[1].rule, "IP-CIDR6,2001:db8::/32,DIRECT");

        let (classical, _) = unpack_provider_rules_with_behavior(
            &[
                "DOMAIN-SUFFIX,a.com".to_owned(),
                "IP-CIDR,1.1.1.1/32,DIRECT,no-resolve".to_owned(),
            ],
            ProviderBehavior::Classical,
            "PROXY",
        );
        assert_eq!(classical[0].rule, "DOMAIN-SUFFIX,a.com,PROXY");
        assert_eq!(classical[1].rule, "IP-CIDR,1.1.1.1/32,DIRECT,no-resolve");
    }

    #[test]
    fn plain_payload_deconstructs_without_fabrication() {
        let decl = declaration(
            "cn",
            json!({ "type": "http", "behavior": "domain", "format": "text", "url": "https://e.com/cn" }),
        );
        let payload = b"# comment\nexample.cn\nhupu.com\n";
        let result = deconstruct_provider_payload(payload, &decl, "PROXY").expect("deconstruct");
        assert_eq!(result.considered, 2);
        assert_eq!(result.skipped, 0);
        assert_eq!(result.entries[0].rule, "DOMAIN-SUFFIX,example.cn,PROXY");
        assert_eq!(result.entries[1].rule, "DOMAIN-SUFFIX,hupu.com,PROXY");
        assert!(result.entries.iter().all(|entry| entry.enabled));

        assert!(
            deconstruct_provider_payload(b"", &decl, "PROXY")
                .expect_err("empty payload")
                .contains("empty")
        );
        assert!(deconstruct_provider_payload(b"# only\n", &decl, "PROXY").is_err());
    }

    #[test]
    fn yaml_payload_and_mrs_payload_deconstruct() {
        let decl = declaration(
            "ads",
            json!({ "type": "file", "behavior": "classical", "format": "yaml", "path": "ads.yaml" }),
        );
        let yaml = b"payload:\n  - DOMAIN-SUFFIX,ads.com\n  - DOMAIN-KEYWORD,tracker\n";
        let result = deconstruct_provider_payload(yaml, &decl, "REJECT").expect("yaml");
        assert_eq!(result.entries.len(), 2);
        assert_eq!(result.entries[0].rule, "DOMAIN-SUFFIX,ads.com,REJECT");

        let bytes = build_mrs_bytes(
            Behavior::Domain,
            1,
            2,
            "test",
            b"ads.com\ntracker.net\n",
            Some(MAGIC_STANDARD_MRS),
        );
        let decl = declaration(
            "ads",
            json!({ "type": "file", "behavior": "domain", "format": "mrs", "path": "ads.mrs" }),
        );
        let result = deconstruct_provider_payload(&bytes, &decl, "REJECT").expect("mrs");
        assert_eq!(result.entries.len(), 2);
        assert!(
            result
                .entries
                .iter()
                .all(|entry| entry.rule.ends_with(",REJECT"))
        );
    }
}
