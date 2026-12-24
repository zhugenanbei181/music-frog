//! The import dialog owns its draft and review, never the owner's catalog.
use super::{action, import_intent};
use crate::components::field::styled_input;
use crate::components::ui;
use crate::store;
use infiltrator_contract::command::CommandResult;
use infiltrator_contract::design_resources::IconSemantic;
use infiltrator_contract::subscription_import::SubscriptionImportChannel;
use lurker_core_contract::identity::CoreScope;
use lurker_ui_presentation::copy::interpolate;
use lurker_ui_presentation::failure_projection::{FailureLocalizationProjection, project_failure};
use nsh_base::{button, dialog, theme};
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Draft,
    Pending,
    Refused(FailureLocalizationProjection),
    Unconfirmed,
}

impl Phase {
    fn editable(&self) -> bool {
        matches!(self, Self::Draft | Self::Refused(_))
    }
}

fn core_scope() -> Option<CoreScope> {
    store::read(|snapshot| snapshot.and_then(|s| s.core.scope()))
}

pub(super) fn modal(open: Signal<bool>) -> impl IntoElement {
    let name = signal(String::new());
    let source = signal(String::new());
    let channel = signal(SubscriptionImportChannel::Url);
    let phase = signal(Phase::Draft);
    let expected = signal(core_scope());
    let stale = computed(move || core_scope() != expected.get());
    let owner = Owner::current();
    let editable = move || !stale.get() && phase.with(Phase::editable);
    let cancel = move || {
        if phase.get_untracked() != Phase::Pending {
            open.set(false);
        }
    };
    let can_submit = move || {
        editable()
            && !name.with(|v| v.trim().is_empty())
            && (channel.get() == SubscriptionImportChannel::Clipboard
                || !source.with(|v| v.trim().is_empty()))
    };

    let submit = move || {
        if !editable() {
            return;
        }
        let Some(intent) = import_intent(
            &name.get_untracked(),
            &source.get_untracked(),
            channel.get_untracked(),
        ) else {
            return;
        };
        phase.set(Phase::Pending);
        let command = store::dispatch_profile_import(intent);
        owner.run(|| {
            spawn(async move {
                let result = command.await;
                if phase.try_get() != Some(Phase::Pending) {
                    return;
                }
                phase.set(if stale.get_untracked() {
                    // Refresh may return the new owner's catalog after our
                    // previous owner's terminal. It isn't this draft's result.
                    Phase::Unconfirmed
                } else {
                    match result {
                        Ok(CommandResult::Completed { .. }) => {
                            open.set(false);
                            return;
                        }
                        Ok(_) => Phase::Unconfirmed,
                        Err(error) => Phase::Refused(project_failure(&error.into())),
                    }
                });
            })
        });
    };

    let mut channels = view().flex_row().flex_wrap().gap_2();
    for choice in [
        SubscriptionImportChannel::Url,
        SubscriptionImportChannel::LocalFile,
        SubscriptionImportChannel::Clipboard,
    ] {
        let choice_id = match choice {
            SubscriptionImportChannel::Url => "profile-import-channel-url",
            SubscriptionImportChannel::LocalFile => "profile-import-channel-file",
            SubscriptionImportChannel::Clipboard => "profile-import-channel-clipboard",
        };
        channels = channels.child(
            button()
                .test_id(choice_id)
                .selected(move || channel.get() == choice)
                .disabled(move || !editable())
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr(channel_label(choice)))
                        .text_color(move || theme().foreground),
                )
                .on_press(move || {
                    if editable() && channel.get_untracked() != choice {
                        channel.set(choice);
                        source.set(String::new());
                        phase.set(Phase::Draft);
                    }
                }),
        );
    }

    dialog()
        .test_id("profile-import-modal")
        .label(move || store::tr("profiles_import_channels_title"))
        .close_on_escape(move || phase.get() != Phase::Pending)
        .close_on_backdrop_press(false)
        .close_on_swipe(false)
        .on_cancel(cancel)
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .p_4()
                .bg(ui::modal_scrim)
                .child(
                    view()
                        .w_full()
                        .max_w(px(540.0))
                        .flex_col()
                        .gap_2()
                        .p_4()
                        .rounded(move || theme().radius)
                        .bg(move || theme().card)
                        .child(
                            text(move || store::tr("profiles_import_channels_title"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(field(
                            "profile-import-name",
                            name,
                            phase,
                            editable,
                            || store::tr("profiles_local_name_placeholder"),
                            || store::tr("profiles_import_name_placeholder"),
                        ))
                        .child(
                            when(
                                move || channel.get() != SubscriptionImportChannel::Clipboard,
                                move || {
                                    field(
                                        "profile-import-source",
                                        source,
                                        phase,
                                        editable,
                                        move || {
                                            store::tr(match channel.get() {
                                                SubscriptionImportChannel::LocalFile => {
                                                    "profiles_local_path_placeholder"
                                                }
                                                _ => "profiles_subscription_url",
                                            })
                                        },
                                        move || match channel.get() {
                                            SubscriptionImportChannel::LocalFile => {
                                                "profile.yaml".into()
                                            }
                                            _ => "https://example.test/profile.yaml".into(),
                                        },
                                    )
                                },
                            )
                            .otherwise(move || {
                                text(move || store::tr("profiles_import_clipboard_at_confirm"))
                                    .text_color(move || theme().muted_foreground)
                            }),
                        )
                        .child(channels)
                        .child(
                            when(
                                move || {
                                    phase.get() != Phase::Pending
                                        && (stale.get() || !matches!(phase.get(), Phase::Draft))
                                },
                                move || {
                                    text(move || {
                                        if stale.get() {
                                            return store::tr("profiles_import_owner_changed");
                                        }
                                        phase.with(|state| match state {
                                            Phase::Refused(failure) => refusal_text(*failure),
                                            Phase::Unconfirmed => {
                                                store::tr("profiles_import_terminal_unknown")
                                            }
                                            _ => String::new(),
                                        })
                                    })
                                    .test_id("profile-import-error")
                                    .text_color(move || theme().destructive)
                                },
                            )
                            .otherwise(view),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    button()
                                        .test_id("profile-import-confirm")
                                        .disabled(move || !can_submit())
                                        .on_press(submit)
                                        .px_3()
                                        .py_2()
                                        .rounded(move || theme().radius)
                                        .bg(move || theme().primary)
                                        .child(
                                            text(move || {
                                                store::tr(if phase.get() == Phase::Pending {
                                                    "profiles_importing"
                                                } else if channel.get()
                                                    == SubscriptionImportChannel::LocalFile
                                                {
                                                    "profiles_import_local_btn"
                                                } else {
                                                    "profiles_import_btn"
                                                })
                                            })
                                            .text_color(move || theme().primary_foreground),
                                        ),
                                )
                                .child(
                                    when(
                                        move || phase.get() != Phase::Pending,
                                        move || action(IconSemantic::Close, "btn_cancel", cancel),
                                    )
                                    .otherwise(view),
                                ),
                        ),
                ),
        )
}

fn field(
    id: &str,
    value: Signal<String>,
    phase: Signal<Phase>,
    editable: impl Fn() -> bool + Copy + 'static,
    label: impl Fn() -> String + Copy + 'static,
    hint: impl Fn() -> String + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .min_w(px(0.0))
        .child(
            text(label)
                .test_id(&format!("{id}-label"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().card_foreground),
        )
        .child(
            styled_input()
                .test_id(id)
                .label(label)
                .disabled(move || !editable())
                .value(move || value.get())
                .on_change(move |text: &str| {
                    if editable() {
                        value.set(text.to_owned());
                        phase.set(Phase::Draft);
                    }
                })
                .placeholder(hint)
                // The native fallback uses the wrong contrast in dark mode.
                // Pair the value and hint with the actual field background.
                .style_with(|style| style.placeholder_color(|| theme().card_foreground))
                .bg(|| theme().card)
                .text_color(|| theme().card_foreground)
                .border_1()
                .border_color(|| theme().muted_foreground)
                .rounded(|| theme().radius)
                .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().card_foreground))
                .min_w(px(0.0))
                .px_3()
                .py_2(),
        )
}

fn refusal_text(failure: FailureLocalizationProjection) -> String {
    // Import diagnostics can contain complete sources from the request
    // adapter. Only the typed category and optional YAML position are safe.
    let label = store::tr(failure.key.shared_key());
    if let (Some(line), Some(column)) = (failure.line, failure.column) {
        interpolate(
            &label,
            &[("line", &line.to_string()), ("column", &column.to_string())],
        )
    } else {
        label
    }
}

fn channel_label(choice: SubscriptionImportChannel) -> &'static str {
    match choice {
        SubscriptionImportChannel::Url => "profiles_import_url_action",
        SubscriptionImportChannel::LocalFile => "profiles_import_file_action",
        SubscriptionImportChannel::Clipboard => "profiles_import_clipboard_action",
    }
}
