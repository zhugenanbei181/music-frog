//! Editable resolver fields share the Slint workbench parser, constraints
//! and copy. Only changed fields cross the command boundary.
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::dns::DnsSettingsPatch;
use infiltrator_contract::dns_form::{DnsFormField, DnsWorkbenchForm};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::dns_settings_projection::{field_label_key, form_issue};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::identity::CoreScope;
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;

use super::ready_configuration;
use crate::store;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Baseline {
    scope: Option<CoreScope>,
    profile: Option<String>,
    form: DnsWorkbenchForm,
}

fn baseline(snapshot: Option<&SurfaceSnapshot>) -> Option<Baseline> {
    let s = snapshot?;
    Some(Baseline {
        scope: s.core.scope(),
        profile: s.dns_hosts.data.as_ref().map(|p| p.profile.clone()),
        form: DnsWorkbenchForm::from_snapshot(ready_configuration(s)?),
    })
}

const TEXT_FIELDS: [DnsFormField; 8] = [
    DnsFormField::Nameserver,
    DnsFormField::Fallback,
    DnsFormField::ProxyServerNameserver,
    DnsFormField::DirectNameserver,
    DnsFormField::FakeIpRange,
    DnsFormField::FakeIpFilter,
    DnsFormField::FallbackGeoipCode,
    DnsFormField::FallbackTriggerIp,
];

/// Polling latency and cache status must not overwrite a draft. An
/// independent change resets only its own field; a profile change resets all.
fn reseed(previous: Option<&Baseline>, next: &Baseline, draft: &mut DnsWorkbenchForm) {
    let Some(previous) = previous.filter(|p| p.scope == next.scope && p.profile == next.profile)
    else {
        *draft = next.form.clone();
        return;
    };
    for field in TEXT_FIELDS {
        if previous.form.raw(field) != next.form.raw(field) {
            draft.set_raw(field, next.form.raw(field).unwrap_or_default().to_owned());
        }
    }
    if previous.form.fallback_policy.geoip != next.form.fallback_policy.geoip {
        draft.fallback_policy.geoip = next.form.fallback_policy.geoip;
    }
    draft
        .bootstrap_nameserver
        .clone_from(&next.form.bootstrap_nameserver);
}

fn delta(seed: &Baseline, draft: &DnsWorkbenchForm) -> Option<DnsSettingsPatch> {
    let before = seed.form.patch();
    let after = draft.patch();
    let mut patch = DnsSettingsPatch::default();
    if before.nameserver != after.nameserver {
        patch.nameserver = after.nameserver;
    }
    if before.fallback != after.fallback {
        patch.fallback = after.fallback;
    }
    if before.proxy_server_nameserver != after.proxy_server_nameserver {
        patch.proxy_server_nameserver = after.proxy_server_nameserver;
    }
    if before.direct_nameserver != after.direct_nameserver {
        patch.direct_nameserver = after.direct_nameserver;
    }
    if before.fake_ip_range != after.fake_ip_range {
        patch.fake_ip_range = after.fake_ip_range;
        patch.clear_fake_ip_range = after.clear_fake_ip_range;
    }
    if before.fake_ip_filter != after.fake_ip_filter {
        patch.fake_ip_filter = after.fake_ip_filter;
    }
    if before.fallback_policy != after.fallback_policy {
        patch.fallback_policy = after.fallback_policy;
    }
    if patch == DnsSettingsPatch::default() {
        return None;
    }
    patch.expected_profile = seed.profile.clone();
    Some(patch)
}

fn issue(seed: &Baseline, draft: &DnsWorkbenchForm) -> Option<String> {
    draft
        .validate()
        .into_iter()
        .find(|i| {
            let field = i.field();
            if matches!(
                field,
                DnsFormField::FallbackGeoipCode | DnsFormField::FallbackTriggerIp
            ) {
                draft.fallback_policy != seed.form.fallback_policy
            } else {
                seed.form.raw(field) != draft.raw(field)
            }
        })
        .map(|i| form_issue(&i, &Lang(&store::locale())))
}

pub(super) fn resolver_form() -> impl IntoElement {
    let draft = signal(DnsWorkbenchForm::default());
    let seed = signal(None::<Baseline>);
    let busy = signal(false);
    let observed = computed(|| store::read(baseline));
    effect(move || {
        let current = observed.get();
        if let Some(next) = &current {
            let previous = seed.get_untracked();
            draft.update(|value| reseed(previous.as_ref(), next, value));
        }
        seed.set(current);
    });
    let problem =
        computed(move || seed.with(|s| s.as_ref().and_then(|s| draft.with(|v| issue(s, v)))));
    let pending =
        computed(move || seed.with(|s| s.as_ref().and_then(|s| draft.with(|v| delta(s, v)))));
    let mut form = view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .child(
            text(move || {
                format!(
                    "{}: {}",
                    store::tr(field_label_key(DnsFormField::BootstrapNameserver)),
                    draft.with(|f| f.bootstrap_nameserver.clone())
                )
            })
            .text_color(|| theme().muted_foreground),
        );
    for field in TEXT_FIELDS {
        if field == DnsFormField::FallbackGeoipCode {
            form = form.child(
                button()
                    .self_start()
                    .px_3()
                    .py_2()
                    .bg(|| theme().sidebar_accent)
                    .selected(move || draft.with(|f| f.fallback_policy.geoip))
                    .on_press(move || {
                        draft.update(|f| f.fallback_policy.geoip = !f.fallback_policy.geoip)
                    })
                    .child(
                        text(move || {
                            format!(
                                "{}: {}",
                                store::tr(field_label_key(DnsFormField::FallbackGeoip)),
                                store::tr(if draft.with(|f| f.fallback_policy.geoip) {
                                    "enabled"
                                } else {
                                    "disabled"
                                })
                            )
                        })
                        .text_color(|| theme().foreground),
                    ),
            );
        }
        let key = field_label_key(field);
        form = form
            .child(text(move || store::tr(key)).text_color(|| theme().muted_foreground))
            .child(
                input()
                    .test_id(key)
                    .value(move || draft.with(|f| f.raw(field).unwrap_or_default().to_owned()))
                    .on_change(move |v: &str| {
                        draft.update(|f| {
                            f.set_raw(field, v.to_owned());
                        })
                    })
                    .px_3()
                    .py_2(),
            );
    }
    form.child(
        when(
            move || problem.get().is_some(),
            move || {
                text(move || problem.get().unwrap_or_default()).text_color(|| theme().foreground)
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
                button()
                    .test_id("dns-resolvers-apply")
                    .px_3()
                    .py_2()
                    .rounded(|| theme().radius)
                    .bg(|| theme().primary)
                    .disabled(move || {
                        busy.get() || problem.get().is_some() || pending.with(Option::is_none)
                    })
                    .on_press(move || {
                        let reviewed = seed.get();
                        if busy.get()
                            || problem.get().is_some()
                            || reviewed != store::read(baseline)
                        {
                            return;
                        }
                        let Some(patch) = pending.get() else {
                            return;
                        };
                        busy.set(true);
                        let command = store::dispatch(CommandIntent::ApplyDnsSettings { patch });
                        spawn(async move {
                            if reviewed == store::read(baseline) {
                                let _ = command.await;
                            }
                            busy.set(false);
                        });
                    })
                    .child(
                        text(|| store::tr("dns_apply_form_action"))
                            .text_color(|| theme().primary_foreground),
                    ),
            )
            .child(
                button()
                    .px_3()
                    .py_2()
                    .rounded(|| theme().radius)
                    .bg(|| theme().sidebar_accent)
                    .disabled(move || busy.get())
                    .on_press(move || {
                        if let Some(seed) = seed.get() {
                            draft.set(seed.form);
                        }
                    })
                    .child(text(|| store::tr("btn_cancel")).text_color(|| theme().foreground)),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::fixture_snapshot;
    use super::*;

    fn seed() -> Baseline {
        let snapshot = fixture_snapshot();
        baseline(Some(&snapshot)).unwrap()
    }

    #[test]
    fn changed_fields_only_and_explicit_clear() {
        let mut seed = seed();
        seed.profile = Some("work".into());
        let mut draft = seed.form.clone();
        assert!(delta(&seed, &draft).is_none());
        draft.direct_nameserver = " 9.9.9.9, 1.1.1.1 ".into();
        draft.fake_ip_range.clear();
        assert_eq!(
            delta(&seed, &draft),
            Some(DnsSettingsPatch {
                expected_profile: Some("work".into()),
                direct_nameserver: Some(vec!["9.9.9.9".into(), "1.1.1.1".into()]),
                clear_fake_ip_range: true,
                ..Default::default()
            })
        );
    }

    #[test]
    fn polling_preserves_edits_but_owner_change_resets_them() {
        let first = seed();
        let mut next = first.clone();
        let mut draft = first.form.clone();
        draft.direct_nameserver = "9.9.9.9".into();
        next.form.proxy_server_nameserver = "1.1.1.1".into();
        reseed(Some(&first), &next, &mut draft);
        assert_eq!(draft.direct_nameserver, "9.9.9.9");
        assert_eq!(draft.proxy_server_nameserver, "1.1.1.1");
        next.profile = Some("another".to_owned());
        reseed(Some(&first), &next, &mut draft);
        assert_eq!(draft, next.form);
    }
}
