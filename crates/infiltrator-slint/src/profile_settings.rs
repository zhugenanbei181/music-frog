//! The settings sheet carries only the user's proposed replacement. A
//! separately bound observation guards both the gesture and its owner worker.
use crate::{AppWindow, SlintAction, SlintProductHost, WorkerRequest, clone_latest};
use crate::{lumen_projection, surface};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::profile_age_credential::{
    AgePrivateKey, ProfileAgeCredentialOwnerReadback, ProfileAgeCredentialOwnerRequest,
    ProfileAgeCredentialReadOutcome, ProfileAgeCredentialState,
};
use infiltrator_contract::subscription_import::SubscriptionScheduleDraft;
use infiltrator_contract::surface_snapshot::{ProfileSnapshot, SurfaceSnapshot};
use infiltrator_domain::profile_source::hash_document_bytes;
use infiltrator_domain::subscription::CheckedSubscriptionUrl;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::profile_document_identity::ProfileId;
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub(crate) struct Target {
    ticket: i32,
    scope: CoreScope,
    profile_id: String,
    observed_name: String,
    source_hash: String,
    protection: ProfileWriteProtection,
}

impl Target {
    fn observe(snapshot: &SurfaceSnapshot, id: &str, ticket: i32) -> Option<Self> {
        let scope = snapshot.core.scope()?;
        let profile = ready_profile(snapshot, id)?;
        Some(Self {
            ticket,
            scope,
            profile_id: id.to_owned(),
            observed_name: profile.name.clone(),
            source_hash: hash_document_bytes(&profile.url),
            protection: profile.write_protection,
        })
    }

    fn profile<'a>(&self, snapshot: &'a SurfaceSnapshot) -> Option<&'a ProfileSnapshot> {
        if snapshot.core.scope().as_ref() != Some(&self.scope) {
            return None;
        }
        ready_profile(snapshot, &self.profile_id)
    }

    fn unchanged<'a>(&self, snapshot: &'a SurfaceSnapshot) -> Option<&'a ProfileSnapshot> {
        let profile = self.profile(snapshot)?;
        (profile.name == self.observed_name
            && profile.write_protection == self.protection
            && hash_document_bytes(&profile.url) == self.source_hash)
            .then_some(profile)
    }

    fn visible(&self, window: &AppWindow) -> bool {
        self.ticket == window.get_profile_settings_ticket()
            && self.profile_id == window.get_profile_settings_id().as_str()
    }
}

fn ready_profile<'a>(snapshot: &'a SurfaceSnapshot, id: &str) -> Option<&'a ProfileSnapshot> {
    let page = &snapshot.pages.profiles;
    if page.status != PageStatus::Ready {
        return None;
    }
    page.data
        .as_ref()?
        .profiles
        .iter()
        .find(|profile| profile.id == id)
}

pub(super) fn save_profile<'a>(
    snapshot: &'a SurfaceSnapshot,
    id: &str,
) -> Result<&'a ProfileSnapshot, Failure> {
    ready_profile(snapshot, id).ok_or_else(|| {
        Failure::new(
            ErrorCode::NotReady,
            "Profile was not authoritatively observed",
            true,
        )
    })
}

/// The replacement preserves the currently observed update policy.
pub(super) fn source_change(
    profile: &ProfileSnapshot,
    proposed: &str,
) -> Result<Option<CommandIntent>, Failure> {
    let proposed = proposed.trim();
    if proposed.is_empty() || proposed == profile.url.trim() {
        return Ok(None);
    }
    let checked = CheckedSubscriptionUrl::parse(proposed)
        .map_err(|_| Failure::new(ErrorCode::InvalidInput, "Invalid replacement source", false))?;
    Ok(Some(CommandIntent::UpdateSubscriptionSchedule {
        profile_id: profile.id.clone(),
        draft: SubscriptionScheduleDraft {
            url: checked.as_str().to_owned(),
            auto_update_enabled: profile.auto_update_enabled,
            update_interval_hours: profile
                .update_interval_hours
                .map(|hours| hours.to_string())
                .unwrap_or_default(),
            cron_expression: profile.cron_expression.clone(),
        },
    }))
}

fn build_action(
    profile: &ProfileSnapshot,
    name: &str,
    replacement: &str,
    secret: &str,
) -> Result<Option<SlintAction>, (&'static str, ErrorCode)> {
    let name = name.trim();
    let name = (name != profile.name).then(|| name.to_owned());
    let replacement = replacement.trim();
    if !profile.write_protection.is_protected() && (!replacement.is_empty() || !secret.is_empty()) {
        return Err(("profiles_settings_save_unconfirmed", ErrorCode::Unsupported));
    }
    let source = source_change(profile, replacement)
        .map_err(|failure| ("profiles_settings_url_invalid", failure.code))?;
    let credential = if secret.is_empty() {
        None
    } else {
        Some(AgePrivateKey::new(secret.to_owned()).map_err(|_| {
            (
                "profiles_settings_save_unconfirmed",
                ErrorCode::InvalidInput,
            )
        })?)
    };
    if source.is_some() || credential.is_some() {
        return Ok(Some(SlintAction::SaveProfileSettings {
            profile_id: profile.id.clone(),
            name,
            // This is only the user's explicit replacement, never the old value.
            url: if source.is_some() {
                replacement.to_owned()
            } else {
                String::new()
            },
            private_key: credential,
        }));
    }
    Ok(name.map(|name| {
        SlintAction::Command(CommandIntent::RenameProfile {
            profile_id: profile.id.clone(),
            name,
        })
    }))
}

pub(crate) enum Request {
    ReadCredential(Target),
    Save(Target, SlintAction),
    ClearCredential(Target),
}

enum Completion {
    Saved,
    ClearedCredential,
    CredentialObserved(bool),
    CredentialUnobserved,
    Unconfirmed,
    Retired,
}

pub(crate) struct Reply {
    ticket: i32,
    scope: CoreScope,
    completion: Completion,
}

impl Request {
    /// Validate the same current owner snapshot that is passed into routing.
    /// The underlying application still checks the scope when it executes.
    pub(crate) fn route(self, host: &dyn SlintProductHost) -> Reply {
        let target = match &self {
            Self::ReadCredential(target)
            | Self::Save(target, _)
            | Self::ClearCredential(target) => target,
        };
        let ticket = target.ticket;
        let scope = target.scope.clone();
        let current = match host.read_snapshot() {
            Ok(snapshot) if target.unchanged(&snapshot).is_some() => snapshot,
            _ => {
                return Reply {
                    ticket,
                    scope,
                    completion: Completion::Retired,
                };
            }
        };
        let completion = match self {
            Self::Save(_, action) => match host.execute_typed(Some(&current), action) {
                Ok(_) => Completion::Saved,
                Err(_) => Completion::Unconfirmed,
            },
            Self::ClearCredential(target) => {
                let action = SlintAction::ClearProfileAgeCredential {
                    profile_id: target.profile_id,
                };
                match host.execute_typed(Some(&current), action) {
                    Ok(_) => Completion::ClearedCredential,
                    Err(_) => Completion::Unconfirmed,
                }
            }
            Self::ReadCredential(target) => read_credential(host, &target),
        };
        Reply {
            ticket,
            scope,
            completion,
        }
    }

    pub(crate) fn into_recorded_action(self) -> Option<SlintAction> {
        match self {
            Self::Save(_, action) => Some(action),
            Self::ClearCredential(target) => Some(SlintAction::ClearProfileAgeCredential {
                profile_id: target.profile_id,
            }),
            Self::ReadCredential(_) => None,
        }
    }
}

fn read_credential(host: &dyn SlintProductHost, target: &Target) -> Completion {
    let Ok(profile_id) = ProfileId::new(target.profile_id.clone()) else {
        return Completion::CredentialUnobserved;
    };
    let request = ProfileAgeCredentialOwnerRequest::Read {
        scope: target.scope.clone(),
        profile_id: profile_id.clone(),
    };
    match host.execute_age_credential_request(request) {
        Ok(ProfileAgeCredentialOwnerReadback::Read(
            ProfileAgeCredentialReadOutcome::Observed { current, .. },
        )) if current.engine_id == target.scope.identity.engine
            && current.profile_id == profile_id =>
        {
            Completion::CredentialObserved(current.state == ProfileAgeCredentialState::Configured)
        }
        _ => Completion::CredentialUnobserved,
    }
}

impl Reply {
    pub(crate) fn project(self, window: &AppWindow, snapshot: Option<&SurfaceSnapshot>) {
        if window.get_profile_settings_ticket() != self.ticket {
            return;
        }
        let completion = if snapshot.and_then(|s| s.core.scope()).as_ref() == Some(&self.scope) {
            self.completion
        } else {
            Completion::Retired
        };
        match completion {
            Completion::Saved => window.invoke_cancel_profile_settings(),
            Completion::ClearedCredential => {
                window.set_profile_settings_saving(false);
                window.set_profile_settings_age_key("".into());
                window.set_profile_settings_age_configured(false);
            }
            Completion::CredentialObserved(configured) => {
                window.set_profile_settings_age_configured(configured);
            }
            Completion::CredentialUnobserved => {}
            Completion::Unconfirmed => {
                window.set_profile_settings_saving(false);
                // Remote failures may echo the attempted URL or key.
                failure_notice(
                    window,
                    snapshot,
                    "profiles_settings_save_unconfirmed",
                    ErrorCode::NotReady,
                );
            }
            Completion::Retired => {
                window.invoke_cancel_profile_settings();
                failure_notice(
                    window,
                    snapshot,
                    "profiles_settings_owner_changed",
                    ErrorCode::NotReady,
                );
            }
        }
    }
}

fn language(snapshot: Option<&SurfaceSnapshot>) -> String {
    snapshot
        .map(lumen_projection::snapshot_language)
        .unwrap_or_else(|| "zh-CN".to_owned())
}

fn failure_notice(
    window: &AppWindow,
    snapshot: Option<&SurfaceSnapshot>,
    key: &str,
    code: ErrorCode,
) {
    let copy = Lang(&language(snapshot)).tr(key).into_owned();
    let failure = Failure::new(code, copy.clone(), true);
    surface::report_failure(&failure);
    if window.get_profile_settings_id().is_empty() {
        window.set_notice(copy.into());
    } else {
        window.set_profile_settings_message(copy.into());
    }
}

fn source_summary(source: &str, lang: &Lang<'_>) -> String {
    let source = source.trim();
    if source.is_empty() {
        return lang.tr("profiles_settings_source_none").into_owned();
    }
    safe_origin(source)
        .unwrap_or_else(|| lang.tr("profiles_settings_source_configured").into_owned())
}

fn safe_origin(source: &str) -> Option<String> {
    let (scheme, trailing) = source.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") || trailing.contains('\\') {
        return None;
    }
    let authority = trailing.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    if authority.len() > 260
        || !authority
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
    {
        return None;
    }
    let clean = format!("{scheme}://{authority}/");
    CheckedSubscriptionUrl::parse(&clean).ok()?;
    Some(format!("{clean}…"))
}

fn clear(window: &AppWindow) {
    window.set_profile_settings_id("".into());
    window.set_profile_settings_ticket(0);
    window.set_profile_settings_name("".into());
    window.set_profile_settings_url("".into());
    window.set_profile_settings_location("".into());
    window.set_profile_settings_message("".into());
    window.set_profile_settings_age_key("".into());
    window.set_profile_settings_age_configured(false);
    window.set_profile_settings_saving(false);
}

pub(crate) fn register(
    window: &AppWindow,
    requests: Sender<WorkerRequest>,
    latest: Arc<Mutex<Option<SurfaceSnapshot>>>,
) {
    let current: Rc<RefCell<Option<Target>>> = Rc::new(RefCell::new(None));
    let sequence = Cell::new(0_i32);
    let opening = Rc::clone(&current);
    let open_latest = Arc::clone(&latest);
    let open_requests = requests.clone();
    let weak = window.as_weak();
    window.on_open_profile_settings(move |id| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let snapshot = clone_latest(&open_latest);
        let ticket = sequence.get().wrapping_add(1).max(1);
        let target = snapshot
            .as_ref()
            .and_then(|snap| Target::observe(snap, id.as_str(), ticket));
        let Some(target) = target else {
            failure_notice(
                &window,
                snapshot.as_ref(),
                "profiles_settings_source_unavailable",
                ErrorCode::NotReady,
            );
            return;
        };
        let Some(snap) = snapshot.as_ref() else {
            return;
        };
        let Some(profile) = target.profile(snap) else {
            return;
        };
        sequence.set(ticket);
        *opening.borrow_mut() = Some(target.clone());
        let code = language(Some(snap));
        let lang = Lang(&code);
        let remote = profile.write_protection.is_protected();
        window.set_profile_settings_ticket(ticket);
        window.set_profile_settings_name(profile.name.clone().into());
        window.set_profile_settings_url("".into());
        window.set_profile_settings_location(source_summary(&profile.url, &lang).into());
        window.set_profile_settings_replace_label(
            lang.tr("profiles_settings_replace_url").into_owned().into(),
        );
        window.set_profile_settings_kind(
            if remote {
                "remote_subscription"
            } else {
                "local_yaml"
            }
            .into(),
        );
        window.set_profile_settings_age_key("".into());
        window.set_profile_settings_age_configured(false);
        window.set_profile_settings_saving(false);
        window.set_profile_settings_message("".into());
        window.set_notice("".into());
        // Publishing the id opens the real card sheet; never set it before
        // the new draft is cleared.
        window.set_profile_settings_id(id);
        if remote {
            let _ = open_requests.send(WorkerRequest::ProfileSettings(Request::ReadCredential(
                target,
            )));
        }
    });

    let closing = Rc::clone(&current);
    let weak = window.as_weak();
    window.on_cancel_profile_settings(move || {
        closing.borrow_mut().take();
        if let Some(window) = weak.upgrade() {
            clear(&window);
        }
    });

    let reconciling = Rc::clone(&current);
    let read_latest = Arc::clone(&latest);
    let weak = window.as_weak();
    window.on_profile_settings_observation_changed(move |present| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let Some(target) = reconciling
            .borrow()
            .clone()
            .filter(|target| target.visible(&window))
        else {
            return;
        };
        let snapshot = clone_latest(&read_latest);
        if !present
            || snapshot
                .as_ref()
                .is_none_or(|snap| target.profile(snap).is_none())
        {
            window.invoke_cancel_profile_settings();
            failure_notice(
                &window,
                snapshot.as_ref(),
                "profiles_settings_owner_changed",
                ErrorCode::NotReady,
            );
        }
    });

    let saving = Rc::clone(&current);
    let save_latest = Arc::clone(&latest);
    let save_requests = requests.clone();
    let weak = window.as_weak();
    window.on_save_profile_settings(move |id, name, replacement, secret| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        if window.get_profile_settings_saving() {
            return;
        }
        let Some(target) = saving
            .borrow()
            .clone()
            .filter(|target| target.visible(&window) && target.profile_id == id.as_str())
        else {
            return;
        };
        let snapshot = clone_latest(&save_latest);
        let Some(profile) = snapshot.as_ref().and_then(|snap| target.unchanged(snap)) else {
            window.invoke_cancel_profile_settings();
            failure_notice(
                &window,
                snapshot.as_ref(),
                "profiles_settings_owner_changed",
                ErrorCode::NotReady,
            );
            return;
        };
        match build_action(
            profile,
            name.as_str(),
            replacement.as_str(),
            secret.as_str(),
        ) {
            Ok(Some(action)) => {
                window.set_profile_settings_message("".into());
                window.set_profile_settings_saving(true);
                if save_requests
                    .send(WorkerRequest::ProfileSettings(Request::Save(
                        target, action,
                    )))
                    .is_err()
                {
                    window.set_profile_settings_saving(false);
                    failure_notice(
                        &window,
                        snapshot.as_ref(),
                        "profiles_settings_save_unconfirmed",
                        ErrorCode::NotReady,
                    );
                }
            }
            Ok(None) => window.invoke_cancel_profile_settings(),
            Err((key, code)) => failure_notice(&window, snapshot.as_ref(), key, code),
        }
    });

    let weak = window.as_weak();
    window.on_clear_profile_age_key(move |id| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        if window.get_profile_settings_saving() {
            return;
        }
        let Some(target) = current.borrow().clone().filter(|target| {
            target.visible(&window)
                && target.profile_id == id.as_str()
                && target.protection.is_protected()
        }) else {
            return;
        };
        let snapshot = clone_latest(&latest);
        if snapshot
            .as_ref()
            .is_none_or(|snap| target.unchanged(snap).is_none())
        {
            window.invoke_cancel_profile_settings();
            failure_notice(
                &window,
                snapshot.as_ref(),
                "profiles_settings_owner_changed",
                ErrorCode::NotReady,
            );
            return;
        }
        window.set_profile_settings_saving(true);
        if requests
            .send(WorkerRequest::ProfileSettings(Request::ClearCredential(
                target,
            )))
            .is_err()
        {
            window.set_profile_settings_saving(false);
            failure_notice(
                &window,
                snapshot.as_ref(),
                "profiles_settings_save_unconfirmed",
                ErrorCode::NotReady,
            );
        }
    });
}
