//! A row's update result belongs to the profile that sent it. Retry goes
//! through the same owner command, not a second fetch path in NSH.
use super::{Row, operation_failure, update_intent};
use crate::store;
use infiltrator_contract::command::CommandResult;
use lurker_core_contract::error::Failure;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Refresh {
    Idle,
    Updating,
    Completed,
    Rejected(Failure),
}

pub(super) fn controls(row: ReadSignal<Row>) -> impl IntoElement {
    let status = signal(Refresh::Idle);
    let label = move || match status.get() {
        Refresh::Updating => "surface_loading",
        Refresh::Rejected(failure) if failure.retryable => "common_retry",
        _ => "profiles_update_now",
    };
    let owner = Owner::current();
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            button()
                .test_id("profile-refresh")
                .disabled(move || !row.with(|r| r.can_refresh) || status.get() == Refresh::Updating)
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(move || store::tr(label())).text_color(move || theme().foreground))
                .on_press(move || {
                    if !row.with(|r| r.can_refresh) || status.get_untracked() == Refresh::Updating {
                        return;
                    }
                    status.set(Refresh::Updating);
                    let command = store::dispatch(row.with(|r| update_intent(&r.profile_id)));
                    owner.run(|| {
                        spawn(async move {
                            let result = command.await;
                            if status.try_get().is_some() {
                                status.set(match result {
                                    Ok(
                                        CommandResult::Completed { .. }
                                        | CommandResult::Produced { .. },
                                    ) => Refresh::Completed,
                                    Ok(_) => Refresh::Idle,
                                    Err(error) => Refresh::Rejected(error.into()),
                                });
                            }
                        })
                    });
                }),
        )
        .child(
            when(
                move || matches!(status.get(), Refresh::Completed | Refresh::Rejected(_)),
                move || {
                    text(move || {
                        status.with(|state| match state {
                            Refresh::Completed => store::tr("sub_update_success"),
                            Refresh::Rejected(failure) => operation_failure(failure),
                            _ => String::new(),
                        })
                    })
                    .test_id("profile-refresh-result")
                    .text_color(move || match status.get() {
                        Refresh::Rejected(_) => theme().destructive,
                        _ => theme().muted_foreground,
                    })
                },
            )
            .otherwise(view),
        )
}
