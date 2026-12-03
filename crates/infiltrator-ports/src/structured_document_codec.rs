//! Format-neutral structured projection for services that must hand a
//! configuration value to a consumer which cannot know the document format.
//!
//! Two application services need this and nothing more:
//! * general-override validation asks "is this content a legal document?"
//!   without caring whether the adapter's native format is YAML or JSON;
//! * the script sandbox hands a structured value to an ECMAScript engine and
//!   renders the returned value back, without owning a parser.
//!
//! The trait carries no engine identity: the caller passes the codec selected
//! for the active profile. Implementations must be pure (no store or runtime
//! I/O) and must fail closed on malformed bytes.

use lurker_core_ports::error::PortError;
use serde_json::Value;

/// Convert opaque document bytes to and from a format-neutral structured value.
pub trait StructuredDocumentCodecPort: Send + Sync {
    /// Decode one legal document into a structured value.
    fn decode(&self, raw_bytes: &[u8]) -> Result<Value, PortError>;

    /// Render a structured value back into the codec's native document bytes.
    fn encode(&self, value: &Value) -> Result<Vec<u8>, PortError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct FakeCodec;

    impl StructuredDocumentCodecPort for FakeCodec {
        fn decode(&self, raw_bytes: &[u8]) -> Result<Value, PortError> {
            Ok(Value::String(
                String::from_utf8_lossy(raw_bytes).into_owned(),
            ))
        }

        fn encode(&self, value: &Value) -> Result<Vec<u8>, PortError> {
            value
                .as_str()
                .map(|text| text.as_bytes().to_vec())
                .ok_or_else(|| PortError::Failed("expected a string".into()))
        }
    }

    #[test]
    fn the_seam_is_a_real_trait_object_boundary() {
        let codec: Arc<dyn StructuredDocumentCodecPort> = Arc::new(FakeCodec);
        let value = codec.decode(b"port: 7890").expect("decode");
        assert_eq!(value, Value::String("port: 7890".into()));
        assert_eq!(
            codec.encode(&value).expect("encode"),
            b"port: 7890".to_vec()
        );
    }
}
