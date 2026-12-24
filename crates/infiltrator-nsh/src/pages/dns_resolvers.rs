//! Editable resolver fields share the Slint workbench parser, constraints
//! and copy. Only changed fields cross the command boundary.
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::dns::DnsSettingsPatch;
use infiltrator_contract::dns_form::{DnsFormField, DnsWorkbenchForm};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::dns_settings_projection::{field_label_key, form_issue};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::identity::CoreScope;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::{ready_configuration, workspace_status};
use crate::components::field::styled_input;
use crate::components::ui;
use crate::store;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WriteTarget {
    scope: Option<CoreScope>,
    profile: Option<String>,
}

impl WriteTarget {
    fn from_snapshot(snapshot: &SurfaceSnapshot) -> Self {
        Self {
            scope: snapshot.core.scope(),
            // Empty Hosts may still identify the target for an existing write
            // fence. The title alone is not a Ready proof for draft recovery.
            profile: snapshot.dns_hosts.data.as_ref().map(|p| p.profile.clone()),
        }
    }

    fn replaces(&self, previous: &Self) -> bool {
        self.scope
            .as_ref()
            .is_some_and(|scope| previous.scope.as_ref() != Some(scope))
            || self
                .profile
                .as_ref()
                .filter(|profile| !profile.trim().is_empty())
                .is_some_and(|profile| previous.profile.as_ref() != Some(profile))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Baseline {
    target: WriteTarget,
    profile_verified: bool,
    form: DnsWorkbenchForm,
}

impl Baseline {
    fn can_suspend(&self) -> bool {
        self.target.scope.is_some() && self.profile_verified
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum DraftSeed {
    #[default]
    Unseeded,
    Active(Box<Baseline>),
    Suspended(Box<Baseline>),
}

impl DraftSeed {
    fn active(&self) -> Option<&Baseline> {
        match self {
            Self::Active(baseline) => Some(baseline),
            Self::Unseeded | Self::Suspended(_) => None,
        }
    }

    fn previous_for(&self, next: &Baseline) -> Option<&Baseline> {
        match self {
            Self::Active(previous) => Some(previous),
            Self::Suspended(previous) if next.can_suspend() && previous.target == next.target => {
                Some(previous)
            }
            Self::Unseeded | Self::Suspended(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ResolverReadback {
    Ready(Box<Baseline>),
    Unready(WriteTarget),
}

impl ResolverReadback {
    fn ready(&self) -> Option<&Baseline> {
        match self {
            Self::Ready(baseline) => Some(baseline),
            Self::Unready(_) => None,
        }
    }
}

fn readback(snapshot: Option<&SurfaceSnapshot>) -> ResolverReadback {
    let Some(snapshot) = snapshot else {
        return ResolverReadback::Unready(WriteTarget::default());
    };
    let target = WriteTarget::from_snapshot(snapshot);
    let Some(data) = ready_configuration(snapshot) else {
        return ResolverReadback::Unready(target);
    };
    let profile_verified = workspace_status::ready(&snapshot.dns_hosts)
        .is_some_and(|hosts| !hosts.profile.trim().is_empty());
    ResolverReadback::Ready(Box::new(Baseline {
        target,
        profile_verified,
        form: DnsWorkbenchForm::from_snapshot(data),
    }))
}

fn baseline(snapshot: Option<&SurfaceSnapshot>) -> Option<Baseline> {
    match readback(snapshot) {
        ResolverReadback::Ready(baseline) => Some(*baseline),
        ResolverReadback::Unready(_) => None,
    }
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
    let Some(previous) = previous.filter(|p| p.target == next.target) else {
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
    patch.expected_profile.clone_from(&seed.target.profile);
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
    // These signals belong to the DNS page, not the replaceable controls.
    // An unavailable read revokes editing without becoming the draft's baseline.
    let page = Owner::current();
    let draft = signal(DnsWorkbenchForm::default());
    let seed = signal(DraftSeed::Unseeded);
    let busy = signal(false);
    let observed = computed(|| store::read(readback));
    effect(move || match (observed.get(), seed.get_untracked()) {
        (ResolverReadback::Ready(next), previous) => {
            draft.update(|value| reseed(previous.previous_for(&next), &next, value));
            seed.set(DraftSeed::Active(next));
        }
        (ResolverReadback::Unready(target), DraftSeed::Active(last))
            if last.can_suspend() && !target.replaces(&last.target) =>
        {
            seed.set(DraftSeed::Suspended(last));
        }
        (ResolverReadback::Unready(target), DraftSeed::Suspended(last))
            if !target.replaces(&last.target) => {}
        (ResolverReadback::Unready(_), DraftSeed::Unseeded) => {}
        (ResolverReadback::Unready(_), _) => {
            // An unverified or positively replaced source cannot be revived.
            seed.set(DraftSeed::Unseeded);
            draft.set(DnsWorkbenchForm::default());
        }
    });
    let visible_target = computed(move || {
        observed.with(|live| {
            let live = live.ready()?;
            seed.with(|last| {
                last.active()
                    .filter(|last| last.target == live.target)
                    .map(|last| last.target.clone())
            })
        })
    });
    dynamic(move || {
        let mut body = view();
        if let Some(target) = visible_target.get() {
            body = body.child(resolver_controls(page, busy, draft, seed, observed, target));
        }
        body
    })
}

fn resolver_controls(
    page: Owner,
    busy: Signal<bool>,
    draft: Signal<DnsWorkbenchForm>,
    seed: Signal<DraftSeed>,
    observed: Memo<ResolverReadback>,
    target: WriteTarget,
) -> impl IntoElement {
    // A control retained in an event queue can no longer act after the
    // target it was rendered for, or its current Ready observation, changes.
    let editable = computed(move || {
        seed.with(|last| {
            last.active().is_some_and(|last| {
                last.target == target && observed.with(|live| live.ready() == Some(last))
            })
        })
    });
    let problem =
        computed(move || seed.with(|s| s.active().and_then(|s| draft.with(|v| issue(s, v)))));
    let pending =
        computed(move || seed.with(|s| s.active().and_then(|s| draft.with(|v| delta(s, v)))));
    let mut form = view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .child(
            text(move || store::tr(field_label_key(DnsFormField::BootstrapNameserver)))
                .text_color(|| theme().muted_foreground),
        )
        .child(
            text(move || draft.with(|f| f.bootstrap_nameserver.clone()))
                .text_color(|| theme().foreground),
        );
    for field in TEXT_FIELDS {
        if field == DnsFormField::FallbackGeoipCode {
            form = form.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        button()
                            .px_3()
                            .py_2()
                            .bg(|| theme().sidebar_accent)
                            .selected(move || draft.with(|f| f.fallback_policy.geoip))
                            .disabled(move || !editable.get())
                            .on_press(move || {
                                if editable.get() {
                                    draft.update(|f| {
                                        f.fallback_policy.geoip = !f.fallback_policy.geoip
                                    });
                                }
                            })
                            .child(
                                text(move || {
                                    store::tr(field_label_key(DnsFormField::FallbackGeoip))
                                })
                                .text_color(|| theme().foreground),
                            ),
                    )
                    .child(ui::reactive_badge(
                        move || {
                            store::tr(if draft.with(|f| f.fallback_policy.geoip) {
                                "enabled"
                            } else {
                                "disabled"
                            })
                        },
                        || ui::Tone::Neutral,
                    )),
            );
        }
        let key = field_label_key(field);
        form = form
            .child(text(move || store::tr(key)).text_color(|| theme().muted_foreground))
            .child(
                styled_input()
                    .test_id(key)
                    .value(move || draft.with(|f| f.raw(field).unwrap_or_default().to_owned()))
                    .readonly(move || !editable.get())
                    .on_change(move |v: &str| {
                        if editable.get() {
                            draft.update(|f| {
                                f.set_raw(field, v.to_owned());
                            });
                        }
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
                        !editable.get()
                            || busy.get()
                            || problem.get().is_some()
                            || pending.with(Option::is_none)
                    })
                    .on_press(move || {
                        let Some(reviewed) = seed.with_untracked(|s| s.active().cloned()) else {
                            return;
                        };
                        if !editable.get()
                            || busy.get()
                            || problem.get().is_some()
                            || store::read(baseline).as_ref() != Some(&reviewed)
                        {
                            return;
                        }
                        let Some(patch) = pending.get() else {
                            return;
                        };
                        busy.set(true);
                        let command = store::dispatch(CommandIntent::ApplyDnsSettings { patch });
                        // Unmounting a temporarily unauthorized form must not
                        // strand the page-owned busy flag.
                        page.run(|| {
                            spawn(async move {
                                if store::read(baseline).as_ref() == Some(&reviewed) {
                                    let _ = command.await;
                                }
                                busy.set(false);
                            });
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
                    .disabled(move || !editable.get() || busy.get())
                    .on_press(move || {
                        if editable.get()
                            && let Some(form) =
                                seed.with_untracked(|s| s.active().map(|s| s.form.clone()))
                        {
                            draft.set(form);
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
    use infiltrator_contract::dns_hosts::DnsHostsProfile;
    use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
    use lurker_core_contract::page::PageData;

    fn seed() -> Baseline {
        let snapshot = fixture_snapshot();
        baseline(Some(&snapshot)).unwrap()
    }

    #[test]
    fn changed_fields_only_and_explicit_clear() {
        let mut seed = seed();
        seed.target.profile = Some("work".into());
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
    fn an_empty_hosts_payload_keeps_the_write_fence_but_cannot_suspend_the_draft() {
        let mut snapshot = fixture_snapshot();
        snapshot.core.identity = Some(CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new("resolver-test").unwrap(),
            None,
        ));
        let hosts = DnsHostsProfile {
            profile: "configuration-a".into(),
            entries: Vec::new(),
            legacy_entries: Vec::new(),
        };
        snapshot.dns_hosts = PageData::empty(hosts.clone());
        let empty = baseline(Some(&snapshot)).unwrap();
        assert!(!empty.can_suspend());
        let mut draft = empty.form.clone();
        draft.direct_nameserver = "192.0.2.53".into();
        assert_eq!(
            delta(&empty, &draft).unwrap().expected_profile.as_deref(),
            Some("configuration-a")
        );

        snapshot.dns_hosts = PageData::ready(hosts);
        let ready = baseline(Some(&snapshot)).unwrap();
        assert!(ready.can_suspend());
        let active = DraftSeed::Active(Box::new(empty.clone()));
        reseed(active.previous_for(&ready), &ready, &mut draft);
        assert_eq!(draft.direct_nameserver, "192.0.2.53");

        let suspended = DraftSeed::Suspended(Box::new(ready));
        assert!(suspended.previous_for(&empty).is_none());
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
        next.target.profile = Some("another".to_owned());
        reseed(Some(&first), &next, &mut draft);
        assert_eq!(draft, next.form);
    }
}
