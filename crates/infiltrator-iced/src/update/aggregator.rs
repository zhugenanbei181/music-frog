//! DUAL-08 aggregator modal handlers.
//!
//! The modal owns no aggregation logic: it edits the shared
//! [`AggregationDraft`] fields, asks the shared
//! `ProfileAggregationApplication` for the preview, and stores the returned
//! `AggregationReport` verbatim. Save/activate/re-aggregate and the template
//! library all route through the same shared application, so the source
//! profiles are never touched.

use crate::state::AppState;
use crate::types::app::ToastStatus;
use crate::types::message::aggregator_action::AggregatorAction;
use crate::types::message::bus::Message;
use iced::Task;
use infiltrator_application::profile_aggregation_application::ProfileAggregationApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_application::profile_application::ProfileRuntimeAccess;
use infiltrator_contract::aggregator::{
    AggregatedProfileOutcome, AggregationActivationOutcome, AggregationCustomGroup,
    AggregationDraft, AggregationGroupKind, AggregationRenameRule,
};
use infiltrator_presentation::profiles_page_model::ProfilesOperation;
use infiltrator_shared::i18n_interpolator::interpolate;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::error::InfiltratorError;
use lurker_core_contract::lifecycle::CoreInactiveLifecycle;

type AggregationOutcome = AggregatedProfileOutcome;

impl AppState {
    /// The draft currently edited in the modal. Err carries the offending
    /// rename line so the surface can point at it instead of silently
    /// dropping a malformed rule.
    pub(crate) fn aggregator_draft(&self) -> Result<AggregationDraft, String> {
        Ok(AggregationDraft {
            source_profiles: self.profile.aggregator_selected_profiles.clone(),
            target_name: self.profile.aggregator_name_input.clone(),
            deduplicate: self.profile.aggregator_deduplicate,
            deduplicate_names: true,
            geo_cluster: self.profile.aggregator_geo_cluster,
            generate_groups: self.profile.aggregator_generate_groups,
            remove_emojis: self.profile.aggregator_remove_emojis,
            rename_rules: AggregationRenameRule::parse_list(&self.profile.aggregator_renames)?,
            custom_groups: self.profile.aggregator_custom_groups.clone(),
            availability_precheck: self.profile.aggregator_availability_precheck,
            activate_after_create: self.profile.aggregator_activate_after_create,
        })
    }

    /// Build the draft for a submit action, rendering a localized toast when
    /// the rename text is malformed.
    fn aggregator_submit_draft(&self) -> Result<AggregationDraft, Task<Message>> {
        self.aggregator_draft().map_err(|line| {
            let lang = Lang(&self.shell.lang);
            let text = interpolate(
                &lang.tr("aggregator_rename_invalid"),
                &[("line", line.as_str())],
            );
            Task::done(Message::ShowToast(text, ToastStatus::Error))
        })
    }

    fn aggregator_application(profiles: ProfileApplication) -> ProfileAggregationApplication {
        ProfileAggregationApplication::new(profiles)
    }

    pub(super) fn update_aggregator(&mut self, action: AggregatorAction) -> Task<Message> {
        match action {
            AggregatorAction::Open => {
                self.profile.aggregator_modal_open = true;
                self.profile.aggregator_selected_profiles = self
                    .profile
                    .profiles
                    .iter()
                    .map(|profile| profile.name.clone())
                    .collect();
                self.profile.aggregator_report = None;
                Task::done(Message::Aggregator(AggregatorAction::LoadTemplates))
            }
            AggregatorAction::Close => {
                self.profile.aggregator_modal_open = false;
                Task::none()
            }
            AggregatorAction::ToggleProfileSelection(name) => {
                let selected = &mut self.profile.aggregator_selected_profiles;
                match selected.iter().position(|entry| entry == &name) {
                    Some(position) => {
                        selected.remove(position);
                    }
                    None => selected.push(name),
                }
                // A changed source selection invalidates the previous preview.
                self.profile.aggregator_report = None;
                Task::none()
            }
            AggregatorAction::UpdateName(name) => {
                self.profile.aggregator_name_input = name;
                Task::none()
            }
            AggregatorAction::ToggleDeduplicate => {
                self.profile.aggregator_deduplicate = !self.profile.aggregator_deduplicate;
                self.profile.aggregator_report = None;
                Task::none()
            }
            AggregatorAction::ToggleGeoCluster => {
                self.profile.aggregator_geo_cluster = !self.profile.aggregator_geo_cluster;
                self.profile.aggregator_report = None;
                Task::none()
            }
            AggregatorAction::ToggleGenerateGroups => {
                self.profile.aggregator_generate_groups = !self.profile.aggregator_generate_groups;
                self.profile.aggregator_report = None;
                Task::none()
            }
            AggregatorAction::ToggleRemoveEmojis => {
                self.profile.aggregator_remove_emojis = !self.profile.aggregator_remove_emojis;
                self.profile.aggregator_report = None;
                Task::none()
            }
            AggregatorAction::ToggleAvailabilityPrecheck => {
                self.profile.aggregator_availability_precheck =
                    !self.profile.aggregator_availability_precheck;
                self.profile.aggregator_report = None;
                Task::none()
            }
            AggregatorAction::ToggleActivateAfterCreate => {
                self.profile.aggregator_activate_after_create =
                    !self.profile.aggregator_activate_after_create;
                Task::none()
            }
            AggregatorAction::UpdateRenames(text) => {
                self.profile.aggregator_renames = text;
                self.profile.aggregator_report = None;
                Task::none()
            }
            AggregatorAction::UpdateTemplateName(name) => {
                self.profile.aggregator_template_name = name;
                Task::none()
            }
            AggregatorAction::UpdateCustomGroupName(name) => {
                self.profile.aggregator_custom_name = name;
                Task::none()
            }
            AggregatorAction::UpdateCustomGroupKeywords(keywords) => {
                self.profile.aggregator_custom_keywords = keywords;
                Task::none()
            }
            AggregatorAction::AddCustomGroup => {
                let name = self.profile.aggregator_custom_name.trim().to_string();
                if name.is_empty() {
                    let lang = Lang(&self.shell.lang);
                    return Task::done(Message::ShowToast(
                        lang.tr("aggregator_custom_name_required").to_string(),
                        ToastStatus::Error,
                    ));
                }
                let keywords = self
                    .profile
                    .aggregator_custom_keywords
                    .split([',', '，', ';'])
                    .map(str::trim)
                    .filter(|keyword| !keyword.is_empty())
                    .map(str::to_string)
                    .collect();
                self.profile
                    .aggregator_custom_groups
                    .push(AggregationCustomGroup {
                        name,
                        group_type: AggregationGroupKind::Select,
                        member_keywords: keywords,
                    });
                self.profile.aggregator_custom_name.clear();
                self.profile.aggregator_custom_keywords.clear();
                self.profile.aggregator_report = None;
                Task::none()
            }
            AggregatorAction::RemoveCustomGroup(index) => {
                if index < self.profile.aggregator_custom_groups.len() {
                    self.profile.aggregator_custom_groups.remove(index);
                    self.profile.aggregator_report = None;
                }
                Task::none()
            }
            AggregatorAction::LoadTemplates => {
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let profiles = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        Self::aggregator_application(profiles)
                            .list_templates()
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    |result| Message::Aggregator(AggregatorAction::TemplatesLoaded(result)),
                )
            }
            AggregatorAction::TemplatesLoaded(result) => match result {
                Ok(templates) => {
                    self.profile.aggregator_templates = templates;
                    Task::none()
                }
                Err(error) => {
                    self.set_error(&error);
                    Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                }
            },
            AggregatorAction::ApplyTemplate(name) => {
                let Some(template) = self
                    .profile
                    .aggregator_templates
                    .iter()
                    .find(|template| template.name == name)
                    .cloned()
                else {
                    let lang = Lang(&self.shell.lang);
                    return Task::done(Message::ShowToast(
                        interpolate(
                            &lang.tr("aggregator_template_missing"),
                            &[("name", name.as_str())],
                        ),
                        ToastStatus::Error,
                    ));
                };
                self.apply_aggregator_template(&template.draft);
                self.profile.aggregator_report = None;
                self.profile.aggregator_template_name = template.name;
                Task::none()
            }
            AggregatorAction::SaveTemplate => {
                let draft = match self.aggregator_submit_draft() {
                    Ok(draft) => draft,
                    Err(task) => return task,
                };
                let name = self.profile.aggregator_template_name.clone();
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let profiles = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        Self::aggregator_application(profiles)
                            .save_template(&name, &draft)
                            .await
                            .map(|template| template.name)
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    |result| Message::Aggregator(AggregatorAction::TemplateSaved(result)),
                )
            }
            AggregatorAction::TemplateSaved(result) => match result {
                Ok(name) => Task::batch(vec![
                    Task::done(Message::Aggregator(AggregatorAction::LoadTemplates)),
                    Task::done(Message::ShowToast(
                        interpolate(
                            &Lang(&self.shell.lang).tr("aggregator_template_saved"),
                            &[("name", name.as_str())],
                        ),
                        ToastStatus::Success,
                    )),
                ]),
                Err(error) => {
                    self.set_error(&error);
                    Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                }
            },
            AggregatorAction::DeleteTemplate(name) => {
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let profiles = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        Self::aggregator_application(profiles)
                            .delete_template(&name)
                            .await
                            .map(|removed| (name, removed))
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    |result| Message::Aggregator(AggregatorAction::TemplateDeleted(result)),
                )
            }
            AggregatorAction::TemplateDeleted(result) => match result {
                Ok((_name, true)) => {
                    Task::done(Message::Aggregator(AggregatorAction::LoadTemplates))
                }
                Ok((name, false)) => {
                    let lang = Lang(&self.shell.lang);
                    Task::batch(vec![
                        Task::done(Message::ShowToast(
                            interpolate(
                                &lang.tr("aggregator_template_missing"),
                                &[("name", name.as_str())],
                            ),
                            ToastStatus::Warning,
                        )),
                        Task::done(Message::Aggregator(AggregatorAction::LoadTemplates)),
                    ])
                }
                Err(error) => {
                    self.set_error(&error);
                    Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                }
            },
            AggregatorAction::Preview => {
                if self.profile.aggregator_selected_profiles.is_empty() {
                    let lang = Lang(&self.shell.lang);
                    return Task::done(Message::ShowToast(
                        lang.tr("aggregator_select_source_required").to_string(),
                        ToastStatus::Error,
                    ));
                }
                let draft = match self.aggregator_submit_draft() {
                    Ok(draft) => draft,
                    Err(task) => return task,
                };
                self.profile.begin_operation(ProfilesOperation::Aggregate);
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let profiles = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        Self::aggregator_application(profiles)
                            .preview(&draft)
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    |result| Message::Aggregator(AggregatorAction::PreviewFinished(result)),
                )
            }
            AggregatorAction::PreviewFinished(result) => {
                self.profile.reset_operation(ProfilesOperation::Aggregate);
                match result {
                    Ok(report) => {
                        self.profile.aggregator_report = Some(report);
                        Task::none()
                    }
                    Err(error) => {
                        self.set_error(&error);
                        Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                    }
                }
            }
            AggregatorAction::Create => {
                if self.profile.aggregator_name_input.trim().is_empty() {
                    let lang = Lang(&self.shell.lang);
                    return Task::done(Message::ShowToast(
                        lang.tr("aggregator_name_required").to_string(),
                        ToastStatus::Error,
                    ));
                }
                let draft = match self.aggregator_submit_draft() {
                    Ok(draft) => draft,
                    Err(task) => return task,
                };
                self.profile.begin_operation(ProfilesOperation::Aggregate);
                // DUAL-08-12: carry the selected runtime access mode into the
                // shared exact-reference activation use case.
                let runtime = match self.runtime.runtime.clone() {
                    Some(runtime) => ProfileRuntimeAccess::CoreOwner(runtime),
                    None => ProfileRuntimeAccess::Offline,
                };
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let profiles = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        Self::aggregator_application(profiles)
                            .create_profile_with_access(runtime, &draft)
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    |result| Message::Aggregator(AggregatorAction::Created(result)),
                )
            }
            AggregatorAction::Created(result) => {
                self.profile.reset_operation(ProfilesOperation::Aggregate);
                self.aggregation_outcome_tasks(result, "aggregator_created")
            }
            AggregatorAction::ReAggregate(template_name) => {
                let runtime = match self.runtime.runtime.clone() {
                    Some(runtime) => ProfileRuntimeAccess::CoreOwner(runtime),
                    None => ProfileRuntimeAccess::Offline,
                };
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let profiles = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        Self::aggregator_application(profiles)
                            .reaggregate(runtime, &template_name)
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    |result| Message::Aggregator(AggregatorAction::Reaggregated(result)),
                )
            }
            AggregatorAction::Reaggregated(result) => {
                self.aggregation_outcome_tasks(result, "aggregator_refreshed")
            }
        }
    }

    /// Copy a saved template into the wizard's own fields (the wizard remains
    /// the only editor of the draft).
    fn apply_aggregator_template(&mut self, draft: &AggregationDraft) {
        self.profile.aggregator_selected_profiles = draft.source_profiles.clone();
        self.profile.aggregator_name_input = draft.target_name.clone();
        self.profile.aggregator_deduplicate = draft.deduplicate;
        self.profile.aggregator_geo_cluster = draft.geo_cluster;
        self.profile.aggregator_generate_groups = draft.generate_groups;
        self.profile.aggregator_remove_emojis = draft.remove_emojis;
        self.profile.aggregator_availability_precheck = draft.availability_precheck;
        self.profile.aggregator_activate_after_create = draft.activate_after_create;
        self.profile.aggregator_renames = AggregationRenameRule::to_text(&draft.rename_rules);
        self.profile.aggregator_custom_groups = draft.custom_groups.clone();
    }

    /// Shared tail of the create/re-aggregate flows: reload the profile list,
    /// refresh templates, and toast the activation truth the outcome carries.
    fn aggregation_outcome_tasks(
        &mut self,
        result: Result<AggregationOutcome, InfiltratorError>,
        key: &str,
    ) -> Task<Message> {
        match result {
            Ok(outcome) => {
                let lang = Lang(&self.shell.lang);
                let state = match outcome.activation {
                    AggregationActivationOutcome::NotRequested => {
                        lang.tr("aggregator_state_saved").into_owned()
                    }
                    AggregationActivationOutcome::AlreadySelectedWithoutRuntime
                    | AggregationActivationOutcome::AlreadySelectedWithRuntime
                    | AggregationActivationOutcome::SelectedWithoutRuntime => {
                        lang.tr("aggregator_state_switched").into_owned()
                    }
                    AggregationActivationOutcome::AlreadySelectedWhileInactive(
                        CoreInactiveLifecycle::Stopped,
                    )
                    | AggregationActivationOutcome::SelectedWhileInactive(
                        CoreInactiveLifecycle::Stopped,
                    )
                    | AggregationActivationOutcome::CurrentProfileUpdatedWhileInactive(
                        CoreInactiveLifecycle::Stopped,
                    ) => lang.tr("aggregator_state_core_stopped").into_owned(),
                    AggregationActivationOutcome::AlreadySelectedWhileInactive(
                        CoreInactiveLifecycle::Failed,
                    )
                    | AggregationActivationOutcome::SelectedWhileInactive(
                        CoreInactiveLifecycle::Failed,
                    )
                    | AggregationActivationOutcome::CurrentProfileUpdatedWhileInactive(
                        CoreInactiveLifecycle::Failed,
                    ) => lang.tr("aggregator_state_core_failed").into_owned(),
                    AggregationActivationOutcome::SelectedAndApplied
                    | AggregationActivationOutcome::CurrentProfileUpdatedAndApplied => {
                        lang.tr("aggregator_state_reloaded").into_owned()
                    }
                };
                let text = interpolate(
                    &lang.tr(key),
                    &[
                        ("name", outcome.profile_name.as_str()),
                        ("state", state.as_str()),
                    ],
                );
                Task::batch(vec![
                    Task::done(Message::LoadProfiles),
                    Task::done(Message::Aggregator(AggregatorAction::LoadTemplates)),
                    Task::done(Message::ShowToast(text, ToastStatus::Success)),
                ])
            }
            Err(error) => {
                self.set_error(&error);
                Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
            }
        }
    }
}
