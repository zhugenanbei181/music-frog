//! Custom-node protocol studio over the owner's published draft.
//!
//! The form values are the owner's readback; the four whitelisted field
//! edits, URI import, draft preparation, save, dialer scan and CA resolution
//! are all typed intents. This page never computes a fidelity verdict, a
//! share-link preview or a certificate-trust state locally.

use crate::components::field::styled_input;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::protocol_fidelity::{ProtocolDraft, ProtocolStudioSnapshot};
use infiltrator_contract::protocol_trust::TlsTrustParams;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

fn studio(snapshot: Option<&SurfaceSnapshot>) -> Option<ProtocolStudioSnapshot> {
    snapshot.and_then(|snapshot| snapshot.protocol_studio.data.clone())
}

fn dispatch(intent: CommandIntent) {
    spawn(async move {
        let _ = store::dispatch(intent).await;
    });
}

/// One draft field read from the owner's published draft, empty when the
/// owner published none. Each call reads one fact, so the readback line
/// renders them as separate fields instead of one glued string.
fn draft_field(
    observed: Memo<Option<ProtocolStudioSnapshot>>,
    field: fn(&ProtocolDraft) -> String,
) -> String {
    observed.with(|studio| {
        studio
            .as_ref()
            .and_then(|studio| studio.draft.as_ref())
            .map(field)
            .unwrap_or_default()
    })
}

fn draft_published(observed: Memo<Option<ProtocolStudioSnapshot>>) -> bool {
    observed.with(|studio| studio.as_ref().is_some_and(|studio| studio.draft.is_some()))
}

pub(super) fn protocol_panel() -> impl IntoElement {
    let observed = computed(|| store::read(studio));
    let uri = signal(String::new());
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text(|| store::tr("custom_node_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    styled_input()
                        .test_id("protocol-studio-uri")
                        .value(move || uri.get())
                        .placeholder(move || store::tr("custom_node_uri_placeholder"))
                        .on_change(move |value: &str| uri.set(value.to_owned()))
                        .px_3()
                        .py_2(),
                )
                .child(
                    button()
                        .test_id("protocol-studio-import")
                        .disabled(move || uri.with(|value| value.trim().is_empty()))
                        .on_press(move || {
                            dispatch(CommandIntent::ImportCustomNodeUri {
                                uri: uri.get_untracked(),
                            });
                            uri.set(String::new());
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("custom_node_btn_import_uri"))
                                .text_color(|| theme().foreground),
                        ),
                ),
        )
        .child(
            view()
                .test_id("protocol-studio-draft")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    when(
                        move || draft_published(observed),
                        move || {
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(ui::reactive_badge(
                                    move || draft_field(observed, |draft| draft.node_type.clone()),
                                    || Tone::Accent,
                                ))
                                .child(
                                    text(move || draft_field(observed, |draft| draft.name.clone()))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(|| theme().foreground),
                                )
                                .child(ui_widgets::action_label(
                                    IconSemantic::Globe,
                                    TextRole::Micro,
                                    || theme().muted_foreground,
                                    move || draft_field(observed, |draft| draft.server.clone()),
                                ))
                                .child(ui_widgets::numeric_action_label(
                                    IconSemantic::Plug,
                                    TextRole::NumericSmall,
                                    || theme().muted_foreground,
                                    move || draft_field(observed, |draft| draft.port.to_string()),
                                ))
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || !draft_published(observed),
                        || {
                            text(|| store::tr("protocol_form_no_draft"))
                                .text_color(|| theme().foreground)
                        },
                    )
                    .otherwise(view),
                ),
        )
        .child(
            text(move || {
                observed.with(|studio| {
                    let Some(studio) = studio else {
                        return store::tr("shell_readout_unknown");
                    };
                    if let Some(error) = &studio.last_error {
                        return error.clone();
                    }
                    match studio.report.as_ref() {
                        Some(report) if report.is_valid() => store::tr("protocol_form_valid"),
                        Some(report) => report.issue_lines().join(" · "),
                        None => store::tr("protocol_form_no_codec"),
                    }
                })
            })
            .test_id("protocol-studio-report")
            .text_color(|| theme().muted_foreground),
        )
        .child(
            text(move || {
                observed.with(|studio| {
                    studio
                        .as_ref()
                        .and_then(|studio| studio.uri_preview.clone())
                        .unwrap_or_else(|| store::tr("protocol_form_no_preview"))
                })
            })
            .test_id("protocol-studio-preview")
            .text_color(|| theme().muted_foreground),
        )
        .child(
            when(
                move || observed.with(|studio| studio.as_ref().is_some_and(|s| s.draft.is_some())),
                move || fields(observed),
            )
            .otherwise(view),
        )
        .child(
            view().flex_row().gap_2().child(
                button()
                    .test_id("protocol-studio-scan-chains")
                    .on_press(|| dispatch(CommandIntent::ScanDialerChains))
                    .px_3()
                    .py_2()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(
                        text(|| store::tr("protocol_form_scan_chains"))
                            .text_color(|| theme().foreground),
                    ),
            ),
        )
        .child(
            text(move || {
                observed.with(|studio| {
                    let Some(studio) = studio else {
                        return store::tr("protocol_form_chain_empty");
                    };
                    if studio.dialer.is_empty() {
                        return store::tr("protocol_form_chain_empty");
                    }
                    let mut lines: Vec<String> = studio
                        .dialer
                        .chains
                        .iter()
                        .map(|chain| chain.chain_line())
                        .collect();
                    lines.extend(studio.dialer.warnings.clone());
                    lines.join("\n")
                })
            })
            .test_id("protocol-studio-chains")
            .text_color(|| theme().muted_foreground),
        )
}

fn fields(observed: Memo<Option<ProtocolStudioSnapshot>>) -> impl IntoElement {
    let dialer_proxy = signal(String::new());
    let ca_path = signal(String::new());
    let ca_str = signal(String::new());
    let fingerprint = signal(String::new());
    effect(move || {
        if dialer_proxy.with_untracked(|value| value.is_empty())
            && let Some(draft) =
                observed.with(|studio| studio.as_ref().and_then(|s| s.draft.clone()))
        {
            dialer_proxy.set(draft.dialer_proxy);
            ca_path.set(draft.params.tls_trust.ca_path.clone());
            ca_str.set(draft.params.tls_trust.ca_str.clone());
            fingerprint.set(draft.params.tls_trust.fingerprint.clone());
        }
    });
    view()
        .flex_col()
        .gap_2()
        .child(field(
            "protocol-studio-dialer-proxy",
            "custom_node_dialer_proxy",
            dialer_proxy,
            "dialer-proxy",
        ))
        .child(field(
            "protocol-studio-ca-path",
            "custom_node_ca_path",
            ca_path,
            "ca-path",
        ))
        .child(field(
            "protocol-studio-ca-str",
            "custom_node_ca_str",
            ca_str,
            "ca-str",
        ))
        .child(field(
            "protocol-studio-ca-fingerprint",
            "custom_node_ca_fingerprint",
            fingerprint,
            "ca-fingerprint",
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    button()
                        .test_id("protocol-studio-resolve-ca")
                        .on_press(move || {
                            let trust = TlsTrustParams {
                                ca_path: ca_path.get_untracked(),
                                ca_str: ca_str.get_untracked(),
                                fingerprint: fingerprint.get_untracked(),
                            };
                            dispatch(CommandIntent::ResolveCertificateAuthority {
                                trust: Box::new(trust),
                            });
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("protocol_form_resolve_ca"))
                                .text_color(|| theme().foreground),
                        ),
                )
                .child(
                    button()
                        .test_id("protocol-studio-save")
                        .on_press(move || {
                            let Some(draft) = observed.with(|studio| {
                                studio.as_ref().and_then(|studio| studio.draft.clone())
                            }) else {
                                return;
                            };
                            dispatch(CommandIntent::SaveCustomNodeDraft {
                                draft: Box::new(draft),
                            });
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().primary)
                        .child(
                            text(|| store::tr("protocol_form_save"))
                                .text_color(move || theme().primary_foreground),
                        ),
                ),
        )
        .child(
            text(move || {
                observed.with(|studio| {
                    let Some(studio) = studio else {
                        return store::tr("protocol_form_trust_empty");
                    };
                    if studio.ca_trust.notes.is_empty() {
                        store::tr("protocol_form_trust_empty")
                    } else {
                        studio.ca_trust.notes.join(" · ")
                    }
                })
            })
            .test_id("protocol-studio-ca-trust")
            .text_color(|| theme().muted_foreground),
        )
}

fn field(
    test_id: &'static str,
    label_key: &'static str,
    value: Signal<String>,
    wire: &'static str,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .child(text(move || store::tr(label_key)).text_color(|| theme().muted_foreground))
        .child(
            styled_input()
                .test_id(test_id)
                .value(move || value.get())
                .on_change(move |text: &str| {
                    let text = text.to_owned();
                    value.set(text.clone());
                    dispatch(CommandIntent::UpdateCustomNodeDraftField {
                        field: wire.to_owned(),
                        value: text,
                    });
                })
                .px_3()
                .py_2(),
        )
}

/// Prepare a draft from the smallest complete typed form: name, server,
/// protocol and port. The codec owner publishes the resulting report and
/// URI preview; this page never derives either locally.
pub(super) fn create_form() -> impl IntoElement {
    let name = signal(String::new());
    let server = signal(String::new());
    let node_type = signal("vless".to_owned());
    let port = signal("443".to_owned());
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(ui_widgets::icon_svg(IconSemantic::Plus, 13.0, || {
                    ui::tone_ink(Tone::Accent)
                }))
                .child(
                    text(|| store::tr("profiles_custom_node_toggle"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(|| theme().foreground),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    styled_input()
                        .test_id("protocol-studio-name")
                        .value(move || name.get())
                        .placeholder(move || store::tr("custom_node_name"))
                        .on_change(move |value: &str| name.set(value.to_owned()))
                        .flex_1()
                        .min_w(move || ui::clamped_min_w_inset(160.0, 32.0)),
                )
                .child(
                    styled_input()
                        .test_id("protocol-studio-server")
                        .value(move || server.get())
                        .placeholder(move || store::tr("custom_node_server"))
                        .on_change(move |value: &str| server.set(value.to_owned()))
                        .flex_1()
                        .min_w(move || ui::clamped_min_w_inset(200.0, 32.0)),
                )
                .child(
                    styled_input()
                        .test_id("protocol-studio-type")
                        .value(move || node_type.get())
                        .placeholder(move || store::tr("custom_node_type"))
                        .on_change(move |value: &str| node_type.set(value.to_owned()))
                        .flex_1()
                        .min_w(move || ui::clamped_min_w_inset(110.0, 32.0)),
                )
                .child(
                    styled_input()
                        .test_id("protocol-studio-port")
                        .value(move || port.get())
                        .placeholder(move || store::tr("custom_node_port"))
                        .on_change(move |value: &str| port.set(value.to_owned()))
                        .flex_1()
                        .min_w(move || ui::clamped_min_w_inset(90.0, 32.0)),
                )
                .child(
                    button()
                        .test_id("protocol-studio-prepare")
                        .disabled(move || {
                            name.with(|value| value.trim().is_empty())
                                || server.with(|value| value.trim().is_empty())
                                || port.with(|value| value.parse::<u16>().is_err())
                        })
                        .on_press(move || {
                            let Ok(port) = port.get_untracked().parse::<u16>() else {
                                return;
                            };
                            let mut draft = ProtocolDraft::new(node_type.get_untracked());
                            draft.name = name.get_untracked();
                            draft.server = server.get_untracked();
                            draft.port = port;
                            dispatch(CommandIntent::PrepareCustomNodeDraft {
                                draft: Box::new(draft),
                            });
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().primary)
                        .child(ui_widgets::action_label(
                            IconSemantic::Check,
                            TextRole::Body,
                            || theme().primary_foreground,
                            || store::tr("protocol_form_prepare"),
                        )),
                ),
        )
}
