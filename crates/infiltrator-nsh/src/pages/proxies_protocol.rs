//! Proxies custom-node and share-link preview dialogs over the owner's
//! published protocol studio readback.
//!
//! The owner's `ProtocolStudioSnapshot` is the only draft, report and
//! share-link preview truth. Local state is an explicit typed dialog
//! selection plus one typed phase per dialog; Prepare, Save and URI import
//! are typed intents, and the UI only transitions after the owner answers and
//! its readback confirms the result.

use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::protocol_fidelity::{ProtocolDraft, ProtocolStudioSnapshot};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use lurker_core_ports::error::PortError;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[path = "proxies_protocol_dialogs.rs"]
mod dialogs;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ProtocolDialog {
    #[default]
    Closed,
    CustomNode,
    UriImport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CustomNodeOp {
    Prepare,
    Save,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum CustomNodePhase {
    #[default]
    Editing,
    Pending {
        token: u64,
        operation: CustomNodeOp,
    },
    Staged,
    Saved {
        name: String,
    },
    Refused {
        operation: CustomNodeOp,
        message: String,
    },
}

/// The local form beside the owner's published custom-node draft.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CustomNodeForm {
    name: String,
    server: String,
    node_type: String,
    port: String,
    phase: CustomNodePhase,
    next_token: u64,
}

impl CustomNodeForm {
    fn open() -> Self {
        Self {
            name: String::new(),
            server: String::new(),
            node_type: "vless".to_owned(),
            port: "443".to_owned(),
            phase: CustomNodePhase::Editing,
            next_token: 1,
        }
    }

    fn reset(&mut self) {
        *self = Self::open();
    }

    fn is_pending(&self) -> bool {
        matches!(self.phase, CustomNodePhase::Pending { .. })
    }

    fn draft(&self) -> Option<ProtocolDraft> {
        let port = self.port.trim().parse::<u16>().ok()?;
        if port == 0
            || self.name.trim().is_empty()
            || self.server.trim().is_empty()
            || self.node_type.trim().is_empty()
        {
            return None;
        }
        let mut draft = ProtocolDraft::new(self.node_type.trim());
        draft.name = self.name.trim().to_owned();
        draft.server = self.server.trim().to_owned();
        draft.port = port;
        Some(draft)
    }

    fn edit(&mut self, apply: impl FnOnce(&mut Self)) {
        if self.is_pending() {
            return;
        }
        apply(self);
        self.phase = CustomNodePhase::Editing;
    }

    fn edit_name(&mut self, value: String) {
        self.edit(|form| form.name = value);
    }

    fn edit_server(&mut self, value: String) {
        self.edit(|form| form.server = value);
    }

    fn edit_type(&mut self, value: String) {
        self.edit(|form| form.node_type = value);
    }

    fn edit_port(&mut self, value: String) {
        self.edit(|form| form.port = value);
    }

    fn can_prepare(&self) -> bool {
        matches!(
            self.phase,
            CustomNodePhase::Editing
                | CustomNodePhase::Refused {
                    operation: CustomNodeOp::Prepare,
                    ..
                }
        ) && self.draft().is_some()
    }

    fn can_save(&self) -> bool {
        matches!(
            self.phase,
            CustomNodePhase::Staged
                | CustomNodePhase::Refused {
                    operation: CustomNodeOp::Save,
                    ..
                }
        )
    }

    fn begin_prepare(&mut self) -> Option<(u64, ProtocolDraft)> {
        if !self.can_prepare() {
            return None;
        }
        let draft = self.draft()?;
        let token = self.next_token;
        self.next_token = self.next_token.wrapping_add(1);
        self.phase = CustomNodePhase::Pending {
            token,
            operation: CustomNodeOp::Prepare,
        };
        Some((token, draft))
    }

    fn begin_save(&mut self, owner: Option<&ProtocolDraft>) -> Option<(u64, ProtocolDraft)> {
        if !self.can_save() {
            return None;
        }
        let draft = owner?.clone();
        let token = self.next_token;
        self.next_token = self.next_token.wrapping_add(1);
        self.phase = CustomNodePhase::Pending {
            token,
            operation: CustomNodeOp::Save,
        };
        Some((token, draft))
    }

    fn finish_prepare(&mut self, token: u64, outcome: Result<(), Failure>) -> bool {
        let pending = matches!(
            self.phase,
            CustomNodePhase::Pending {
                token: current,
                operation: CustomNodeOp::Prepare,
            } if current == token
        );
        if !pending {
            return false;
        }
        self.phase = match outcome {
            Ok(()) => CustomNodePhase::Staged,
            Err(failure) => CustomNodePhase::Refused {
                operation: CustomNodeOp::Prepare,
                message: redact_line(&failure.message, &[]),
            },
        };
        true
    }

    fn finish_save(&mut self, token: u64, outcome: Result<String, Failure>) -> bool {
        let pending = matches!(
            self.phase,
            CustomNodePhase::Pending {
                token: current,
                operation: CustomNodeOp::Save,
            } if current == token
        );
        if !pending {
            return false;
        }
        self.phase = match outcome {
            Ok(name) => CustomNodePhase::Saved { name },
            Err(failure) => CustomNodePhase::Refused {
                operation: CustomNodeOp::Save,
                message: redact_line(&failure.message, &[]),
            },
        };
        true
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum UriImportPhase {
    #[default]
    Editing,
    Pending {
        token: u64,
    },
    Previewed,
    Refused {
        message: String,
    },
}

/// The local share-link input and its typed owner round-trip phase.
#[derive(Clone, Debug, PartialEq, Eq)]
struct UriImportForm {
    uri: String,
    phase: UriImportPhase,
    next_token: u64,
}

impl Default for UriImportForm {
    fn default() -> Self {
        Self {
            uri: String::new(),
            phase: UriImportPhase::Editing,
            next_token: 1,
        }
    }
}

impl UriImportForm {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn is_pending(&self) -> bool {
        matches!(self.phase, UriImportPhase::Pending { .. })
    }

    fn edit_uri(&mut self, value: String) {
        if self.is_pending() {
            return;
        }
        self.uri = value;
        self.phase = UriImportPhase::Editing;
    }

    fn can_submit(&self) -> bool {
        matches!(
            self.phase,
            UriImportPhase::Editing | UriImportPhase::Refused { .. }
        ) && !self.uri.trim().is_empty()
    }

    fn begin_submit(&mut self) -> Option<(u64, String)> {
        if !self.can_submit() {
            return None;
        }
        let uri = self.uri.clone();
        let token = self.next_token;
        self.next_token = self.next_token.wrapping_add(1);
        self.phase = UriImportPhase::Pending { token };
        Some((token, uri))
    }

    fn finish_submit(&mut self, token: u64, outcome: Result<(), Failure>) -> bool {
        let pending = matches!(
            self.phase,
            UriImportPhase::Pending { token: current } if current == token
        );
        if !pending {
            return false;
        }
        self.phase = match outcome {
            Ok(()) => UriImportPhase::Previewed,
            Err(failure) => UriImportPhase::Refused {
                message: redact_line(&failure.message, &[]),
            },
        };
        true
    }
}

fn observed_studio() -> Option<ProtocolStudioSnapshot> {
    store::read(|snapshot| {
        let page = &snapshot?.protocol_studio;
        if !matches!(&page.status, PageStatus::Ready) {
            return None;
        }
        page.data.clone()
    })
}

fn same_node_fields(owner: &ProtocolDraft, expected: &ProtocolDraft) -> bool {
    owner.node_type == expected.node_type
        && owner.name == expected.name
        && owner.server == expected.server
        && owner.port == expected.port
}

fn settle<T>(
    result: Result<CommandResult, PortError>,
    verify: impl FnOnce() -> Result<T, Failure>,
) -> Result<T, Failure> {
    match result {
        Ok(CommandResult::Rejected { failure, .. }) => Err(failure),
        Ok(_) => verify(),
        Err(error) => Err(error.into()),
    }
}

/// The draft's identity as one fact: its name, or its node type while an
/// imported draft is still unnamed. The type, server and port are published
/// by the form's own fields and the share-link preview, so this header never
/// glues them into a second line.
fn draft_summary(locale: &str, studio: Option<&ProtocolStudioSnapshot>) -> String {
    match studio.and_then(|studio| studio.draft.as_ref()) {
        Some(draft) if !draft.name.trim().is_empty() => draft.name.trim().to_owned(),
        Some(draft) => draft.node_type.clone(),
        None => Lang(locale).text("protocol_form_no_draft").into_owned(),
    }
}

fn preview_summary(locale: &str, studio: Option<&ProtocolStudioSnapshot>) -> String {
    studio
        .and_then(|studio| studio.uri_preview.clone())
        .unwrap_or_else(|| Lang(locale).text("protocol_form_no_preview").into_owned())
}

fn report_summary(locale: &str, studio: Option<&ProtocolStudioSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(studio) = studio else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    if let Some(error) = &studio.last_error {
        return error.clone();
    }
    match studio.report.as_ref() {
        Some(report) if report.is_valid() => lang.text("protocol_form_valid").into_owned(),
        Some(report) => report.issue_lines().join(" · "),
        None => lang.text("protocol_form_no_codec").into_owned(),
    }
}

fn custom_status_text(locale: &str, phase: &CustomNodePhase) -> String {
    let lang = Lang(locale);
    match phase {
        CustomNodePhase::Editing => lang.text("proxies_protocol_custom_prompt").into_owned(),
        CustomNodePhase::Pending {
            operation: CustomNodeOp::Prepare,
            ..
        } => lang.text("proxies_protocol_preparing").into_owned(),
        CustomNodePhase::Pending {
            operation: CustomNodeOp::Save,
            ..
        } => lang.text("protocol_form_saving").into_owned(),
        CustomNodePhase::Staged => lang.text("proxies_protocol_prepared").into_owned(),
        CustomNodePhase::Saved { name } => interpolate(
            lang.text("proxies_protocol_saved").as_ref(),
            &[("name", name.as_str())],
        ),
        CustomNodePhase::Refused {
            operation: CustomNodeOp::Prepare,
            message,
        } => interpolate(
            lang.text("proxies_protocol_prepare_failed").as_ref(),
            &[("reason", message.as_str())],
        ),
        CustomNodePhase::Refused {
            operation: CustomNodeOp::Save,
            message,
        } => interpolate(
            lang.text("proxies_protocol_failed").as_ref(),
            &[("reason", message.as_str())],
        ),
    }
}

fn uri_status_text(locale: &str, phase: &UriImportPhase) -> String {
    let lang = Lang(locale);
    match phase {
        UriImportPhase::Editing => lang.text("proxies_protocol_uri_prompt").into_owned(),
        UriImportPhase::Pending { .. } => lang.text("proxies_protocol_uri_pending").into_owned(),
        UriImportPhase::Previewed => lang.text("proxies_protocol_uri_previewed").into_owned(),
        UriImportPhase::Refused { message } => interpolate(
            lang.text("proxies_protocol_uri_failed").as_ref(),
            &[("reason", message.as_str())],
        ),
    }
}

fn prepare_custom_node(form: Signal<CustomNodeForm>) {
    let mut begun = None;
    form.update(|state| begun = state.begin_prepare());
    let Some((token, draft)) = begun else {
        return;
    };
    let intent = CommandIntent::PrepareCustomNodeDraft {
        draft: Box::new(draft.clone()),
    };
    spawn(async move {
        let result = store::dispatch(intent).await;
        let outcome = settle(result, || {
            let Some(owner) = observed_studio().and_then(|studio| studio.draft) else {
                return Err(Failure::new(
                    ErrorCode::NotReady,
                    "the host did not publish the prepared custom-node draft",
                    true,
                ));
            };
            if same_node_fields(&owner, &draft) {
                Ok(())
            } else {
                Err(Failure::new(
                    ErrorCode::InvalidState,
                    "the host published a different custom-node draft",
                    true,
                ))
            }
        });
        form.update(|state| {
            state.finish_prepare(token, outcome);
        });
    });
}

fn save_custom_node(form: Signal<CustomNodeForm>) {
    let owner = observed_studio().and_then(|studio| studio.draft);
    let mut begun = None;
    form.update(|state| begun = state.begin_save(owner.as_ref()));
    let Some((token, draft)) = begun else {
        return;
    };
    let expected_name = draft.name.trim().to_owned();
    let intent = CommandIntent::SaveCustomNodeDraft {
        draft: Box::new(draft),
    };
    spawn(async move {
        let result = store::dispatch(intent).await;
        let outcome = settle(result, || {
            let Some(studio) = observed_studio() else {
                return Err(Failure::new(
                    ErrorCode::NotReady,
                    "the host did not publish the custom-node studio",
                    true,
                ));
            };
            if studio.last_saved_node.as_deref().map(str::trim) == Some(expected_name.as_str()) {
                Ok(expected_name.clone())
            } else {
                Err(Failure::new(
                    ErrorCode::InvalidState,
                    "the host did not publish the saved custom node",
                    true,
                ))
            }
        });
        form.update(|state| {
            state.finish_save(token, outcome);
        });
    });
}

fn submit_uri_import(form: Signal<UriImportForm>) {
    let mut begun = None;
    form.update(|state| begun = state.begin_submit());
    let Some((token, uri)) = begun else {
        return;
    };
    let intent = CommandIntent::ImportCustomNodeUri { uri };
    spawn(async move {
        let result = store::dispatch(intent).await;
        let outcome = settle(result, || {
            let Some(studio) = observed_studio() else {
                return Err(Failure::new(
                    ErrorCode::NotReady,
                    "the host did not publish the protocol studio",
                    true,
                ));
            };
            if studio.draft.is_some()
                && studio
                    .uri_preview
                    .as_deref()
                    .is_some_and(|preview| !preview.trim().is_empty())
            {
                Ok(())
            } else {
                Err(Failure::new(
                    ErrorCode::InvalidState,
                    "the host did not publish a share-link preview",
                    true,
                ))
            }
        });
        form.update(|state| {
            state.finish_submit(token, outcome);
        });
    });
}

/// Copyable Proxies-page handle for the two protocol dialogs.
#[derive(Clone, Copy)]
pub(crate) struct ProxiesProtocolDialogs {
    panel: Signal<ProtocolDialog>,
    custom: Signal<CustomNodeForm>,
    uri: Signal<UriImportForm>,
}

impl ProxiesProtocolDialogs {
    pub(crate) fn new() -> Self {
        Self {
            panel: signal(ProtocolDialog::Closed),
            custom: signal(CustomNodeForm::open()),
            uri: signal(UriImportForm::default()),
        }
    }

    pub(crate) fn controls(self) -> impl IntoElement {
        let panel = self.panel;
        let custom = self.custom;
        let uri = self.uri;
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                button()
                    .test_id("proxies-custom-node-open")
                    .disabled(move || panel.get() != ProtocolDialog::Closed)
                    .on_press(move || {
                        custom.update(CustomNodeForm::reset);
                        panel.set(ProtocolDialog::CustomNode);
                    })
                    .px_3()
                    .py_1()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(ui_widgets::action_label(
                        IconSemantic::Plus,
                        TextRole::Body,
                        || theme().foreground,
                        || store::tr("custom_node_btn_add"),
                    )),
            )
            .child(
                button()
                    .test_id("proxies-uri-import-open")
                    .disabled(move || panel.get() != ProtocolDialog::Closed)
                    .on_press(move || {
                        uri.update(UriImportForm::reset);
                        panel.set(ProtocolDialog::UriImport);
                    })
                    .px_3()
                    .py_1()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(ui_widgets::action_label(
                        IconSemantic::Copy,
                        TextRole::Body,
                        || theme().foreground,
                        || store::tr("custom_node_btn_import_uri"),
                    )),
            )
    }

    pub(crate) fn dialogs(self) -> impl IntoElement {
        let panel = self.panel;
        let custom = self.custom;
        let uri = self.uri;
        view()
            .child(
                when(
                    move || panel.get() == ProtocolDialog::CustomNode,
                    move || dialogs::custom_node_dialog(custom, panel),
                )
                .otherwise(view),
            )
            .child(
                when(
                    move || panel.get() == ProtocolDialog::UriImport,
                    move || dialogs::uri_import_dialog(uri, panel),
                )
                .otherwise(view),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_node_transitions_prepare_save_refuse_and_retry() {
        let mut form = CustomNodeForm::open();
        assert!(!form.can_prepare());
        form.edit_name("Edge".into());
        form.edit_server("edge.example.test".into());
        let (token, draft) = form.begin_prepare().expect("complete fields prepare");
        assert_eq!(draft.name, "Edge");
        assert!(form.is_pending());
        assert!(
            form.finish_prepare(
                token + 1,
                Err(Failure::new(ErrorCode::InvalidState, "stale", false))
            ) == false
        );
        assert!(form.finish_prepare(token, Ok(())));
        assert_eq!(form.phase, CustomNodePhase::Staged);
        assert!(!form.can_prepare());
        assert!(form.can_save());
        let (token, saved) = form
            .begin_save(Some(&draft))
            .expect("staged owner draft saves");
        assert_eq!(saved, draft);
        assert!(form.finish_save(token, Ok("Edge".into())));
        assert_eq!(
            form.phase,
            CustomNodePhase::Saved {
                name: "Edge".into()
            }
        );

        form.edit_port("8443".into());
        assert_eq!(form.phase, CustomNodePhase::Editing);
        let mut refused = CustomNodeForm::open();
        refused.edit_name("Edge".into());
        refused.edit_server("edge.example.test".into());
        let (token, _) = refused.begin_prepare().unwrap();
        assert!(refused.finish_prepare(
            token,
            Err(Failure::new(ErrorCode::Permission, "denied", false))
        ));
        assert!(refused.can_prepare());
        assert!(matches!(
            refused.phase,
            CustomNodePhase::Refused {
                operation: CustomNodeOp::Prepare,
                ..
            }
        ));
    }

    #[test]
    fn uri_import_transitions_and_status_copy() {
        let mut form = UriImportForm::default();
        assert!(!form.can_submit());
        form.edit_uri("vless://owner-example".into());
        let (token, uri) = form.begin_submit().expect("non-empty uri submits");
        assert_eq!(uri, "vless://owner-example");
        assert!(form.is_pending());
        let mut refused = form.clone();
        assert!(refused.finish_submit(
            token,
            Err(Failure::new(ErrorCode::InvalidInput, "bad link", false))
        ));
        assert!(refused.can_submit());
        assert_eq!(
            uri_status_text("en-US", &refused.phase),
            "Share link was not decoded: bad link"
        );
        assert!(form.finish_submit(token, Ok(())));
        assert_eq!(form.phase, UriImportPhase::Previewed);
        assert_eq!(
            uri_status_text("en-US", &form.phase),
            "Share link preview published by the host"
        );
        assert_eq!(
            custom_status_text("en-US", &CustomNodePhase::Staged),
            "Custom node draft prepared by the host"
        );
        assert_eq!(
            custom_status_text(
                "en-US",
                &CustomNodePhase::Saved {
                    name: "Edge".into()
                }
            ),
            "Custom node saved: Edge"
        );
    }
}
