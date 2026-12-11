//! The Rules page: the active profile's rule rows and rule providers
//! from the host's rules snapshot. Each rule row carries its own
//! enable toggle and move buttons as typed intents over its index
//! in the published window. Provider rows carry their own refresh
//! (only when the owner published a controller reference) and
//! unpack actions, and the page head carries refresh-all and
//! purge-cache actions. The head also carries the hit-counter
//! reset (only when the snapshot publishes a rule document to
//! fence it) and the add-custom-rule form. The tracer is not
//! wired yet and is deliberately absent rather than a dead
//! control. The summary reports the pre-cap total from the
//! snapshot, never the published window length as if it were the
//! whole document.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::rule_edit::RuleMoveDirection;
use infiltrator_contract::rule_provider_snapshot::RuleProviderControllerReference;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn rules() -> NavPage {
    let heading = store::tr("nav_rules");
    let draft_type = signal(String::new());
    let draft_payload = signal(String::new());
    let draft_target = signal(String::new());
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    let has_data = computed(move || {
        store::snapshot().is_some_and(|snapshot| snapshot.pages.rules.data.is_some())
    });
    let has_document = computed(move || {
        store::snapshot().is_some_and(|snapshot| {
            snapshot
                .pages
                .rules
                .data
                .as_ref()
                .is_some_and(|data| data.document.is_some())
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
                    text(move || store::tr("nav_rules"))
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
                .child(
                    when(
                        move || has_data.get(),
                        move || {
                            view()
                                .flex_col()
                                .gap_2()
                                .child(
                                    view()
                                        .flex_row()
                                        .gap_2()
                                        .child(refresh_all_button())
                                        .child(purge_cache_button())
                                        .child(
                                            when(move || has_document.get(), reset_hits_button)
                                                .otherwise(view),
                                        ),
                                )
                                .child(add_form(draft_type, draft_payload, draft_target))
                        },
                    )
                    .otherwise(view),
                )
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| match row.get_untracked() {
                        Row::Section { title } => view().child(
                            text(title)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        ),
                        Row::Notice { text: notice } => {
                            view().child(text(notice).text_color(move || theme().muted_foreground))
                        }
                        Row::Provider {
                            label,
                            detail,
                            reference,
                        } => {
                            let mut line = view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .child(
                                    view()
                                        .flex_col()
                                        .gap_1()
                                        .flex_1()
                                        .child(
                                            text(label.clone())
                                                .text_color(move || theme().foreground),
                                        )
                                        .child(
                                            text(detail)
                                                .text_color(move || theme().muted_foreground),
                                        ),
                                );
                            if let Some(reference) = reference {
                                line = line.child(refresh_button(reference));
                            }
                            line.child(unpack_button(label))
                        }
                        Row::Rule {
                            index,
                            label,
                            detail,
                            enabled,
                            can_move_up,
                            can_move_down,
                        } => view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .child(
                                view()
                                    .flex_col()
                                    .gap_1()
                                    .flex_1()
                                    .child(text(label).text_color(move || theme().foreground))
                                    .child(
                                        text(detail).text_color(move || theme().muted_foreground),
                                    ),
                            )
                            .child(toggle_button(index, enabled))
                            .child(
                                when(
                                    move || can_move_up,
                                    move || move_button(index, RuleMoveDirection::Up),
                                )
                                .otherwise(view),
                            )
                            .child(
                                when(
                                    move || can_move_down,
                                    move || move_button(index, RuleMoveDirection::Down),
                                )
                                .otherwise(view),
                            ),
                    },
                )),
        )
}

/// One rendered line: a section header, one rule with its row
/// actions' facts, one provider, or a notice. A rule's index is
/// its position in the published window, the same index the typed
/// toggle/move intents act on.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Section {
        title: String,
    },
    Rule {
        index: usize,
        label: String,
        detail: String,
        enabled: bool,
        can_move_up: bool,
        can_move_down: bool,
    },
    Provider {
        label: String,
        detail: String,
        reference: Option<RuleProviderControllerReference>,
    },
    Notice {
        text: String,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Section { title } => format!("section:{title}"),
            Self::Rule { index, label, .. } => format!("rule:{index}:{label}"),
            Self::Provider { label, .. } => format!("provider:{label}"),
            Self::Notice { text } => format!("notice:{text}"),
        }
    }
}

/// The typed enable-toggle intent for one rule row.
fn toggle_intent(index: usize) -> CommandIntent {
    CommandIntent::ToggleRuleEnabled { index }
}

/// The typed move intent for one rule row in one direction.
fn move_intent(index: usize, direction: RuleMoveDirection) -> CommandIntent {
    CommandIntent::MoveRule { index, direction }
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh rules: dispatch failed: {error}");
        }
    });
}

/// One rule's enable toggle; selected exactly while the snapshot
/// reports the rule enabled, and its word names the press's effect.
fn toggle_button(index: usize, enabled: bool) -> impl IntoElement {
    let key = if enabled {
        "overview_toggle_disable"
    } else {
        "overview_toggle_enable"
    };
    button()
        .selected(enabled)
        .on_press(move || dispatch_intent(toggle_intent(index)))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr(key)).text_color(move || theme().foreground))
}

/// One rule's one-step move button in the given direction.
fn move_button(index: usize, direction: RuleMoveDirection) -> impl IntoElement {
    let glyph = match direction {
        RuleMoveDirection::Up => "↑",
        RuleMoveDirection::Down => "↓",
    };
    button()
        .on_press(move || dispatch_intent(move_intent(index, direction)))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(glyph).text_color(move || theme().foreground))
}

/// The typed refresh-all intent for the page head.
fn refresh_all_intent() -> CommandIntent {
    CommandIntent::RefreshRuleProviders
}

/// The typed refresh intent for one provider row, carrying the
/// exact controller reference the snapshot published for it.
fn refresh_one_intent(reference: RuleProviderControllerReference) -> CommandIntent {
    CommandIntent::RefreshRuleProvider { reference }
}

/// The typed unpack intent for one provider row, by its name.
fn unpack_intent(name: &str) -> CommandIntent {
    CommandIntent::UnpackRuleProvider {
        provider_name: name.to_owned(),
    }
}

/// The typed purge-cache intent for the page head.
fn purge_cache_intent() -> CommandIntent {
    CommandIntent::PurgeRuleProviderCache
}

/// The refresh-all page-head button.
fn refresh_all_button() -> impl IntoElement {
    button()
        .on_press(|| dispatch_intent(refresh_all_intent()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("rules_refresh_providers_action"))
                .text_color(move || theme().foreground),
        )
}

/// The purge-cache page-head button.
fn purge_cache_button() -> impl IntoElement {
    button()
        .on_press(|| dispatch_intent(purge_cache_intent()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("provider_btn_purge_cache"))
                .text_color(move || theme().foreground),
        )
}

/// The typed hit-counter reset intent, fenced to the exact rule
/// document source the snapshot published. Without a published
/// document there is nothing honest to fence, so no intent.
fn reset_hits_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    let document = snapshot.pages.rules.data.as_ref()?.document.as_ref()?;
    Some(CommandIntent::ResetRuleHitCounters {
        expected_source: document.source.clone(),
    })
}

/// The typed add-custom-rule intent from the three draft fields.
/// Every field must be non-empty after trimming; the owner applies
/// the shared logical-rule validation to what remains.
fn add_rule_intent(rule_type: &str, payload: &str, target: &str) -> Option<CommandIntent> {
    let rule_type = rule_type.trim();
    let payload = payload.trim();
    let target = target.trim();
    if rule_type.is_empty() || payload.is_empty() || target.is_empty() {
        return None;
    }
    Some(CommandIntent::AddCustomRule {
        rule_type: rule_type.to_owned(),
        payload: payload.to_owned(),
        target: target.to_owned(),
    })
}

/// The hit-counter reset button, present only while the snapshot
/// publishes a rule document to fence the reset.
fn reset_hits_button() -> impl IntoElement {
    button()
        .on_press(|| {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot.as_ref().and_then(reset_hits_intent) else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("rules_reset_hit_counters"))
                .text_color(move || theme().foreground),
        )
}

/// One draft text field bound to its signal.
fn draft_input(draft: Signal<String>, placeholder_key: &'static str) -> impl IntoElement {
    input()
        .value(move || draft.get())
        .on_change(move |text: &str| draft.set(text.to_owned()))
        .placeholder(store::tr(placeholder_key))
        .px_3()
        .py_2()
}

/// The add-custom-rule form: three draft fields and the confirm
/// button. A successful submit consumes the drafts; an incomplete
/// one changes nothing.
fn add_form(
    draft_type: Signal<String>,
    draft_payload: Signal<String>,
    draft_target: Signal<String>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            text(move || store::tr("rules_add_custom"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(draft_input(draft_type, "rules_type"))
                .child(draft_input(draft_payload, "rules_payload"))
                .child(draft_input(draft_target, "rules_target"))
                .child(
                    button()
                        .on_press(move || {
                            let Some(intent) = add_rule_intent(
                                &draft_type.get(),
                                &draft_payload.get(),
                                &draft_target.get(),
                            ) else {
                                return;
                            };
                            dispatch_intent(intent);
                            draft_type.set(String::new());
                            draft_payload.set(String::new());
                            draft_target.set(String::new());
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("rules_add_btn"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
}

/// One provider's refresh button, present only when the owner
/// published a controller reference for that provider.
fn refresh_button(reference: RuleProviderControllerReference) -> impl IntoElement {
    button()
        .on_press(move || dispatch_intent(refresh_one_intent(reference.clone())))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr("refresh")).text_color(move || theme().foreground))
}

/// One provider's unpack button, naming the provider it unpacks.
fn unpack_button(name: String) -> impl IntoElement {
    let button_name = name.clone();
    button()
        .on_press(move || dispatch_intent(unpack_intent(&button_name)))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || interpolate(&store::tr("provider_btn_unpack"), &[("provider", &name)]))
                .text_color(move || theme().foreground),
        )
}

/// The summary line: the snapshot's own total (before the publish cap)
/// and its declared default action. No snapshot reads as unobserved.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.pages.rules;
    let Some(data) = page.data.as_ref() else {
        return match &page.status {
            PageStatus::Failed { failure } => {
                format!(
                    "{}: {}",
                    lang.text("shell_readout_unknown"),
                    failure.message
                )
            }
            _ => lang.text("shell_readout_unknown").into_owned(),
        };
    };
    let default_action = if data.default_action.trim().is_empty() {
        "—"
    } else {
        data.default_action.trim()
    };
    interpolate(
        lang.text("rules_summary").as_ref(),
        &[
            ("count", &data.total_rules.to_string()),
            ("default_action", default_action),
        ],
    )
}

/// Rule entries in snapshot order, then the providers section.
/// An empty rule list says so with the shared empty copy instead of
/// rendering a blank page body.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.rules.data.as_ref() else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if data.rules.is_empty() {
        rows.push(Row::Notice {
            text: lang.text("rules_empty").into_owned(),
        });
    }
    let last_index = data.rules.len().saturating_sub(1);
    for (index, rule) in data.rules.iter().enumerate() {
        let mut detail_parts: Vec<String> = Vec::new();
        if let Some(hits) = rule.hit_count {
            detail_parts.push(interpolate(
                lang.text("rule_local_hits").as_ref(),
                &[("count", &hits.to_string())],
            ));
        }
        if !rule.is_enabled {
            detail_parts.push(lang.text("disabled").into_owned());
        }
        rows.push(Row::Rule {
            index,
            label: format!("{} {} → {}", rule.rule_type, rule.payload, rule.proxy),
            detail: detail_parts.join(" · "),
            enabled: rule.is_enabled,
            can_move_up: index > 0,
            can_move_down: index < last_index,
        });
    }
    rows.push(Row::Section {
        title: lang.text("rules_rule_providers").into_owned(),
    });
    if data.providers.is_empty() {
        rows.push(Row::Notice {
            text: lang.text("rules_no_providers").into_owned(),
        });
    }
    for provider in &data.providers {
        rows.push(Row::Provider {
            label: provider.name.clone(),
            detail: provider.rule_count.to_string(),
            reference: provider.controller.clone(),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::rule_provider_runtime::{RuleProviderId, RuleProviderRevision};
    use infiltrator_contract::rule_provider_snapshot::RuleProviderControllerReference;
    use infiltrator_contract::rule_provider_snapshot::RuleProviderSnapshot;
    use infiltrator_contract::rule_snapshot::RuleSnapshot;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::RulesPageSnapshot;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::EngineId;
    use lurker_core_contract::page::PageData;

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.rules = PageData {
            status: PageStatus::Ready,
            data: Some(RulesPageSnapshot {
                document: None,
                total_rules: 42,
                default_action: "FINAL".to_owned(),
                providers: vec![RuleProviderSnapshot {
                    name: "cn".to_owned(),
                    provider_type: String::new(),
                    rule_count: 7,
                    behavior: "domain".to_owned(),
                    vehicle_type: String::new(),
                    updated_at: String::new(),
                    controller: None,
                    source_url: None,
                    refresh_interval_secs: None,
                    cache_fingerprint: None,
                }],
                rules: vec![
                    RuleSnapshot {
                        rule_type: "DOMAIN-SUFFIX".to_owned(),
                        payload: "example.com".to_owned(),
                        proxy: "DIRECT".to_owned(),
                        hit_count: Some(3),
                        is_enabled: true,
                        ..Default::default()
                    },
                    RuleSnapshot {
                        rule_type: "IP-CIDR".to_owned(),
                        payload: "10.0.0.0/8".to_owned(),
                        proxy: "PROXY".to_owned(),
                        is_enabled: false,
                        ..Default::default()
                    },
                ],
                tracer: Default::default(),
                mrs_acceleration: Default::default(),
                hit_audit: None,
                rule_publish_limit: 0,
                provider_cache: Default::default(),
                etag_support: Default::default(),
                json_documents: Vec::new(),
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_rules_hits_disabled_and_providers() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 4);
        match &rows[0] {
            Row::Rule { label, detail, .. } => {
                assert!(label.contains("DOMAIN-SUFFIX example.com"), "{label}");
                assert!(detail.contains('3'), "{detail}");
            }
            other => panic!("first row must be the first rule: {other:?}"),
        }
        match &rows[1] {
            Row::Rule { label, detail, .. } => {
                assert!(label.contains("10.0.0.0/8"), "{label}");
                assert!(!detail.is_empty(), "disabled fact must be shown");
            }
            other => panic!("second row must be the disabled rule: {other:?}"),
        }
        match &rows[3] {
            Row::Provider {
                label,
                detail,
                reference,
            } => {
                assert_eq!(label, "cn");
                assert_eq!(detail, "7");
                assert_eq!(*reference, None, "no published controller, no refresh");
            }
            other => panic!("last row must be the provider: {other:?}"),
        }
        let line = summary_line("zh-CN", Some(&snapshot));
        assert!(line.contains("42"), "{line}");
        assert!(line.contains("FINAL"), "{line}");
    }

    #[test]
    fn rule_rows_carry_index_enabled_and_move_bounds() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        match &rows[0] {
            Row::Rule {
                index,
                enabled,
                can_move_up,
                can_move_down,
                ..
            } => {
                assert_eq!(*index, 0);
                assert!(*enabled);
                assert!(!*can_move_up, "the first rule has nowhere to move up");
                assert!(*can_move_down);
            }
            other => panic!("first row must be the first rule: {other:?}"),
        }
        match &rows[1] {
            Row::Rule {
                index,
                enabled,
                can_move_up,
                can_move_down,
                ..
            } => {
                assert_eq!(*index, 1);
                assert!(!*enabled);
                assert!(*can_move_up);
                assert!(!*can_move_down, "the last rule has nowhere to move down");
            }
            other => panic!("second row must be the second rule: {other:?}"),
        }
    }

    #[test]
    fn toggle_and_move_intents_carry_the_row_index() {
        match toggle_intent(3) {
            CommandIntent::ToggleRuleEnabled { index } => assert_eq!(index, 3),
            other => panic!("expected a toggle intent: {other:?}"),
        }
        match move_intent(2, RuleMoveDirection::Up) {
            CommandIntent::MoveRule { index, direction } => {
                assert_eq!(index, 2);
                assert_eq!(direction, RuleMoveDirection::Up);
            }
            other => panic!("expected a move intent: {other:?}"),
        }
        match move_intent(2, RuleMoveDirection::Down) {
            CommandIntent::MoveRule { index, direction } => {
                assert_eq!(index, 2);
                assert_eq!(direction, RuleMoveDirection::Down);
            }
            other => panic!("expected a move intent: {other:?}"),
        }
    }

    #[test]
    fn provider_rows_carry_the_published_controller_reference() {
        let expected = RuleProviderControllerReference {
            id: RuleProviderId::new(EngineId::new("mihomo").unwrap(), "cn").unwrap(),
            inventory_revision: RuleProviderRevision::new(7).unwrap(),
        };
        let mut snapshot = fixture_snapshot();
        if let Some(provider) = snapshot
            .pages
            .rules
            .data
            .as_mut()
            .map(|data| &mut data.providers[0])
        {
            provider.controller = Some(expected.clone());
        }
        let rows = rows_for("zh-CN", Some(&snapshot));
        match &rows[3] {
            Row::Provider { reference, .. } => {
                assert_eq!(*reference, Some(expected), "the row fences its refresh");
            }
            other => panic!("last row must be the provider: {other:?}"),
        }
    }

    #[test]
    fn provider_intents_carry_references_and_names() {
        match refresh_all_intent() {
            CommandIntent::RefreshRuleProviders => {}
            other => panic!("expected a refresh-all intent: {other:?}"),
        }
        match purge_cache_intent() {
            CommandIntent::PurgeRuleProviderCache => {}
            other => panic!("expected a purge-cache intent: {other:?}"),
        }
        let reference = RuleProviderControllerReference {
            id: RuleProviderId::new(EngineId::new("mihomo").unwrap(), "cn").unwrap(),
            inventory_revision: RuleProviderRevision::new(7).unwrap(),
        };
        match refresh_one_intent(reference.clone()) {
            CommandIntent::RefreshRuleProvider { reference: carried } => {
                assert_eq!(carried, reference)
            }
            other => panic!("expected a refresh-one intent: {other:?}"),
        }
        match unpack_intent("cn") {
            CommandIntent::UnpackRuleProvider { provider_name } => {
                assert_eq!(provider_name, "cn")
            }
            other => panic!("expected an unpack intent: {other:?}"),
        }
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }

    fn snapshot_with_document() -> SurfaceSnapshot {
        use infiltrator_contract::rule_document::RuleDocumentSnapshot;
        use infiltrator_contract::rule_source::RuleSourceIdentity;
        use std::collections::BTreeMap;
        let mut snapshot = fixture_snapshot();
        if let Some(data) = snapshot.pages.rules.data.as_mut() {
            data.document = Some(RuleDocumentSnapshot {
                source: RuleSourceIdentity {
                    profile: "main".to_owned(),
                    document_hash: "h1".to_owned(),
                },
                rules: Vec::new(),
                sub_rules: BTreeMap::new(),
                targets: Vec::new(),
            });
        }
        snapshot
    }

    #[test]
    fn reset_hits_intent_fences_the_published_document_source() {
        assert_eq!(
            reset_hits_intent(&fixture_snapshot()),
            None,
            "no published document, no guessed fence"
        );
        match reset_hits_intent(&snapshot_with_document()).unwrap() {
            CommandIntent::ResetRuleHitCounters { expected_source } => {
                assert_eq!(expected_source.profile, "main");
                assert_eq!(expected_source.document_hash, "h1");
            }
            other => panic!("expected a hit-reset intent: {other:?}"),
        }
    }

    #[test]
    fn add_rule_intent_trims_and_requires_every_field() {
        match add_rule_intent(" DOMAIN-SUFFIX ", " example.com ", " DIRECT ").unwrap() {
            CommandIntent::AddCustomRule {
                rule_type,
                payload,
                target,
            } => {
                assert_eq!(rule_type, "DOMAIN-SUFFIX");
                assert_eq!(payload, "example.com");
                assert_eq!(target, "DIRECT");
            }
            other => panic!("expected an add-rule intent: {other:?}"),
        }
        assert_eq!(add_rule_intent("DOMAIN", "", "DIRECT"), None);
        assert_eq!(add_rule_intent("DOMAIN", "example.com", "  "), None);
        assert_eq!(add_rule_intent("", "example.com", "DIRECT"), None);
    }
}
