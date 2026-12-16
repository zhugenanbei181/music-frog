//! A workspace read stays distinct from a command. Retrying asks for a
//! fresh owner snapshot; it never guesses data or dispatches a mutation.

use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::store;

pub(super) fn status<T>(page: Option<&PageData<T>>) -> PageStatus {
    match page {
        Some(page) if page.status != PageStatus::Ready || page.data.is_some() => {
            page.status.clone()
        }
        _ => PageStatus::Loading,
    }
}

pub(super) fn ready<T>(page: &PageData<T>) -> Option<&T> {
    (page.status == PageStatus::Ready)
        .then_some(page.data.as_ref())
        .flatten()
}

pub(super) fn banner(
    id: &'static str,
    section: &'static str,
    empty: &'static str,
    read: impl Fn() -> PageStatus + 'static,
) -> impl IntoElement {
    let owner = Owner::current();
    let state = computed(read);
    let busy = signal(false);
    when(
        move || state.get() != PageStatus::Ready,
        move || {
            view()
                .test_id(id)
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .p_3()
                .rounded(|| theme().radius)
                .bg(|| theme().card)
                .child(
                    text(move || state.with(|state| detail(section, empty, state)))
                        .text_color(|| theme().muted_foreground),
                )
                .child(
                    when(
                        move || state.with(can_retry),
                        move || {
                            button()
                                .test_id("workspace-read-retry")
                                .disabled(move || busy.get())
                                .on_press(move || {
                                    if busy.get_untracked() || !state.with(can_retry) {
                                        return;
                                    }
                                    busy.set(true);
                                    owner.run(|| {
                                        spawn(async move {
                                            let _ = store::refresh().await;
                                            busy.set(false);
                                        });
                                    });
                                })
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().sidebar_accent)
                                .child(
                                    text(move || {
                                        store::tr(if busy.get() {
                                            "page_controls_loading"
                                        } else {
                                            "common_retry"
                                        })
                                    })
                                    .text_color(|| theme().foreground),
                                )
                        },
                    )
                    .otherwise(view),
                )
        },
    )
    .otherwise(view)
}

fn detail(section: &str, empty: &str, state: &PageStatus) -> String {
    match state {
        PageStatus::Loading => store::tr("page_controls_loading"),
        PageStatus::Ready => String::new(),
        PageStatus::Empty => store::tr(empty),
        PageStatus::Failed { failure } | PageStatus::Unavailable { failure } => {
            let key = if matches!(state, PageStatus::Failed { .. }) {
                "workspace_read_failed"
            } else {
                "workspace_unavailable"
            };
            let section = store::tr(section);
            let reason: String = redact_line(&failure.message, &[])
                .chars()
                .take(240)
                .collect();
            interpolate(
                &store::tr(key),
                &[("section", &section), ("reason", &reason)],
            )
        }
    }
}

fn can_retry(state: &PageStatus) -> bool {
    matches!(state, PageStatus::Failed { failure } if failure.retryable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lurker_core_contract::error::{ErrorCode, Failure};

    #[test]
    fn only_an_observed_ready_payload_can_author_controls() {
        let status_without_data = PageData::<u8> {
            status: PageStatus::Ready,
            data: None,
        };
        assert_eq!(status(Some(&status_without_data)), PageStatus::Loading);
        assert!(ready(&status_without_data).is_none());
        let wrong_owner = PageData {
            status: PageStatus::Failed {
                failure: Failure::new(ErrorCode::NotReady, "read failed", true),
            },
            data: Some(1),
        };
        assert!(ready(&wrong_owner).is_none());
        assert!(can_retry(&wrong_owner.status));
        assert!(!can_retry(
            &PageData::<u8>::unavailable(Failure::unsupported("unavailable")).status
        ));
    }
}
