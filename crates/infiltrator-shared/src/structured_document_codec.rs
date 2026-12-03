//! The generic YAML/JSON codec shared by application services that must
//! validate or hand off a structured configuration value.
//!
//! This is deliberately format-scoped, not engine-scoped: the profile's
//! engine selects the document codec for typed operations, while these two
//! consumers only need "a legal YAML/JSON value". The implementation lives in
//! the shared crate so the application layer never links a parser directly.

use infiltrator_ports::structured_document_codec::StructuredDocumentCodecPort;
use lurker_core_ports::error::PortError;
use serde_json::Value;

/// Decode YAML (a superset of JSON) to `serde_json::Value` and render back
/// with the same emitter the product has shipped so far.
#[derive(Clone, Copy, Debug, Default)]
pub struct YamlJsonCodec;

impl StructuredDocumentCodecPort for YamlJsonCodec {
    fn decode(&self, raw_bytes: &[u8]) -> Result<Value, PortError> {
        serde_yaml_ng::from_slice(raw_bytes)
            .map_err(|error| PortError::Failed(format!("invalid YAML or JSON document: {error}")))
    }

    fn encode(&self, value: &Value) -> Result<Vec<u8>, PortError> {
        serde_yaml_ng::to_string(value)
            .map(String::into_bytes)
            .map_err(|error| PortError::Failed(format!("cannot render YAML document: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_accepted_because_yaml_is_a_superset() {
        let codec = YamlJsonCodec;
        let value = codec
            .decode(br#"{"port": 7890, "mode": "rule"}"#)
            .expect("JSON document decodes");
        assert_eq!(value["port"], 7890);
        assert_eq!(value["mode"], "rule");
    }

    #[test]
    fn yaml_round_trips_through_the_structured_value() {
        let codec = YamlJsonCodec;
        let value = codec
            .decode(b"port: 7890\nmode: rule\n")
            .expect("YAML document decodes");
        let rendered = codec.encode(&value).expect("YAML renders");
        let reparsed = codec.decode(&rendered).expect("rendered YAML decodes");
        assert_eq!(reparsed, value);
    }

    #[test]
    fn malformed_content_fails_closed() {
        let codec = YamlJsonCodec;
        assert!(codec.decode(b"port: [unclosed\n").is_err());
    }
}
