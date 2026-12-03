//! Product wiring checks for the Mihomo configuration codec.
//! test-intent: behavior

use super::profile_document_codec::MihomoProfileConfigurationCodec;
use infiltrator_ports::profile_document_codec::{
    ProfileConfigurationCodecPort, ProfileDocumentFormatRequest,
};
use lurker_core_contract::profile_document::DocumentValidation;
use lurker_core_ports::profile_document_codec::{
    ProfileDocumentCaret, ProfileDocumentCodecPort, ProfileDocumentSnippetInsertion,
    ProfileDocumentSnippetOutcome,
};

#[test]
fn product_codec_delegates_the_neutral_scope_and_inspection_to_the_driver() {
    let codec = MihomoProfileConfigurationCodec::new();
    let scope = codec.scope();
    assert_eq!(scope.engine_id.as_str(), "mihomo");
    assert_eq!(scope.format_id.as_str(), "mihomo-yaml");
    assert_eq!(scope.schema_version.value(), 1);
    assert_eq!(
        codec.inspect(b"mode: rule\n").expect("valid YAML"),
        DocumentValidation::Valid
    );
    match codec
        .inspect(b"rules: [\n")
        .expect("invalid YAML is a verdict")
    {
        DocumentValidation::Invalid { diagnostics } => {
            assert_eq!(diagnostics.len(), 1);
            assert!(diagnostics[0].line.is_some());
            assert!(diagnostics[0].column.is_some());
            assert!(!diagnostics[0].message.is_empty());
        }
        DocumentValidation::Valid => panic!("malformed YAML was accepted"),
    }
}

#[test]
fn product_codec_injects_the_shared_snippet_catalogue_into_the_driver_splice() {
    let codec = MihomoProfileConfigurationCodec;
    let insertion = codec
        .insert_snippet(
            "proxies:\n  - name: existing\n    type: ss\nrules:\n  - MATCH,DIRECT\n",
            "ss",
            ProfileDocumentCaret {
                line: 3,
                column: 12,
            },
        )
        .expect("the shared catalogue owns the ss body");
    let ProfileDocumentSnippetOutcome::Inserted(ProfileDocumentSnippetInsertion {
        snippet_id,
        content,
        validation,
        ..
    }) = insertion
    else {
        panic!("a valid catalogue splice must be inserted");
    };
    assert_eq!(snippet_id, "ss");
    assert_eq!(validation, DocumentValidation::Valid);
    assert!(content.contains("- name: SS-Node"));
}

#[test]
fn product_codec_rejects_an_unknown_snippet_id() {
    let codec = MihomoProfileConfigurationCodec;
    assert!(
        codec
            .insert_snippet(
                "mode: rule\n",
                "not-a-snippet",
                ProfileDocumentCaret { line: 1, column: 0 }
            )
            .is_err()
    );
}

#[test]
fn product_codec_formats_with_the_explicit_mihomo_layout_request() {
    let codec = MihomoProfileConfigurationCodec;
    let input = "rules:\n  - MATCH,DIRECT\nmode: rule\nmixed-port: 7890\n";

    let canonical = codec
        .format_document(input, ProfileDocumentFormatRequest::EngineCanonical)
        .expect("the Mihomo adapter owns a canonical policy");
    assert!(canonical.reordered_top_level_keys);
    assert!(
        canonical
            .content
            .starts_with("mixed-port: 7890\nmode: rule\n"),
        "the adapter-owned Clash order is applied: {}",
        canonical.content
    );

    let preserved = codec
        .format_document(input, ProfileDocumentFormatRequest::PreserveTopLevelOrder)
        .expect("the same adapter supports preserving physical order");
    assert!(!preserved.reordered_top_level_keys);
    assert_eq!(preserved.content, input);
}

#[test]
fn product_codec_refuses_a_document_that_cannot_be_formatted_safely() {
    let error = MihomoProfileConfigurationCodec
        .format_document("mode: [\n", ProfileDocumentFormatRequest::EngineCanonical)
        .expect_err("malformed YAML must be refused");
    assert!(
        error.to_string().contains("格式化"),
        "the adapter failure carries the formatter's honest reason: {error}"
    );
}
