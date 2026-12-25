//! Profile aggregation: the owner computes the preview. Never derive a
//! merged config here or submit an old preview after editing the wizard.
use super::{action, action_id, operation_failure};
use crate::components::field::styled_input;
use crate::store;
use infiltrator_contract::aggregator::{AggregationDraft, AggregationReport, AggregationTemplate};
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::design_resources::IconSemantic;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::aggregation_preview_projection::{
    AGGREGATION_PREVIEW_LINES, aggregation_counters, aggregation_groups, aggregation_regions,
};
use infiltrator_presentation::profile_preview::redact_profile_preview_bounded;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::Failure;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum OptionKey {
    Dedup,
    Geo,
    Groups,
    Strip,
    Check,
    Activate,
}

impl OptionKey {
    fn field(self, draft: &mut AggregationDraft) -> &mut bool {
        match self {
            Self::Dedup => &mut draft.deduplicate,
            Self::Geo => &mut draft.geo_cluster,
            Self::Groups => &mut draft.generate_groups,
            Self::Strip => &mut draft.remove_emojis,
            Self::Check => &mut draft.availability_precheck,
            Self::Activate => &mut draft.activate_after_create,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Dedup => "aggregator_dedup",
            Self::Geo => "aggregator_geo_cluster",
            Self::Groups => "aggregator_generate_groups",
            Self::Strip => "aggregator_remove_emojis",
            Self::Check => "aggregator_availability_precheck",
            Self::Activate => "aggregator_activate_after_create",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    id: String,
    name: String,
    updated: String,
}

fn sources(snapshot: Option<&SurfaceSnapshot>) -> Vec<Source> {
    snapshot
        .and_then(|s| s.pages.profiles.data.as_ref())
        .map(|page| {
            page.profiles
                .iter()
                .map(|p| Source {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    updated: p.updated_at.clone(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn initial(catalog: &[Source]) -> AggregationDraft {
    AggregationDraft {
        source_profiles: catalog.iter().map(|p| p.id.clone()).collect(),
        deduplicate: true,
        deduplicate_names: true,
        geo_cluster: true,
        generate_groups: true,
        availability_precheck: true,
        ..Default::default()
    }
}

fn request(draft: &AggregationDraft, catalog: &[Source]) -> Option<AggregationDraft> {
    let target = draft.target_name.trim();
    if target.is_empty()
        || !draft.is_previewable()
        || catalog.iter().any(|p| p.name == target || p.id == target)
        || draft
            .source_profiles
            .iter()
            .any(|id| !catalog.iter().any(|p| p.id == *id))
    {
        return None;
    }
    Some(AggregationDraft {
        target_name: target.to_owned(),
        ..draft.clone()
    })
}

fn can_create(report: &AggregationReport, draft: &AggregationDraft) -> bool {
    &report.draft == draft
        && report.total_nodes > 0
        && report.missing_sources.is_empty()
        && report.source_count > 0
        && !report.yaml.is_empty()
}

fn preview(report: &AggregationReport, locale: &str) -> String {
    let lang = Lang(locale);
    [
        aggregation_counters(Some(report), &lang),
        aggregation_regions(Some(report), &lang),
        aggregation_groups(Some(report), &lang),
        redact_profile_preview_bounded(report.yaml.as_str(), AGGREGATION_PREVIEW_LINES),
    ]
    .join("\n")
}

fn toggle(
    active: impl Fn() -> bool + Copy + 'static,
    label: impl Fn() -> String + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .selected(active)
        .on_press(press)
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || {
            if active() {
                theme().primary
            } else {
                theme().sidebar_accent
            }
        })
        .child(
            text(move || format!("{} {}", if active() { "✓" } else { "○" }, label())).text_color(
                move || {
                    if active() {
                        theme().primary_foreground
                    } else {
                        theme().foreground
                    }
                },
            ),
        )
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Editing,
    Busy,
    Failed(Failure),
    Previewed {
        draft: AggregationDraft,
        sources: Vec<Source>,
    },
}

fn observed<'a>(
    snapshot: Option<&'a SurfaceSnapshot>,
    state: &State,
    draft: &AggregationDraft,
    catalog: &[Source],
) -> Option<&'a AggregationReport> {
    let State::Previewed {
        draft: expected,
        sources,
    } = state
    else {
        return None;
    };
    if expected != draft || sources != catalog {
        return None;
    }
    snapshot?
        .pages
        .profiles
        .data
        .as_ref()?
        .aggregation
        .as_ref()
        .filter(|report| &report.draft == draft)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Preview,
    Create,
}

pub(super) fn wizard(open: Signal<bool>) -> impl IntoElement {
    let catalog = computed(move || store::read(sources));
    let draft = signal(initial(&catalog.get()));
    let state = signal(State::Editing);
    let template_name = signal(String::new());
    let templates_available = computed(|| {
        store::read(|snapshot| {
            snapshot
                .and_then(|snapshot| snapshot.pages.profiles.data.as_ref())
                .map(|page| page.aggregation_templates_available)
                .unwrap_or(false)
        })
    });
    let request = computed(move || request(&draft.get(), &catalog.get()));
    let approved = computed(move || {
        let locale = store::locale();
        let valid = request.get()?;
        let catalog = catalog.get();
        let state = state.get();
        store::read(|snapshot| {
            let report = observed(snapshot, &state, &valid, &catalog)?;
            Some((preview(report, &locale), can_create(report, &valid)))
        })
    });
    // Preview buttons unmount while busy; their task belongs to the wizard.
    let wizard = Owner::current();
    let submit = move |operation: Operation| {
        let Some(draft) = request.get() else {
            return;
        };
        if state.get() == State::Busy
            || (operation == Operation::Create
                && !approved.with(|a| a.as_ref().is_some_and(|a| a.1)))
        {
            return;
        }
        let sources = catalog.get();
        let intent = match operation {
            Operation::Create => CommandIntent::CreateAggregatedProfile {
                draft: draft.clone(),
            },
            Operation::Preview => CommandIntent::PreviewProfileAggregation {
                draft: draft.clone(),
            },
        };
        state.set(State::Busy);
        let command = store::dispatch(intent);
        wizard.run(|| {
            spawn(async move {
                let result = command.await;
                if state.try_get().is_none() {
                    return;
                }
                match result {
                    Ok(CommandResult::Completed { .. } | CommandResult::Produced { .. }) => {
                        match operation {
                            Operation::Create => open.set(false),
                            Operation::Preview => state.set(State::Previewed { draft, sources }),
                        }
                    }
                    Ok(_) => state.set(State::Editing),
                    Err(error) => state.set(State::Failed(error.into())),
                }
            })
        });
    };
    let mut options = view().flex_row().flex_wrap().gap_2();
    for option in [
        OptionKey::Dedup,
        OptionKey::Geo,
        OptionKey::Groups,
        OptionKey::Strip,
        OptionKey::Check,
        OptionKey::Activate,
    ] {
        options = options.child(toggle(
            move || *option.field(&mut draft.get()),
            move || store::tr(option.label()),
            move || {
                if state.get() != State::Busy {
                    draft.update(|draft| {
                        let value = option.field(draft);
                        *value = !*value;
                        if option == OptionKey::Dedup {
                            draft.deduplicate_names = draft.deduplicate;
                        }
                    });
                    state.set(State::Editing);
                }
            },
        ));
    }
    view()
        .test_id("profiles-aggregator-wizard")
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .child(text(move || store::tr("aggregator_desc")).text_color(move || theme().foreground))
        .child(
            styled_input()
                .test_id("aggregation-target")
                .value(move || draft.get().target_name)
                .placeholder(move || store::tr("aggregator_name_placeholder"))
                .disabled(move || state.get() == State::Busy)
                .on_change(move |value: &str| {
                    draft.update(|draft| draft.target_name = value.to_owned());
                    state.set(State::Editing);
                })
                .px_3()
                .py_2(),
        )
        .child(view().flex_row().flex_wrap().gap_2().child(each(
            move || catalog.get(),
            |row: &Source| row.id.clone(),
            move |row, _| {
                toggle(
                    move || draft.with(|d| d.source_profiles.contains(&row.get().id)),
                    move || row.get().name,
                    move || {
                        if state.get() == State::Busy {
                            return;
                        }
                        let id = row.get().id;
                        draft.update(|d| {
                            if d.source_profiles.contains(&id) {
                                d.source_profiles.retain(|source| source != &id);
                            } else {
                                d.source_profiles.push(id);
                            }
                        });
                        state.set(State::Editing);
                    },
                )
            },
        )))
        .child(options)
        .child(
            text(move || {
                approved.with(|a| {
                    a.as_ref()
                        .map(|a| a.0.clone())
                        .unwrap_or_else(|| store::tr("aggregator_preview_hint"))
                })
            })
            .test_id("aggregation-preview")
            .text_color(move || theme().muted_foreground),
        )
        .child(
            when(
                move || matches!(state.get(), State::Failed(_)),
                move || {
                    text(move || {
                        state.with(|s| match s {
                            State::Failed(f) => operation_failure(f),
                            _ => String::new(),
                        })
                    })
                    .test_id("aggregation-error")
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
                    when(
                        move || request.with(Option::is_some) && state.get() != State::Busy,
                        move || {
                            action_id(
                                IconSemantic::Search,
                                "aggregation-preview-run",
                                "aggregator_btn_preview",
                                move || submit(Operation::Preview),
                            )
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || approved.with(|a| a.as_ref().is_some_and(|a| a.1)),
                        move || {
                            action(IconSemantic::Check, "aggregator_btn_save", move || {
                                submit(Operation::Create)
                            })
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || templates_available.get() && request.with(Option::is_some),
                        move || {
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    styled_input()
                                        .test_id("aggregation-template-name")
                                        .value(move || template_name.get())
                                        .placeholder(move || {
                                            store::tr("aggregator_template_name_ph")
                                        })
                                        .on_change(move |value: &str| {
                                            template_name.set(value.to_owned())
                                        })
                                        .px_3()
                                        .py_2(),
                                )
                                .child(
                                    button()
                                        .test_id("aggregation-template-save")
                                        .disabled(move || {
                                            state.get() == State::Busy
                                                || template_name.with(|name| name.trim().is_empty())
                                        })
                                        .on_press(move || {
                                            save_template(request.get(), template_name.get());
                                        })
                                        .px_3()
                                        .py_2()
                                        .rounded(|| theme().radius)
                                        .bg(|| theme().sidebar_accent)
                                        .child(
                                            text(|| store::tr("aggregator_template_save"))
                                                .text_color(|| theme().foreground),
                                        ),
                                )
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || state.get() != State::Busy,
                        move || action(IconSemantic::Close, "btn_cancel", move || open.set(false)),
                    )
                    .otherwise(view),
                ),
        )
}

fn save_template(draft: Option<AggregationDraft>, name: String) {
    let name = name.trim().to_owned();
    let Some(draft) = draft.filter(|_| !name.is_empty()) else {
        return;
    };
    let intent = CommandIntent::SaveAggregationTemplate { name, draft };
    spawn(async move {
        let _ = store::dispatch(intent).await;
    });
}

/// The owner's saved aggregation templates: each row's name comes from the
/// published catalog, and re-aggregation is submitted only from that name.
pub(super) fn templates() -> impl IntoElement {
    let page = computed(|| {
        store::read(|snapshot| snapshot.and_then(|snapshot| snapshot.pages.profiles.data.clone()))
    });
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .child(
            text(|| store::tr("aggregator_template_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            when(
                move || {
                    page.with(|page| {
                        page.as_ref()
                            .is_some_and(|page| page.aggregation_templates_available)
                    })
                },
                move || {
                    let rows = computed(move || {
                        page.with(|page| {
                            page.as_ref()
                                .map(|page| page.aggregation_templates.clone())
                                .unwrap_or_default()
                        })
                    });
                    when(
                        move || rows.with(Vec::is_empty),
                        || {
                            text(|| store::tr("aggregator_template_empty"))
                                .text_color(|| theme().muted_foreground)
                        },
                    )
                    .otherwise(move || {
                        view().flex_col().gap_2().child(each(
                            move || rows.get(),
                            |row: &AggregationTemplate| row.name.clone(),
                            move |row, _| {
                                let name = row.with(|row| row.name.clone());
                                let updated = row.with(|row| row.updated_at.clone());
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(text(name.clone()).text_color(|| theme().foreground))
                                    .child(text(updated).text_color(|| theme().muted_foreground))
                                    .child(
                                        button()
                                            .test_id(&format!(
                                                "aggregation-template-reaggregate-{name}"
                                            ))
                                            .on_press({
                                                let name = name.clone();
                                                move || {
                                                    dispatch_template(
                                                        CommandIntent::ReAggregateProfile {
                                                            template_name: name.clone(),
                                                        },
                                                    );
                                                }
                                            })
                                            .px_3()
                                            .py_1()
                                            .rounded(|| theme().radius)
                                            .bg(|| theme().sidebar_accent)
                                            .child(
                                                text(|| {
                                                    store::tr("aggregator_template_reaggregate")
                                                })
                                                .text_color(|| theme().foreground),
                                            ),
                                    )
                                    .child(
                                        button()
                                            .test_id(&format!("aggregation-template-delete-{name}"))
                                            .on_press({
                                                let name = name.clone();
                                                move || {
                                                    dispatch_template(
                                                        CommandIntent::DeleteAggregationTemplate {
                                                            name: name.clone(),
                                                        },
                                                    );
                                                }
                                            })
                                            .px_3()
                                            .py_1()
                                            .rounded(|| theme().radius)
                                            .bg(|| theme().sidebar_accent)
                                            .child(
                                                text(|| store::tr("aggregator_template_delete"))
                                                    .text_color(|| theme().foreground),
                                            ),
                                    )
                            },
                        ))
                    })
                },
            )
            .otherwise(|| {
                text(|| store::tr("shell_readout_unknown")).text_color(|| theme().muted_foreground)
            }),
        )
}

fn dispatch_template(intent: CommandIntent) {
    spawn(async move {
        let _ = store::dispatch(intent).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::aggregator::AggregationDocument;

    #[test]
    fn creation_needs_an_exact_nonempty_complete_report_and_a_new_name() {
        let catalog = vec![Source {
            id: "id-A".into(),
            name: "Alpha".into(),
            updated: "v1".into(),
        }];
        let mut draft = initial(&catalog);
        assert!(request(&draft, &catalog).is_none());
        draft.target_name = "Alpha".into();
        assert!(request(&draft, &catalog).is_none());
        draft.target_name = "Merged".into();
        assert!(request(&draft, &[]).is_none());
        let expected = request(&draft, &catalog).unwrap();
        assert_eq!(expected.source_profiles, ["id-A"]);
        assert!(!expected.activate_after_create);
        let mut report = AggregationReport {
            draft: expected.clone(),
            total_nodes: 1,
            source_count: 1,
            yaml: AggregationDocument::mihomo_yaml("password: must-not-be-shown\n"),
            ..Default::default()
        };
        assert!(can_create(&report, &expected));
        assert!(!preview(&report, "zh-CN").contains("must-not-be-shown"));
        draft.geo_cluster = !draft.geo_cluster;
        assert!(!can_create(&report, &draft));
        report.missing_sources.push("id-A".into());
        assert!(!can_create(&report, &expected));
    }
}
