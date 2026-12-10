//! The Rules page: the active profile's rule rows and rule providers
//! from the host's rules snapshot. This first slice is read-only:
//! editing, reordering, providers refresh and the tracer are not wired
//! yet and are deliberately absent rather than dead controls. The
//! summary reports the pre-cap total from the snapshot, never the
//! published window length as if it were the whole document.

use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn rules() -> NavPage {
    let heading = store::tr("nav_rules");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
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
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| match row.get_untracked() {
                        Row::Section { title } => view().child(
                            text(title)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        ),
                        Row::Entry { label, detail } => view()
                            .flex_col()
                            .gap_1()
                            .px_3()
                            .py_2()
                            .child(text(label).text_color(move || theme().foreground))
                            .child(text(detail).text_color(move || theme().muted_foreground)),
                    },
                )),
        )
}

/// One rendered line: a section header or one rule/provider entry.
/// Entries are display facts only in this slice; no press action is
/// attached because no rule-editing intent is wired yet.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Section { title: String },
    Entry { label: String, detail: String },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Section { title } => format!("section:{title}"),
            Self::Entry { label, .. } => format!("entry:{label}"),
        }
    }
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
        rows.push(Row::Entry {
            label: lang.text("rules_empty").into_owned(),
            detail: String::new(),
        });
    }
    for rule in &data.rules {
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
        rows.push(Row::Entry {
            label: format!("{} {} → {}", rule.rule_type, rule.payload, rule.proxy),
            detail: detail_parts.join(" · "),
        });
    }
    rows.push(Row::Section {
        title: lang.text("rules_rule_providers").into_owned(),
    });
    if data.providers.is_empty() {
        rows.push(Row::Entry {
            label: lang.text("rules_no_providers").into_owned(),
            detail: String::new(),
        });
    }
    for provider in &data.providers {
        rows.push(Row::Entry {
            label: provider.name.clone(),
            detail: provider.rule_count.to_string(),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::rule_provider_snapshot::RuleProviderSnapshot;
    use infiltrator_contract::rule_snapshot::RuleSnapshot;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::RulesPageSnapshot;
    use lurker_core_contract::error::Failure;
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
            Row::Entry { label, detail } => {
                assert!(label.contains("DOMAIN-SUFFIX example.com"), "{label}");
                assert!(detail.contains('3'), "{detail}");
            }
            other => panic!("first row must be the first rule: {other:?}"),
        }
        match &rows[1] {
            Row::Entry { label, detail } => {
                assert!(label.contains("10.0.0.0/8"), "{label}");
                assert!(!detail.is_empty(), "disabled fact must be shown");
            }
            other => panic!("second row must be the disabled rule: {other:?}"),
        }
        match &rows[3] {
            Row::Entry { label, detail } => {
                assert_eq!(label, "cn");
                assert_eq!(detail, "7");
            }
            other => panic!("last row must be the provider: {other:?}"),
        }
        let line = summary_line("zh-CN", Some(&snapshot));
        assert!(line.contains("42"), "{line}");
        assert!(line.contains("FINAL"), "{line}");
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
