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
use infiltrator_contract::surface_snapshot::{AppSnapshot, SurfaceSnapshot};
use infiltrator_contract::uwp::{UwpLoopbackAvailability, UwpPackageSnapshot};
use infiltrator_presentation::app_routing_page_model::AppRoutingPageModel;
use infiltrator_presentation::routing_projection::{mode_key, routing_summary, rule_key};
use infiltrator_presentation::routing_projection::{uwp_state_key, uwp_summary};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::components::field::styled_input;
use crate::store;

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
    let rows = computed(move || store::read(|s| rows_for(s, &query.get(), systems.get())));
    let current_mode = computed(move || {
        store::read(|s| {
            s.and_then(|snapshot| snapshot.pages.app_routing.data.as_ref())
                .map(|data| data.mode)
        })
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_app_routing"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .child(
                        text(move || {
                            let locale = store::locale();
                            store::read(|s| summary_line(&locale, s))
                        })
                        .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        when(
                            move || current_mode.get().is_some(),
                            move || {
                                view()
                                    .flex_col()
                                    .gap_2()
                                    .child(mode_switcher(current_mode))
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
                                        move |row, _| app_row(row),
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
fn mode_switcher(current_mode: Memo<Option<AppRoutingMode>>) -> impl IntoElement {
    let mut switcher = view().flex_row().flex_wrap().gap_2();
    for mode in MODES {
        let intent = mode_intent(mode);
        switcher = switcher.child(
            button()
                .selected(move || current_mode.get() == Some(mode))
                .on_press(move || dispatch_intent(intent.clone()))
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

/// One app row: name/process plus the three rule choices with the
/// observed rule selected.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    app_id: String,
    label: String,
    rule: AppRoutingRule,
}

impl Row {
    fn key(&self) -> String {
        format!("app:{}", self.app_id)
    }
}

fn app_row(row: ReadSignal<Row>) -> impl IntoElement {
    let mut choices = view().flex_row().gap_2();
    for candidate in RULES {
        choices = choices.child(
            button()
                .selected(move || row.with(|r| r.rule == candidate))
                .on_press(move || dispatch_intent(set_rule_intent(&row.get().app_id, candidate)))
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
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(text(move || row.get().label).text_color(move || theme().foreground))
        .child(choices)
        .child(
            when(
                move || store::read(permits_selection),
                move || {
                    button()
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
fn mode_intent(mode: AppRoutingMode) -> CommandIntent {
    CommandIntent::SetAppRoutingMode { mode }
}

/// The typed rule intent for one app-row press, carrying the
/// snapshot's own app id.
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
            PageStatus::Failed { failure } => {
                format!(
                    "{}: {}",
                    lang.text("shell_readout_unknown"),
                    failure.message
                )
            }
            _ => routing_summary(None, 0, &lang),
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
                        button()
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
    let label = if app.process_name.trim().is_empty() || app.process_name == app.name {
        app.name.clone()
    } else {
        format!("{} · {}", app.name, app.process_name)
    };
    Row {
        app_id: app.id.clone(),
        label,
        rule: app.rule,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::AppRoutingPageSnapshot;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.app_routing = PageData {
            status: PageStatus::Ready,
            data: Some(AppRoutingPageSnapshot {
                mode: AppRoutingMode::ProxySelected,
                include_system: false,
                apps: vec![
                    AppSnapshot {
                        id: "app-chrome".to_owned(),
                        name: "Chrome".to_owned(),
                        process_name: "chrome.exe".to_owned(),
                        rule: AppRoutingRule::Proxy,
                        is_system: false,
                    },
                    AppSnapshot {
                        id: "app-term".to_owned(),
                        name: "Terminal".to_owned(),
                        process_name: "Terminal".to_owned(),
                        rule: AppRoutingRule::Direct,
                        is_system: false,
                    },
                ],
                uwp_loopback: Default::default(),
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_ids_labels_and_rules() {
        let snapshot = fixture_snapshot();
        let rows = rows_for(Some(&snapshot), "", SystemRows::HostDefault);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].app_id, "app-chrome");
        assert_eq!(rows[0].label, "Chrome · chrome.exe");
        assert_eq!(rows[0].rule, AppRoutingRule::Proxy);
        // Process repeats the display name: shown once, not duplicated.
        assert_eq!(rows[1].label, "Terminal");
        assert_eq!(rows[1].rule, AppRoutingRule::Direct);
        let line = summary_line("zh-CN", Some(&snapshot));
        assert!(line.contains('2'), "{line}");
    }

    #[test]
    fn intents_carry_mode_and_snapshot_app_id() {
        assert_eq!(
            mode_intent(AppRoutingMode::BypassSelected),
            CommandIntent::SetAppRoutingMode {
                mode: AppRoutingMode::BypassSelected
            }
        );
        assert_eq!(
            set_rule_intent("app-chrome", AppRoutingRule::Block),
            CommandIntent::SetAppRule {
                app_id: "app-chrome".to_owned(),
                rule: AppRoutingRule::Block
            }
        );
    }

    #[test]
    fn selection_and_filter_use_owner_ids_without_guessing_membership_from_rules() {
        let mut snapshot = fixture_snapshot();
        snapshot.pages.app_routing.data.as_mut().unwrap().apps[0].is_system = true;
        assert!(rows_for(Some(&snapshot), "Chrome", SystemRows::HostDefault).is_empty());
        assert_eq!(
            rows_for(Some(&snapshot), "EXE", SystemRows::Show)[0].app_id,
            "app-chrome"
        );
        assert_eq!(
            rows_for(Some(&snapshot), "app-term", SystemRows::Hide).len(),
            1
        );
        let selection = AppRoutingPackageSelection::Selected;
        assert_eq!(
            package_intent(Some(&snapshot), " com.example ", selection),
            Some(CommandIntent::SetAppRoutingPackageSelection {
                app_id: "com.example".into(),
                selection
            })
        );
        assert!(package_intent(Some(&snapshot), "  ", selection).is_none());
        snapshot.pages.app_routing.data.as_mut().unwrap().mode = AppRoutingMode::ProxyAll;
        assert!(package_intent(Some(&snapshot), "com.example", selection).is_none());
    }

    #[test]
    fn exemptions_require_the_exact_observed_package_and_host_support() {
        use infiltrator_contract::uwp::UwpLoopbackSnapshot;
        let mut snapshot = fixture_snapshot();
        let package = UwpPackageSnapshot {
            sid: "SID-1".into(),
            display_name: "Example".into(),
            package_family_name: "org.example".into(),
            loopback_exempt: false,
        };
        assert_eq!(exemption(Some(&snapshot), &package), None);
        snapshot
            .pages
            .app_routing
            .data
            .as_mut()
            .unwrap()
            .uwp_loopback = UwpLoopbackSnapshot::supported(7, vec![package.clone()]);
        assert_eq!(packages(Some(&snapshot), "ORG."), vec![package.clone()]);
        assert_eq!(
            exemption(Some(&snapshot), &package),
            Some(CommandIntent::SetUwpAppExemption {
                sid: "SID-1".into(),
                exempt: true
            })
        );
        let stale = UwpPackageSnapshot {
            loopback_exempt: true,
            ..package
        };
        assert_eq!(exemption(Some(&snapshot), &stale), None);
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for(None, "", SystemRows::HostDefault).is_empty());
        let line = summary_line("zh-CN", None);
        assert!(!line.is_empty());
    }
}
