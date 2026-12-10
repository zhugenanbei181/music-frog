//! The App Routing page: the owner's routing mode and per-app rules
//! from the app-routing snapshot. Mode and rule presses dispatch the
//! typed `SetAppRoutingMode` / `SetAppRule` intents carrying the
//! snapshot's own app ids; the page holds no second copy of either.
//! Process refresh and search are not wired yet.

use infiltrator_contract::app_routing::{AppRoutingMode, AppRoutingRule};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::surface_snapshot::{AppSnapshot, SurfaceSnapshot};
use infiltrator_presentation::routing_projection::{mode_key, routing_summary, rule_key};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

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
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(snapshot.as_ref())
    });
    let current_mode = computed(move || {
        store::snapshot()
            .and_then(|snapshot| snapshot.pages.app_routing.data)
            .map(|data| data.mode)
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
            view()
                .flex_1()
                .gap_2()
                .p_4()
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        summary_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(mode_switcher(current_mode))
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| {
                        let Row {
                            app_id,
                            label,
                            rule,
                        } = row.get_untracked();
                        app_row(app_id, label, rule)
                    },
                )),
        )
}

/// The three mode choices; the observed mode is selected, a press
/// dispatches exactly that mode.
fn mode_switcher(current_mode: Memo<Option<AppRoutingMode>>) -> impl IntoElement {
    let mut switcher = view().flex_row().gap_2();
    for mode in MODES {
        let intent = mode_intent(mode);
        switcher = switcher.child(
            button()
                .selected(move || current_mode.get() == Some(mode))
                .on_press(move || dispatch_intent(intent.clone()))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(store::tr(mode_key(mode.into()))).text_color(move || theme().foreground),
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

fn app_row(app_id: String, label: String, rule: AppRoutingRule) -> impl IntoElement {
    let mut choices = view().flex_row().gap_2();
    for candidate in RULES {
        let intent = set_rule_intent(&app_id, candidate);
        choices = choices.child(
            button()
                .selected(rule == candidate)
                .on_press(move || dispatch_intent(intent.clone()))
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(store::tr(rule_key(candidate.into())))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(text(label).text_color(move || theme().foreground))
        .child(choices)
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh app routing: dispatch failed: {error}");
        }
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

/// Every app row in snapshot order.
fn rows_for(snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.app_routing.data.as_ref() else {
        return Vec::new();
    };
    data.apps.iter().map(row_for).collect()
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
        let rows = rows_for(Some(&snapshot));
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
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for(None).is_empty());
        let line = summary_line("zh-CN", None);
        assert!(!line.is_empty());
    }
}
