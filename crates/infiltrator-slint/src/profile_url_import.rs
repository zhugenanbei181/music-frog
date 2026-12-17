//! Add URL replies belong to one open import sheet, not the global notice.

use crate::surface::report_failure;
use crate::{AppWindow, SlintAction, SlintProductHost, SurfaceSnapshot, WorkerRequest};
use infiltrator_contract::profile_age_credential::AgePrivateKey;
use infiltrator_domain::profiles::sanitize_profile_name;
use infiltrator_shared::i18n_interpolator::localize;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::failure_projection::{FailureLocalizationProjection, project_failure};
use slint::ComponentHandle;
use std::cell::Cell;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

pub(crate) struct Request {
    ticket: i32,
    name: String,
    url: String,
    private_key: Option<AgePrivateKey>,
}

impl Request {
    pub(crate) fn into_action(self) -> SlintAction {
        SlintAction::ImportEncryptedSubscription {
            name: self.name,
            url: self.url,
            private_key: self.private_key,
        }
    }

    pub(crate) fn route(
        self,
        host: &dyn SlintProductHost,
        snapshot: Option<&SurfaceSnapshot>,
    ) -> Reply {
        let ticket = self.ticket;
        let catalog_target = snapshot.and_then(|observed| {
            Some(CatalogTarget {
                scope: observed.core.scope()?,
                profile: sanitize_profile_name(&self.name).ok()?,
            })
        });
        let result = host
            .execute_typed(snapshot, self.into_action())
            .map(|_| catalog_target)
            .map_err(|failure| project_failure(&failure));
        Reply { ticket, result }
    }
}

struct CatalogTarget {
    scope: CoreScope,
    profile: String,
}

struct AwaitingPublication {
    ticket: i32,
    target: CatalogTarget,
}

/// One window's successful URL submission, still awaiting actual catalog
/// publication. A bare row count cannot identify the request that added it.
#[derive(Default)]
pub(crate) struct Completion {
    awaiting: Mutex<Option<AwaitingPublication>>,
}

impl Completion {
    pub(crate) fn observe(&self, window: &AppWindow, snapshot: &SurfaceSnapshot) {
        let Ok(mut awaiting) = self.awaiting.lock() else {
            return;
        };
        let Some(pending) = awaiting.as_ref() else {
            return;
        };
        if !current_ticket(window, pending.ticket) {
            awaiting.take();
            return;
        }
        let Some(scope) = snapshot.core.scope() else {
            return;
        };
        if scope != pending.target.scope {
            awaiting.take();
            return;
        }
        let observation = &snapshot.pages.profiles;
        if observation.status != PageStatus::Ready
            || !observation.data.as_ref().is_some_and(|page| {
                page.profiles
                    .iter()
                    .any(|profile| profile.id == pending.target.profile)
            })
        {
            return;
        }
        let ticket = pending.ticket;
        awaiting.take();
        drop(awaiting);
        window.invoke_finish_profile_url_import(ticket);
    }
}

pub(crate) struct Reply {
    ticket: i32,
    result: Result<Option<CatalogTarget>, FailureLocalizationProjection>,
}

impl Reply {
    pub(crate) fn project(self, window: &AppWindow, completion: &Completion) {
        if !current_ticket(window, self.ticket) {
            return;
        }
        let (target, message) = match self.result {
            Ok(target) => (target, String::new()),
            Err(failure) => (None, diagnostic(window, failure)),
        };
        if let Ok(mut awaiting) = completion.awaiting.lock() {
            *awaiting = target.map(|target| AwaitingPublication {
                ticket: self.ticket,
                target,
            });
        }
        window.set_profile_add_url_notice(message.into());
    }
}

fn current_ticket(window: &AppWindow, ticket: i32) -> bool {
    url_sheet_is_open(window) && window.get_profile_add_url_ticket() == ticket
}

fn url_sheet_is_open(window: &AppWindow) -> bool {
    window.get_profile_add_open() && window.get_profile_add_kind_index() == 0
}

fn diagnostic(window: &AppWindow, failure: FailureLocalizationProjection) -> String {
    let language = window.get_current_translated_language();
    let language = if language.is_empty() {
        "zh-CN"
    } else {
        language.as_str()
    };
    let key = failure.key.shared_key();
    if let (Some(line), Some(column)) = (failure.line, failure.column) {
        localize(
            language,
            key,
            &[("line", line.to_string()), ("column", column.to_string())],
        )
    } else {
        Lang(language).tr(key).into_owned()
    }
}

fn report_local(window: &AppWindow, failure: Failure) {
    window.set_profile_add_url_notice(failure.message.clone().into());
    report_failure(&failure);
}

fn report_unavailable(window: &AppWindow, failure: Failure) {
    let message = diagnostic(window, project_failure(&failure));
    report_local(
        window,
        Failure::new(failure.code, message, failure.retryable),
    );
}

pub(crate) fn register(
    window: &AppWindow,
    requests: Sender<WorkerRequest>,
    latest: Arc<Mutex<Option<SurfaceSnapshot>>>,
) {
    let weak = window.as_weak();
    let sequence = Cell::new(0_i32);
    window.on_add_url_profile(move |name, url, age_key| {
        let Some(window) = weak.upgrade().filter(url_sheet_is_open) else {
            return;
        };
        let Some(ticket) = sequence.get().checked_add(1) else {
            report_unavailable(&window, Failure::new(ErrorCode::NotReady, "", false));
            return;
        };
        sequence.set(ticket);
        window.set_profile_add_url_ticket(ticket);
        let private_key = if age_key.is_empty() {
            None
        } else {
            match AgePrivateKey::new(age_key.to_string()) {
                Ok(key) => Some(key),
                Err(error) => {
                    // This typed, local validator provides static format
                    // guidance; its Display never includes the attempted key.
                    report_local(
                        &window,
                        Failure::new(ErrorCode::InvalidInput, error.to_string(), false),
                    );
                    return;
                }
            }
        };

        if let Err(failure) = crate::require_snapshot(&latest) {
            report_unavailable(&window, failure);
            return;
        }
        if requests
            .send(WorkerRequest::ProfileUrlImport(Request {
                ticket,
                name: name.to_string(),
                url: url.to_string(),
                private_key,
            }))
            .is_err()
        {
            report_unavailable(&window, Failure::new(ErrorCode::NotReady, "", true));
        }
    });
}
