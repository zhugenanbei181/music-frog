//! DNS operation panels. Editing, validation and correlation belong to
//! presentation; the surface translates gestures and draws projections.
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::dns_query::{DnsQueryRequest, DnsQuerySnapshot, DnsRecordType};
use infiltrator_presentation::dns_hosts_editor::{DnsHostsEditor, HostDraftRow};
use infiltrator_presentation::dns_hosts_projection::{feedback, legacy_hint, summary};
use infiltrator_presentation::dns_query_actions::{DnsQueryActions, QuerySection};
use infiltrator_presentation::dns_query_projection::project_query;
use infiltrator_shared::dns_observation::DnsObservationTone;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::identity::CoreScope;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::panels::cache_result;
use crate::components::field::styled_input;
use crate::components::ui_widgets;
use crate::{nav, route::Route, store};

/// One DNS action as an icon + label pill: the canonical glyph carries the
/// affordance and the label text node stays the button's accessible name.
fn action(icon: IconSemantic, key: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .test_id(key)
        .on_press(press)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .border_1()
        .border_color(|| theme().border)
        .child(ui_widgets::action_label(
            icon,
            TextRole::Body,
            || theme().foreground,
            move || store::tr(key),
        ))
}

fn action_with_id(
    icon: IconSemantic,
    key: &'static str,
    test_id: &'static str,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(press)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(ui_widgets::action_label(
            icon,
            TextRole::Body,
            || theme().foreground,
            move || store::tr(key),
        ))
}

pub(super) fn hosts() -> impl IntoElement {
    let editor = signal_with(DnsHostsEditor::default(), SignalEquals::Never);
    let observed = computed(|| store::read(|s| s.map(|s| s.dns_hosts.clone())));
    effect(move || {
        if let Some(snapshot) = observed.get() {
            editor.update(|model| model.observe(&snapshot));
        }
    });
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            text(move || editor.with(|m| summary(m, &Lang(&store::locale()))))
                .text_color(|| theme().muted_foreground),
        )
        .child(
            when(
                move || editor.with(|m| m.is_open()),
                move || host_form(editor),
            )
            .otherwise(move || {
                view().self_start().child(action_with_id(
                    IconSemantic::Edit,
                    "dns_hosts_open",
                    "dns-hosts-open",
                    move || editor.update(DnsHostsEditor::show),
                ))
            }),
        )
}

fn host_form(editor: Signal<DnsHostsEditor>) -> impl IntoElement {
    let editable = computed(move || {
        editor.with(|m| m.is_ready() && !m.is_pending() && !m.is_awaiting_readback())
    });
    let rows = computed(move || editor.with(|m| m.rows.clone()));
    view()
        .flex_col()
        .flex_1()
        .min_w(px(320.0))
        .gap_2()
        .p_3()
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .child(
            text(move || editor.with(|m| feedback(m, &Lang(&store::locale()))))
                .text_color(|| theme().foreground),
        )
        .child(
            when(
                move || editable.get(),
                move || {
                    view()
                        .flex_col()
                        .gap_2()
                        .child(each(
                            move || rows.get(),
                            |row: &HostDraftRow| row.id,
                            move |row, _| {
                                let id = row.get_untracked().id;
                                view()
                                    .flex_row()
                                    .items_center()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(
                                        text(move || {
                                            row.with(|r| {
                                                format!("{} → {}", r.entry.domain, r.entry.address)
                                            })
                                        })
                                        .text_color(|| theme().foreground),
                                    )
                                    .child(action(
                                        IconSemantic::Edit,
                                        "dns_hosts_edit",
                                        move || editor.update(|m| m.select(id)),
                                    ))
                                    .child(action(
                                        IconSemantic::Delete,
                                        "dns_hosts_remove",
                                        move || editor.update(|m| m.remove(id)),
                                    ))
                            },
                        ))
                        .child(
                            styled_input()
                                .test_id("dns-host-domain")
                                .placeholder(|| store::tr("dns_hosts_domain"))
                                .value(move || editor.with(|m| m.domain().to_owned()))
                                .on_change(move |v: &str| {
                                    editor.update(|m| m.edit_domain(v.to_owned()))
                                })
                                .px_3()
                                .py_2(),
                        )
                        .child(
                            styled_input()
                                .test_id("dns-host-address")
                                .placeholder(|| store::tr("dns_hosts_address"))
                                .value(move || editor.with(|m| m.address().to_owned()))
                                .on_change(move |v: &str| {
                                    editor.update(|m| m.edit_address(v.to_owned()))
                                })
                                .px_3()
                                .py_2(),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    button()
                                        .test_id("dns-host-commit")
                                        .px_3()
                                        .py_2()
                                        .rounded(|| theme().radius)
                                        .bg(|| theme().sidebar_accent)
                                        .on_press(move || {
                                            editor.update(|m| {
                                                m.commit_row();
                                            })
                                        })
                                        .child(
                                            text(move || {
                                                store::tr(if editor.with(|m| m.is_editing()) {
                                                    "dns_hosts_commit_row"
                                                } else {
                                                    "dns_hosts_add"
                                                })
                                            })
                                            .text_color(|| theme().foreground),
                                        ),
                                )
                                .child(action(
                                    IconSemantic::Close,
                                    "dns_hosts_cancel_row",
                                    move || editor.update(DnsHostsEditor::cancel_row),
                                )),
                        )
                        .child(
                            when(
                                move || {
                                    editor.with(|m| {
                                        m.applied
                                            .as_ref()
                                            .is_some_and(|p| !p.legacy_entries.is_empty())
                                    })
                                },
                                move || {
                                    view()
                                        .gap_1()
                                        .child(
                                            text(move || {
                                                editor.with(|m| {
                                                    legacy_hint(m, &Lang(&store::locale()))
                                                })
                                            })
                                            .text_color(|| theme().muted_foreground),
                                        )
                                        .child(
                                            when(
                                                move || !editor.with(|m| m.is_importing_legacy()),
                                                move || {
                                                    action(
                                                        IconSemantic::Copy,
                                                        "dns_hosts_import_legacy",
                                                        move || {
                                                            editor.update(
                                                                DnsHostsEditor::import_legacy,
                                                            )
                                                        },
                                                    )
                                                },
                                            )
                                            .otherwise(view),
                                        )
                                },
                            )
                            .otherwise(view),
                        )
                },
            )
            .otherwise(view),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .flex_wrap()
                .child(
                    button()
                        .test_id("dns-host-apply")
                        .disabled(move || !editable.get() || !editor.with(|m| m.can_apply()))
                        .on_press(move || save_hosts(editor))
                        .px_3()
                        .py_2()
                        .rounded(|| theme().radius)
                        .bg(|| theme().primary)
                        .child(
                            text(|| store::tr("dns_hosts_apply_action"))
                                .text_color(|| theme().primary_foreground),
                        ),
                )
                .child(
                    when(
                        move || !editor.with(|m| m.is_pending()),
                        move || {
                            action(IconSemantic::Close, "dns_hosts_clear_draft", move || {
                                let observed = store::read(|s| s.map(|s| s.dns_hosts.clone()));
                                editor.update(|m| {
                                    if m.cancel()
                                        && let Some(snapshot) = observed
                                    {
                                        m.observe(&snapshot);
                                    }
                                });
                            })
                        },
                    )
                    .otherwise(view),
                ),
        )
}

fn save_hosts(editor: Signal<DnsHostsEditor>) {
    let mut pending = None;
    editor.update(|m| pending = m.begin().ok());
    if let Some(pending) = pending {
        spawn(async move {
            let result = cache_result(
                store::dispatch(CommandIntent::ApplyDnsSettings {
                    patch: pending.patch,
                })
                .await,
            );
            let observed = store::read(|s| s.map(|s| s.dns_hosts.clone()));
            editor.update(|m| {
                if m.finish(pending.token, result)
                    && let Some(snapshot) = observed
                {
                    m.observe(&snapshot);
                }
            });
        });
    }
}

#[derive(Clone, Default)]
struct QueryPanel {
    scope: Option<CoreScope>,
    actions: DnsQueryActions,
    submitted: Option<DnsQueryRequest>,
}

impl QueryPanel {
    fn observe(&mut self, scope: Option<CoreScope>, snapshot: &DnsQuerySnapshot) {
        if self.scope != scope {
            // Operation ids and revisions are meaningful only with the
            // current controller/Core. Never show a retired owner's report.
            *self = Self {
                scope,
                ..Self::default()
            };
        }
        if snapshot.report.as_ref().is_some_and(|report| {
            report.response.validate_for(&report.request).is_err()
                || (snapshot.report_id.is_some()
                    && snapshot.report_id == self.actions.requested_operation()
                    && self.submitted.as_ref() != Some(&report.request))
        }) {
            return;
        }
        self.actions.observe(snapshot);
    }

    fn retry(&self) -> bool {
        self.actions.can_retry()
            && self.submitted.as_ref().is_some_and(|request| {
                request.name == self.actions.name.trim()
                    && request.record_type == self.actions.record_type
            })
    }
}

pub(super) fn query() -> impl IntoElement {
    let panel = signal_with(QueryPanel::default(), SignalEquals::Never);
    let page = Owner::current();
    let observed = computed(|| store::read(|s| s.map(|s| (s.core.scope(), s.dns_query.clone()))));
    effect(move || match observed.get() {
        Some((scope, snapshot)) => panel.update(|m| m.observe(scope, &snapshot)),
        None => panel.set(QueryPanel::default()),
    });
    when(
        move || panel.with(|m| m.actions.is_open()),
        move || query_form(panel, page),
    )
    .otherwise(move || {
        view().self_start().child(
            button()
                .test_id("dns-query-open")
                .on_press(move || panel.update(|m| m.actions.show()))
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .border_1()
                .border_color(|| theme().border)
                .child(ui_widgets::action_label(
                    IconSemantic::Search,
                    TextRole::Body,
                    || theme().foreground,
                    || store::tr("dns_query_open"),
                )),
        )
    })
}

fn run_query(panel: Signal<QueryPanel>, page: Owner) {
    let Some(scope) = store::read(|s| s?.core.scope()) else {
        return;
    };
    let mut pending = None;
    panel.update(|m| {
        if m.scope.as_ref() == Some(&scope)
            && let Ok((operation, request)) = m.actions.begin()
        {
            m.submitted = Some(request.clone());
            pending = Some((operation, request));
        }
    });
    if let Some((operation, request)) = pending {
        let command = store::dispatch(CommandIntent::QueryDns { operation, request });
        page.run(|| {
            spawn(async move {
                let result = cache_result(command.await);
                if store::read(|s| s?.core.scope()).as_ref() == Some(&scope) {
                    panel.update(|m| {
                        if m.scope.as_ref() == Some(&scope) {
                            m.actions.finish(operation, result);
                        }
                    });
                }
            });
        });
    }
}

fn query_form(panel: Signal<QueryPanel>, page: Owner) -> impl IntoElement {
    let display =
        computed(move || panel.with(|m| project_query(&m.actions, &Lang(&store::locale()))));
    let mut types = view().flex_row().flex_wrap().gap_1();
    for kind in DnsRecordType::ALL {
        types = types.child(
            button()
                .test_id(&format!("dns-query-type-{}", kind.wire()))
                .on_press(move || panel.update(|m| m.actions.set_type(kind)))
                .disabled(move || panel.with(|m| m.actions.is_pending()))
                .selected(move || panel.with(|m| m.actions.record_type == kind))
                .px_2()
                .py_1()
                .rounded(|| theme().radius)
                .bg(move || {
                    if panel.with(|m| m.actions.record_type == kind) {
                        theme().primary
                    } else {
                        theme().sidebar_accent
                    }
                })
                .child(text(kind.wire()).text_color(move || {
                    if panel.with(|m| m.actions.record_type == kind) {
                        theme().primary_foreground
                    } else {
                        theme().foreground
                    }
                })),
        );
    }
    view()
        .flex_col()
        .flex_1()
        .min_w(px(280.0))
        .gap_2()
        .p_3()
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .child(
            styled_input()
                .test_id("dns-query-name")
                .placeholder(|| store::tr("dns_query_name"))
                .value(move || panel.with(|m| m.actions.name.clone()))
                .disabled(move || panel.with(|m| m.actions.is_pending()))
                .on_change(move |v: &str| panel.update(|m| m.actions.set_name(v.to_owned())))
                .px_3()
                .py_2(),
        )
        .child(types)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    button()
                        .test_id("dns-query-run")
                        .on_press(move || run_query(panel, page))
                        .disabled(move || {
                            !display.with(|d| d.run) || panel.with(|m| m.scope.is_none())
                        })
                        .px_3()
                        .py_2()
                        .rounded(|| theme().radius)
                        .bg(|| theme().primary)
                        .child(
                            text(move || {
                                store::tr(if panel.with(QueryPanel::retry) {
                                    "dns_query_retry"
                                } else {
                                    "dns_query_run"
                                })
                            })
                            .text_color(|| theme().primary_foreground),
                        ),
                )
                .child(
                    when(
                        move || display.with(|d| d.close),
                        move || {
                            button()
                                .test_id("dns-query-cancel")
                                .on_press(move || {
                                    panel.update(|m| {
                                        m.actions.cancel();
                                    })
                                })
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().sidebar_accent)
                                .child(
                                    text(|| store::tr("dns_query_close"))
                                        .text_color(|| theme().foreground),
                                )
                        },
                    )
                    .otherwise(view),
                ),
        )
        .child(
            text(move || display.with(|d| d.status.clone()))
                .test_id("dns-query-status")
                .text_color(move || {
                    if display.with(|d| d.tone == DnsObservationTone::Danger) {
                        theme().destructive
                    } else {
                        theme().foreground
                    }
                }),
        )
        .child(
            when(
                move || display.with(|d| d.guide),
                || {
                    action(IconSemantic::Settings, "dns_query_settings", || {
                        nav::push(Route::Settings);
                    })
                },
            )
            .otherwise(view),
        )
        .child(
            when(
                move || panel.with(|m| m.actions.snapshot.report.is_some()),
                move || {
                    view()
                        .flex_col()
                        .gap_2()
                        .child(
                            text(move || {
                                display.with(|d| {
                                    format!("{}\n{}\n{}", d.provenance, d.question, d.flags)
                                })
                            })
                            .text_color(|| theme().muted_foreground),
                        )
                        .child(query_tabs(panel))
                        .child(
                            text(move || display.with(|d| d.records.clone()))
                                .text_color(|| theme().foreground),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    when(
                                        move || display.with(|d| d.previous),
                                        move || {
                                            action(
                                                IconSemantic::ChevronLeft,
                                                "dns_query_previous_page",
                                                move || panel.update(|m| m.actions.previous()),
                                            )
                                        },
                                    )
                                    .otherwise(view),
                                )
                                .child(
                                    text(move || display.with(|d| d.counter.clone()))
                                        .text_color(|| theme().muted_foreground),
                                )
                                .child(
                                    when(
                                        move || display.with(|d| d.next),
                                        move || {
                                            action(
                                                IconSemantic::ChevronRight,
                                                "dns_query_next_page",
                                                move || panel.update(|m| m.actions.next()),
                                            )
                                        },
                                    )
                                    .otherwise(view),
                                ),
                        )
                },
            )
            .otherwise(view),
        )
}

fn query_tabs(panel: Signal<QueryPanel>) -> impl IntoElement {
    let mut sections = view().flex_row().flex_wrap().gap_2();
    for section in QuerySection::ALL {
        sections = sections.child(
            button()
                .px_2()
                .py_1()
                .on_press(move || panel.update(|m| m.actions.select(section)))
                .selected(move || panel.with(|m| m.actions.section == section))
                .child(text(move || store::tr(section.key())).text_color(move || {
                    if panel.with(|m| m.actions.section == section) {
                        theme().primary
                    } else {
                        theme().foreground
                    }
                })),
        );
    }
    sections
}
