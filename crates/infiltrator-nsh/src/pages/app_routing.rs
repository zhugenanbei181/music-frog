//! The App Routing page: the owner's routing mode and per-app rules
//! from the app-routing snapshot. Mode and rule presses dispatch the
//! typed `SetAppRoutingMode` / `SetAppRule` intents carrying the
//! snapshot's own app ids; the page holds no second copy of either.
//! Search and Windows package controls consume the shared page model.
//! Package membership is not a published boolean, so only explicit
//! select/remove commands are offered, never a guessed check mark.

use infiltrator_contract::app_routing::{
    AppRoutingMode, AppRoutingPackageSelection, AppRoutingRule,
};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::surface_snapshot::{AppSnapshot, SurfaceSnapshot};
use infiltrator_contract::uwp::{UwpLoopbackAvailability, UwpPackageSnapshot};
use infiltrator_presentation::app_routing_page_model::AppRoutingPageModel;
use infiltrator_presentation::routing_projection::{mode_key, routing_summary, rule_key};
use infiltrator_presentation::routing_projection::{uwp_state_key, uwp_summary};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::components::field::styled_input;
use crate::components::ui;
use crate::store;

#[path = "app_routing_policy.rs"]
mod policy;
use policy::{PolicyState, policy_available};

const MODES: [AppRoutingMode; 3] = [
    AppRoutingMode::ProxyAll,
    AppRoutingMode::ProxySelected,
    AppRoutingMode::BypassSelected,
];

const RULES: [AppRoutingRule; 3] = [
    AppRoutingRule::Proxy,
    AppRoutingRule::Direct,
    AppRoutingRule::Block,
];

pub(crate) fn app_routing() -> NavPage {
    let heading = store::tr("nav_app_routing");
    let query = signal(String::new());
    let systems = signal(SystemRows::HostDefault);
    let state = signal(PolicyState::default());
    let supported = computed(move || store::read(policy_available));
    let rows = computed(move || store::read(|s| rows_for(s, &query.get(), systems.get())));
    let current_mode = computed(move || {
        store::read(|s| {
            s.and_then(|snapshot| snapshot.pages.app_routing.data.as_ref())
                .map(|data| data.mode)
        })
    });
    nav_page().title(heading.clone()).child(
        scroll().flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p_4()
                .child(
                    ui::surface_card().p_4().child(
                        view()
                            .flex_col()
                            .gap_2()
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        view().flex_1().child(
                                            text(move || {
                                                let locale = store::locale();
                                                store::read(|s| summary_line(&locale, s))
                                            })
                                            .test_id("routing-summary")
                                            .text_color(move || theme().muted_foreground),
                                        ),
                                    )
                                    .child(
                                        button()
                                            .test_id("routing-refresh")
                                            .disabled(move || state.with(PolicyState::is_pending))
                                            .on_press(move || policy::refresh(state))
                                            .px_3()
                                            .py_1()
                                            .rounded(move || theme().radius)
                                            .bg(move || theme().sidebar_accent)
                                            .child(
                                                text(|| store::tr("refresh"))
                                                    .text_color(move || theme().foreground),
                                            ),
                                    ),
                            )
                            .child(
                                text(move || {
                                    let locale = store::locale();
                                    let snapshot = store::snapshot();
                                    state.with(|state| {
                                        policy::feedback_line(&locale, snapshot.as_ref(), state)
                                    })
                                })
                                .test_id("routing-feedback")
                                .text_color(move || theme().muted_foreground),
                            ),
                    ),
                )
                .child(
                    when(
                        move || current_mode.get().is_some(),
                        move || {
                            view()
                                .flex_col()
                                .gap_2()
                                .child(mode_switcher(current_mode, state, supported))
                                .child(search_controls(query, systems))
                                .child(
                                    when(
                                        move || {
                                            matches!(
                                                current_mode.get(),
                                                Some(
                                                    AppRoutingMode::ProxySelected
                                                        | AppRoutingMode::BypassSelected
                                                )
                                            )
                                        },
                                        package_controls,
                                    )
                                    .otherwise(view),
                                )
                                .child(policy::draft_bar(state))
                                .child(
                                    when(
                                        move || rows.with(Vec::is_empty),
                                        move || {
                                            text(move || store::tr("app_routing_empty"))
                                                .text_color(move || theme().muted_foreground)
                                        },
                                    )
                                    .otherwise(view),
                                )
                                .child(each(
                                    move || rows.get(),
                                    |row: &Row| row.key(),
                                    move |row, _| app_row(row, state, supported),
                                ))
                                .child(uwp_controls())
                        },
                    )
                    .otherwise(view),
                ),
        ),
    )
}

/// The three mode choices; the observed mode is selected, a press
/// dispatches exactly that mode.
fn mode_switcher(
    current_mode: Memo<Option<AppRoutingMode>>,
    state: Signal<PolicyState>,
    supported: Memo<bool>,
) -> impl IntoElement {
    let mut switcher = view().flex_row().flex_wrap().gap_2();
    for mode in MODES {
        let test_id = mode_test_id(mode);
        switcher = switcher.child(
            button()
                .test_id(test_id)
                .selected(move || current_mode.get() == Some(mode))
                .disabled(move || !supported.get() || state.with(PolicyState::is_pending))
                .on_press(move || policy::set_mode(state, mode))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || {
                    if current_mode.get() == Some(mode) {
                        theme().primary
                    } else {
                        theme().sidebar_accent
                    }
                })
                .child(
                    text(move || store::tr(mode_key(mode.into()))).text_color(move || {
                        if current_mode.get() == Some(mode) {
                            theme().primary_foreground
                        } else {
                            theme().foreground
                        }
                    }),
                ),
        );
    }
    switcher
}

fn mode_test_id(mode: AppRoutingMode) -> &'static str {
    match mode {
        AppRoutingMode::ProxyAll => "routing-mode-all",
        AppRoutingMode::ProxySelected => "routing-mode-proxy",
        AppRoutingMode::BypassSelected => "routing-mode-bypass",
    }
}

fn rule_slug(rule: AppRoutingRule) -> &'static str {
    match rule {
        AppRoutingRule::Proxy => "proxy",
        AppRoutingRule::Direct => "direct",
        AppRoutingRule::Block => "block",
    }
}

/// One app row: its name (and process, when distinct) plus the three rule
/// choices with the observed rule selected.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    app_id: String,
    name: String,
    process: Option<String>,
    rule: AppRoutingRule,
}

impl Row {
    fn key(&self) -> String {
        // The key carries the row's own rendered facts: an app whose
        // name, process or observed rule changed must be remade, or the
        // list keeps the values it first rendered.
        format!(
            "app:{}:{}:{}:{:?}",
            self.app_id,
            self.name,
            self.process.as_deref().unwrap_or_default(),
            self.rule
        )
    }
}

fn app_row(
    row: ReadSignal<Row>,
    state: Signal<PolicyState>,
    supported: Memo<bool>,
) -> impl IntoElement {
    let app_id = row.get_untracked().app_id;
    let mut choices = view().flex_row().gap_2();
    for candidate in RULES {
        let test_id = format!("routing-rule-{app_id}-{}", rule_slug(candidate));
        choices = choices.child(
            button()
                .test_id(&test_id)
                .selected(move || row.with(|r| r.rule == candidate))
                .disabled(move || !supported.get() || state.with(PolicyState::is_pending))
                .on_press(move || {
                    let current = row.get();
                    state.update(|model| {
                        model.stage_rule(&current.app_id, &current.name, candidate);
                    });
                })
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || {
                    if row.get().rule == candidate {
                        theme().primary
                    } else {
                        theme().sidebar_accent
                    }
                })
                .child(
                    text(move || store::tr(rule_key(candidate.into()))).text_color(move || {
                        if row.get().rule == candidate {
                            theme().primary_foreground
                        } else {
                            theme().foreground
                        }
                    }),
                ),
        );
    }
    ui::row_card()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(
            view()
                .flex_col()
                .gap(px(1.0))
                .child(text(move || row.get().name).text_color(move || theme().foreground))
                .child(when(
                    move || row.with(|row| row.process.is_some()),
                    move || {
                        text(move || row.with(|row| row.process.clone().unwrap_or_default()))
                            .text_size(ui::role_size(TextRole::Micro))
                            .text_color(move || theme().muted_foreground)
                    },
                )),
        )
        .child(choices)
        .child(
            when(
                move || store::read(permits_selection),
                move || {
                    button()
                        .test_id(&format!("routing-remove-{app_id}"))
                        .disabled(move || !supported.get() || state.with(PolicyState::is_pending))
                        .px_2()
                        .py_2()
                        .on_press(move || {
                            if let Some(intent) = store::read(|s| {
                                package_intent(
                                    s,
                                    &row.get().app_id,
                                    AppRoutingPackageSelection::Unselected,
                                )
                            }) {
                                dispatch_intent(intent);
                            }
                        })
                        .child(
                            text(move || store::tr("rule_draft_removed"))
                                .text_color(move || theme().destructive),
                        )
                },
            )
            .otherwise(view),
        )
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        let _ = store::dispatch(intent).await;
    });
}

/// The typed mode intent for one switcher press.
#[cfg(test)]
fn mode_intent(mode: AppRoutingMode) -> CommandIntent {
    CommandIntent::SetAppRoutingMode { mode }
}

/// The typed rule intent for one app-row press, carrying the
/// snapshot's own app id.
#[cfg(test)]
fn set_rule_intent(app_id: &str, rule: AppRoutingRule) -> CommandIntent {
    CommandIntent::SetAppRule {
        app_id: app_id.to_owned(),
        rule,
    }
}

/// Summary through the shared routing projection; no snapshot means
/// no observed mode and no count claim.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return routing_summary(None, 0, &lang);
    };
    let page = &snapshot.pages.app_routing;
    let Some(data) = page.data.as_ref() else {
        return match &page.status {
            PageStatus::Failed { failure } => interpolate(
                lang.text("surface_read_failed").as_ref(),
                &[("message", failure.message.as_str())],
            ),
            PageStatus::Unavailable { failure } => interpolate(
                lang.text("surface_host_unavailable").as_ref(),
                &[("message", failure.message.as_str())],
            ),
            PageStatus::Loading => lang.text("surface_loading").into_owned(),
            PageStatus::Ready | PageStatus::Empty => routing_summary(None, 0, &lang),
        };
    };
    routing_summary(Some(data.mode.into()), data.apps.len(), &lang)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SystemRows {
    HostDefault,
    Show,
    Hide,
}

impl SystemRows {
    fn visible(self, model: &AppRoutingPageModel) -> bool {
        match self {
            Self::HostDefault => model.include_system() == Some(true),
            Self::Show => true,
            Self::Hide => false,
        }
    }
}

fn model(snapshot: Option<&SurfaceSnapshot>) -> AppRoutingPageModel {
    let mut model = AppRoutingPageModel::default();
    if let Some(page) = snapshot.and_then(|s| s.pages.app_routing.data.as_ref()) {
        model.observe_page(page.clone());
    }
    model
}

fn rows_for(snapshot: Option<&SurfaceSnapshot>, filter: &str, systems: SystemRows) -> Vec<Row> {
    let mut page = model(snapshot);
    page.edit_app_filter(filter);
    page.visible_apps()
        .into_iter()
        .filter(|app| !app.is_system || systems.visible(&page))
        .map(row_for)
        .collect()
}

fn search_controls(query: Signal<String>, systems: Signal<SystemRows>) -> impl IntoElement {
    let shown = computed(move || systems.get().visible(&store::read(model)));
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            styled_input()
                .test_id("routing-search")
                .flex_1()
                .placeholder(move || store::tr("app_routing_search"))
                .value(move || query.get())
                .on_change(move |s: &str| query.set(s.to_owned()))
                .px_3()
                .py_2(),
        )
        .child(
            button()
                .selected(move || shown.get())
                .on_press(move || {
                    systems.set(if shown.get() {
                        SystemRows::Hide
                    } else {
                        SystemRows::Show
                    })
                })
                .px_3()
                .py_2()
                .rounded(move || theme().radius)
                .bg(move || {
                    if shown.get() {
                        theme().primary
                    } else {
                        theme().muted
                    }
                })
                .child(
                    text(move || store::tr("app_routing_include_system")).text_color(move || {
                        if shown.get() {
                            theme().primary_foreground
                        } else {
                            theme().foreground
                        }
                    }),
                ),
        )
}

fn permits_selection(snapshot: Option<&SurfaceSnapshot>) -> bool {
    snapshot
        .and_then(|s| s.pages.app_routing.data.as_ref())
        .is_some_and(|page| {
            matches!(
                page.mode,
                AppRoutingMode::ProxySelected | AppRoutingMode::BypassSelected
            )
        })
}

fn package_intent(
    snapshot: Option<&SurfaceSnapshot>,
    package: &str,
    selection: AppRoutingPackageSelection,
) -> Option<CommandIntent> {
    let id = package.trim();
    (permits_selection(snapshot) && !id.is_empty()).then(|| {
        CommandIntent::SetAppRoutingPackageSelection {
            app_id: id.to_owned(),
            selection,
        }
    })
}

fn package_controls() -> impl IntoElement {
    let name = signal(String::new());
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            styled_input()
                .test_id("routing-package")
                .flex_1()
                .placeholder(move || store::tr("rule_trace_field_package_name"))
                .value(move || name.get())
                .on_change(move |s: &str| name.set(s.to_owned()))
                .px_3()
                .py_2(),
        )
        .child(
            button()
                .px_3()
                .py_2()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .disabled(move || name.get().trim().is_empty())
                .on_press(move || {
                    if let Some(intent) = store::read(|s| {
                        package_intent(s, &name.get(), AppRoutingPackageSelection::Selected)
                    }) {
                        dispatch_intent(intent);
                    }
                })
                .child(
                    text(move || store::tr("app_routing_add_action"))
                        .text_color(move || theme().foreground),
                ),
        )
}

fn packages(snapshot: Option<&SurfaceSnapshot>, query: &str) -> Vec<UwpPackageSnapshot> {
    let mut page = model(snapshot);
    if !matches!(page.uwp_availability(), UwpLoopbackAvailability::Supported) {
        return vec![];
    }
    page.edit_uwp_filter(query);
    page.visible_uwp_packages().into_iter().cloned().collect()
}

fn exemption(
    snapshot: Option<&SurfaceSnapshot>,
    observed: &UwpPackageSnapshot,
) -> Option<CommandIntent> {
    let page = model(snapshot);
    (matches!(page.uwp_availability(), UwpLoopbackAvailability::Supported)
        && page.uwp_packages().contains(observed))
    .then(|| page.set_exemption_intent(&observed.sid, !observed.loopback_exempt))
}

fn uwp_controls() -> impl IntoElement {
    let query = signal(String::new());
    when(
        move || {
            !matches!(
                store::read(model).uwp_availability(),
                UwpLoopbackAvailability::Unsupported { .. }
            )
        },
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || store::tr("uwp_title"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        let page = store::read(model);
                        uwp_summary(
                            page.uwp_availability(),
                            page.uwp_packages().iter().map(|pkg| pkg.loopback_exempt),
                            &Lang(&store::locale()),
                        )
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    button()
                        .test_id("uwp-scan")
                        .px_3()
                        .py_2()
                        .on_press(move || dispatch_intent(store::read(model).scan_intent()))
                        .child(
                            text(move || store::tr("uwp_btn_scan"))
                                .text_color(move || theme().foreground),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            button()
                                .test_id("uwp-exempt-all")
                                .px_3()
                                .py_2()
                                .on_press(move || {
                                    dispatch_intent(
                                        store::read(model).set_all_exemptions_intent(true),
                                    )
                                })
                                .child(
                                    text(move || store::tr("uwp_btn_exempt_all"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            button()
                                .test_id("uwp-clear-all")
                                .px_3()
                                .py_2()
                                .on_press(move || {
                                    dispatch_intent(
                                        store::read(model).set_all_exemptions_intent(false),
                                    )
                                })
                                .child(
                                    text(move || store::tr("uwp_btn_clear_all"))
                                        .text_color(move || theme().foreground),
                                ),
                        ),
                )
                .child(
                    styled_input()
                        .test_id("uwp-search")
                        .placeholder(move || store::tr("uwp_search"))
                        .value(move || query.get())
                        .on_change(move |s: &str| query.set(s.to_owned()))
                        .px_3()
                        .py_2(),
                )
                .child(each(
                    move || store::read(|s| packages(s, &query.get())),
                    |pkg: &UwpPackageSnapshot| pkg.sid.clone(),
                    |row, _| {
                        let sid = row.get_untracked().sid;
                        button()
                            .test_id(&format!("uwp-package-{sid}"))
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .selected(move || row.get().loopback_exempt)
                            .on_press(move || {
                                if let Some(intent) = store::read(|s| exemption(s, &row.get())) {
                                    dispatch_intent(intent);
                                }
                            })
                            .child(
                                text(move || row.get().display_name)
                                    .text_color(move || theme().foreground),
                            )
                            .child(
                                text(move || row.get().package_family_name)
                                    .text_color(move || theme().muted_foreground),
                            )
                            .child(
                                text(move || store::tr(uwp_state_key(row.get().loopback_exempt)))
                                    .text_color(move || theme().foreground),
                            )
                    },
                ))
        },
    )
    .otherwise(view)
}

fn row_for(app: &AppSnapshot) -> Row {
    let process = (!app.process_name.trim().is_empty() && app.process_name != app.name)
        .then(|| app.process_name.clone());
    Row {
        app_id: app.id.clone(),
        name: app.name.clone(),
        process,
        rule: app.rule,
    }
}

#[cfg(test)]
#[path = "app_routing_tests.rs"]
mod tests;
