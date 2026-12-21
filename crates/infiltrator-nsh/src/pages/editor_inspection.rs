//! The editor Document tab's owner-authored validation facts and error jumps.
//!
//! The status line and each diagnostic sentence come from the shared
//! `profile_editor_projection`; this module only renders them, marks the same
//! ranges in the mounted editor, and asks the editor to move its caret to the
//! exact diagnostic position when a diagnostic is pressed.

use infiltrator_contract::profile_document::DocumentInspection;
use infiltrator_contract::profile_editor_read::ProfileEditorSnapshot;
use infiltrator_presentation::profile_editor_projection::{
    document_diagnostic, document_inspection,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::profile_document::{DocumentDiagnosticSnapshot, DocumentValidation};
use nsh_base::{
    Editor, EditorApi, EditorDiagnostic, EditorPosition, EditorRange, EditorSelection, button,
    theme,
};
use nsh_core::prelude::*;

use crate::store;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DiagnosticRow {
    index: usize,
    diagnostic: DocumentDiagnosticSnapshot,
}

fn diagnostics_of(snapshot: &ProfileEditorSnapshot) -> Vec<DocumentDiagnosticSnapshot> {
    snapshot
        .document
        .as_ref()
        .and_then(|document| match &document.inspection {
            DocumentInspection::Inspected(DocumentValidation::Invalid { diagnostics }) => {
                Some(diagnostics.clone())
            }
            DocumentInspection::Inspected(DocumentValidation::Valid)
            | DocumentInspection::Unavailable(_)
            | DocumentInspection::Unsupported(_) => None,
        })
        .unwrap_or_default()
}

/// The editor's own diagnostic markers for the observed document.
pub(super) fn markers(editor: Memo<ProfileEditorSnapshot>) -> Vec<EditorDiagnostic> {
    let diagnostics = editor.with(diagnostics_of);
    diagnostics
        .into_iter()
        .filter_map(|diagnostic| {
            let line = u32::try_from(diagnostic.line?).ok()?;
            let column = u32::try_from(diagnostic.column.unwrap_or(0)).ok()?;
            let mut marker = EditorDiagnostic::default();
            marker.range = EditorRange::new(
                EditorPosition::new(line, column),
                EditorPosition::new(line, column.saturating_add(1)),
            );
            marker.message = SharedString::from(diagnostic.message);
            Some(marker)
        })
        .collect()
}

/// The shared validation status line and the clickable diagnostic jumps.
pub(super) fn panel(
    editor: Memo<ProfileEditorSnapshot>,
    handle: ComponentRef<Editor>,
) -> impl IntoElement {
    let status = move || {
        let locale = store::locale();
        let lang = Lang(&locale);
        editor.with(|snapshot| {
            let inspection = snapshot
                .document
                .as_ref()
                .map(|document| &document.inspection);
            document_inspection(inspection, &lang).0
        })
    };
    let rows = computed(move || {
        editor.with(|snapshot| {
            diagnostics_of(snapshot)
                .into_iter()
                .enumerate()
                .map(|(index, diagnostic)| DiagnosticRow { index, diagnostic })
                .collect::<Vec<_>>()
        })
    });
    view()
        .test_id("editor-inspection")
        .flex_col()
        .gap_2()
        .child(
            text(status)
                .test_id("editor-inspection-status")
                .text_color(move || theme().foreground),
        )
        .child(
            when(
                move || !rows.with(Vec::is_empty),
                move || {
                    view()
                        .test_id("editor-diagnostic-list")
                        .flex_col()
                        .gap_1()
                        .child(each(
                            move || rows.get(),
                            |row: &DiagnosticRow| row.index.to_string(),
                            move |row, _| {
                                let (line, column) = row.with(|row| {
                                    (
                                        u32::try_from(row.diagnostic.line.unwrap_or(0))
                                            .unwrap_or(0),
                                        u32::try_from(row.diagnostic.column.unwrap_or(0))
                                            .unwrap_or(0),
                                    )
                                });
                                button()
                                    .test_id(&format!("editor-diagnostic-{}", row.get().index))
                                    .on_press(move || {
                                        if let Some(api) = handle.api::<EditorApi>() {
                                            api.go_to_line(line);
                                            api.set_selections(vec![EditorSelection::caret(
                                                EditorPosition::new(line, column),
                                            )]);
                                            api.focus();
                                        }
                                    })
                                    .px_2()
                                    .py_1()
                                    .rounded(move || theme().radius)
                                    .bg(move || theme().sidebar_accent)
                                    .child(
                                        text(move || {
                                            let locale = store::locale();
                                            let lang = Lang(&locale);
                                            let row = row.get();
                                            document_diagnostic(Some(&row.diagnostic), &lang).0
                                        })
                                        .text_color(move || theme().foreground),
                                    )
                            },
                        ))
                },
            )
            .otherwise(view),
        )
}
