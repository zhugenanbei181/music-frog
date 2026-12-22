//! Shared YAML snippet insertion for the editor's Document panel.
//!
//! The snippet catalogue, labels and exact YAML bodies belong to the shared
//! `infiltrator_contract::yaml_snippets`; the owner's configured document
//! codec owns the byte-faithful splice and its validation. This module only
//! reads the widget caret, asks the installed host for the splice and applies
//! the owner's typed outcome to the draft.

use super::buffer::Buffer;
use crate::store::{self, ProfileSnippetRequest};
use infiltrator_contract::profile_document::DocumentInspection;
use infiltrator_contract::yaml_snippets::{YAML_SNIPPETS, column_of_utf16_offset};
use infiltrator_presentation::profile_editor_projection::document_inspection;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::Failure;
use lurker_core_contract::profile_document::DocumentValidation;
use lurker_core_ports::profile_document_codec::ProfileDocumentSnippetOutcome;
use nsh_base::{EditorApi, EditorPosition, EditorSelection, button, theme};
use nsh_core::prelude::*;

/// The local state of one snippet insertion gesture.
///
/// The result facts (`Rejected` validation, `Failed` message) come from the
/// owner host; the surface only tracks whether a request is in flight and
/// which owner response is currently shown.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum SnippetPhase {
    Idle,
    Pending,
    Inserted,
    Rejected { validation: DocumentValidation },
    Failed { message: String },
}

impl SnippetPhase {
    fn is_pending(&self) -> bool {
        matches!(self, Self::Pending)
    }

    fn has_status(&self) -> bool {
        matches!(self, Self::Rejected { .. } | Self::Failed { .. })
    }
}

fn insert(buffer: Buffer, snippet_id: &'static str) {
    if !buffer.can_insert_snippet() {
        return;
    }
    let phase = buffer.snippet_phase();
    if phase.with(SnippetPhase::is_pending) {
        return;
    }
    let Some((identity, content)) = buffer.snippet_target() else {
        return;
    };
    let selection = buffer
        .editor_handle()
        .api::<EditorApi>()
        .and_then(|api| api.selections().last().copied())
        .unwrap_or_else(|| EditorSelection::caret(EditorPosition::new(0, 0)));
    let line_index = selection.head.line as usize;
    let line_text = content.split('\n').nth(line_index).unwrap_or("");
    let column = column_of_utf16_offset(line_text, selection.head.column as usize);
    let request = ProfileSnippetRequest {
        identity: identity.clone(),
        content: content.clone(),
        snippet_id: snippet_id.to_owned(),
        line: line_index.saturating_add(1),
        column,
    };
    phase.set(SnippetPhase::Pending);
    spawn(async move {
        let outcome = store::insert_profile_snippet(request).await;
        let still_current =
            buffer
                .snippet_target()
                .is_some_and(|(current_identity, current_content)| {
                    current_identity == identity && current_content == content
                });
        if !still_current {
            return;
        }
        match outcome {
            Ok(ProfileDocumentSnippetOutcome::Inserted(insertion)) => {
                buffer.apply_snippet_insertion(
                    insertion.content,
                    insertion.cursor_line,
                    insertion.cursor_column,
                );
                phase.set(SnippetPhase::Inserted);
            }
            Ok(ProfileDocumentSnippetOutcome::Rejected { validation }) => {
                phase.set(SnippetPhase::Rejected { validation });
            }
            Err(error) => {
                phase.set(SnippetPhase::Failed {
                    message: Failure::from(error).message,
                });
            }
        }
    });
}

fn status(buffer: Buffer) -> String {
    match buffer.snippet_phase().get() {
        SnippetPhase::Rejected { validation } => {
            let locale = store::locale();
            let lang = Lang(&locale);
            document_inspection(Some(&DocumentInspection::Inspected(validation)), &lang).0
        }
        SnippetPhase::Failed { message } => message,
        SnippetPhase::Idle | SnippetPhase::Pending | SnippetPhase::Inserted => String::new(),
    }
}

/// The shared snippet catalogue row and the last owner refusal, if shown.
pub(super) fn panel(buffer: Buffer) -> impl IntoElement {
    let can_press = move || {
        buffer.can_insert_snippet() && !buffer.snippet_phase().with(SnippetPhase::is_pending)
    };
    let mut bar = view()
        .test_id("editor-snippet-bar")
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            text(move || store::tr("yaml_snippets_title"))
                .text_color(move || theme().muted_foreground),
        );
    for snippet in YAML_SNIPPETS {
        let id = snippet.id;
        let label_key = snippet.label_key;
        bar = bar.child(
            button()
                .test_id(&format!("editor-snippet-{id}"))
                .disabled(move || !can_press())
                .on_press(move || insert(buffer, id))
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(move || store::tr(label_key)).text_color(move || theme().foreground)),
        );
    }
    bar.child(
        when(
            move || buffer.snippet_phase().with(SnippetPhase::has_status),
            move || {
                text(move || status(buffer))
                    .test_id("editor-snippet-status")
                    .text_color(move || theme().muted_foreground)
            },
        )
        .otherwise(view),
    )
}
