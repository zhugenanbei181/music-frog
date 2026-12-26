//! The privileged-network regression panel of the Settings page.
//!
//! The owner publishes the transaction's own state; the panel renders that
//! readback and offers the one typed run command. The panel never derives
//! the transaction's phase: it shows the owner's published state and its
//! own pending flag while the command is in flight.

use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::privileged_network::PrivilegedNetworkState;
use infiltrator_presentation::host_network_projection::privileged;
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// The privileged-network regression panel.
///
/// Mounted only when the owner has published a transaction readback
/// (revision above the unpublished default): with nothing published
/// there is no regression state to show, exactly as the TUN permission
/// panel mounts only when its Android owner fact exists. An unpublished
/// panel takes no space on the Settings page.
pub(super) fn panel() -> impl IntoElement {
    let published = computed(|| {
        store::read(|s| {
            s.map(|s| s.privileged_network.revision > 0)
                .unwrap_or(false)
        })
    });
    when(move || published.get(), panel_body).otherwise(view)
}

fn panel_body() -> impl IntoElement {
    let busy = signal(false);
    let presentation = computed(move || {
        let locale = store::locale();
        store::read(|s| {
            s.map(|s| {
                let catalog: &dyn TextCatalog = &Lang(&locale);
                let view = privileged(&s.privileged_network, catalog);
                (
                    view.status,
                    view.details,
                    view.start_enabled,
                    view.start_key.to_owned(),
                )
            })
        })
    });
    view()
        .test_id("settings-permission-panel")
        .flex_col()
        .gap_2()
        .p_3()
        .bg(|| theme().card)
        .rounded(|| theme().radius)
        .child(
            text(|| store::tr("privileged_network_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            text(|| store::tr("privileged_network_desc")).text_color(|| theme().muted_foreground),
        )
        .child(
            text(move || {
                presentation
                    .get()
                    .map(|(status, _, _, _)| status)
                    .unwrap_or_else(|| store::tr("shell_readout_unknown"))
            })
            .test_id("settings-permission-status")
            .text_color(|| theme().foreground),
        )
        .child(
            text(move || {
                presentation
                    .get()
                    .map(|(_, details, _, _)| details)
                    .unwrap_or_default()
            })
            .test_id("settings-permission-details")
            .text_color(|| theme().muted_foreground),
        )
        .child(
            button()
                .test_id("settings-permission-run")
                .self_start()
                .disabled(move || {
                    busy.get() || !presentation.get().is_some_and(|(_, _, enabled, _)| enabled)
                })
                .on_press(move || {
                    if busy.get_untracked() {
                        return;
                    }
                    busy.set(true);
                    let command = store::dispatch(CommandIntent::RunPrivilegedNetworkRegression);
                    spawn(async move {
                        let _ = command.await;
                        busy.set(false);
                    });
                })
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .child(
                    text(move || {
                        presentation
                            .get()
                            .map(|(_, _, _, key)| key)
                            .unwrap_or_else(|| store::tr("privileged_network_run"))
                    })
                    .text_color(|| theme().foreground),
                ),
        )
        .child(
            text(move || {
                store::read(|s| match s.map(|s| &s.privileged_network.state) {
                    Some(PrivilegedNetworkState::Unsupported { reason }) => reason.clone(),
                    Some(PrivilegedNetworkState::Failed { failure }) => failure.message.clone(),
                    _ => String::new(),
                })
            })
            .test_id("settings-permission-reason")
            .text_color(|| theme().destructive),
        )
}
