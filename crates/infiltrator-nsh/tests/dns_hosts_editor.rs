//! test-intent: behavior
//! Drive the mounted NSH Dns Hosts mappings editor against a synthetic
//! owner: drafts, validation, legacy migration, stale drafts and typed
//! ApplyDnsSettings writes. No real hosts file, resolver or network.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::dns_hosts::{DnsHostEntry, DnsHostsProfile};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const SETTINGS: &str = "id:shell-side-settings";
const DNS_LINK: &str = "id:settings-link-cmd_nav_dns";
const DNS_VIEWPORT: &str = "id:dns-viewport";
const OPEN: &str = "role:button[Edit Hosts mappings]";
const EDIT: &str = "role:button[Edit mapping]";
const DOMAIN: &str = "id:dns-host-domain";
const ADDRESS: &str = "id:dns-host-address";
const COMMIT: &str = "id:dns-host-commit";
const APPLY: &str = "id:dns-host-apply";
const CANCEL_DRAFT: &str = "role:button[Cancel and discard draft]";
const IMPORT_LEGACY: &str = "role:button[Preview legacy mappings]";
const SAVED: &str = "text:Hosts mapping matches the current config";
const PENDING: &str = "text:Unapplied Hosts changes";
const SUMMARY_ONE: &str = "text:Profile main: 1 addresses / 1 domains";
const SUMMARY_ZERO: &str = "text:Profile main: 0 addresses / 0 domains";
const UNOBSERVED: &str = "text:Hosts configuration has not been observed";

#[derive(Clone)]
enum Reply {
    Accept,
    Reject(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reply: Mutex<Reply>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

impl Owner {
    fn observe(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
    }

    fn accept(&self) {
        *self.reply.lock().unwrap() = Reply::Accept;
    }
}

fn entry(domain: &str, address: &str) -> DnsHostEntry {
    DnsHostEntry {
        domain: domain.into(),
        address: address.into(),
    }
}

fn profile(entries: &[(&str, &str)], legacy: &[(&str, &str)]) -> DnsHostsProfile {
    DnsHostsProfile {
        profile: "main".into(),
        entries: entries
            .iter()
            .map(|(domain, address)| entry(domain, address))
            .collect(),
        legacy_entries: legacy
            .iter()
            .map(|(domain, address)| entry(domain, address))
            .collect(),
    }
}

fn snapshot(hosts: PageData<DnsHostsProfile>) -> SurfaceSnapshot {
    let mut state = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic dns hosts fixture"),
    );
    state.failure = None;
    state.language_settings.preference = Some(LanguagePreference::English);
    state.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("dns-hosts-editor-fixture").unwrap(),
        None,
    ));
    state.core.lifecycle = CoreLifecycle::Running;
    state.core.failure = None;
    state.core.generation = 24;
    state.core.session_token = Some(SessionToken::new(5));
    state.dns_hosts = hosts;
    state.revision = 10;
    state
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("hosts writes must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted
            .lock()
            .unwrap()
            .push((scope.clone(), intent.clone()));
        let CommandIntent::ApplyDnsSettings { patch } = intent else {
            panic!("the hosts editor must only apply DNS settings, got {intent:?}");
        };
        if let Reply::Reject(failure) = &*self.reply.lock().unwrap() {
            return Err(PortError::Rejected(failure.clone()));
        }
        let mut state = self.snapshot.lock().unwrap();
        assert_eq!(scope, state.core.scope());
        let profile = state.dns_hosts.data.as_mut().unwrap();
        assert_eq!(
            patch.expected_profile.as_deref(),
            Some(profile.profile.as_str())
        );
        assert_eq!(patch.expected_hosts.as_ref(), Some(&profile.entries));
        profile.entries = if patch.clear_hosts {
            Vec::new()
        } else {
            patch.hosts.unwrap_or_default()
        };
        if patch.remove_legacy_hosts {
            profile.legacy_entries.clear();
        }
        state.revision += 1;
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn fixture(reply: Reply) -> Arc<Owner> {
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot(PageData::ready(profile(&[], &[])))),
        reply: Mutex::new(reply),
        submitted: Mutex::new(Vec::new()),
    })
}

fn fixture_with(hosts: PageData<DnsHostsProfile>) -> Arc<Owner> {
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot(hosts)),
        reply: Mutex::new(Reply::Accept),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(SETTINGS).unwrap();
    app.press(SETTINGS).unwrap();
    app.wait_for(DNS_LINK).unwrap();
    app.press(DNS_LINK).unwrap();
    app.wait_for(DNS_VIEWPORT).unwrap();
    app
}

fn reveal_in_scroll(app: &mut Headless, selector: &str) {
    let actual_layout = |screen: &Screen| {
        let id = screen.id(selector).unwrap();
        let nodes = screen.layout_nodes();
        let field = nodes.iter().find(|node| node.id == id).unwrap();
        let mut ancestor = field;
        while let Some(parent) = nodes.iter().find(|node| node.id == ancestor.parent) {
            if parent.scroll.is_some() {
                return (parent.id, parent.bounds, field.bounds.center());
            }
            ancestor = parent;
        }
        panic!("{selector} is not inside the real DNS scroll view");
    };
    let (scroll, viewport, center) = actual_layout(app.screen());
    if !viewport.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - viewport.center().y)
            .unwrap();
    }
    let (_, viewport, center) = actual_layout(app.screen());
    assert!(
        viewport.contains(&center),
        "{selector} center {center:?} is still outside DNS viewport {viewport:?}"
    );
}

fn press_visible(app: &mut Headless, selector: &str) {
    reveal_in_scroll(app, selector);
    app.press(selector).unwrap();
}

fn open_hosts(app: &mut Headless) {
    press_visible(app, OPEN);
    app.wait_for(DOMAIN).unwrap();
}

fn type_row(app: &mut Headless, domain: &str, address: &str) {
    reveal_in_scroll(app, DOMAIN);
    app.type_text(DOMAIN, domain).unwrap();
    reveal_in_scroll(app, ADDRESS);
    app.type_text(ADDRESS, address).unwrap();
    press_visible(app, COMMIT);
}

#[test]
fn mounted_hosts_editor_applies_an_added_mapping_through_the_owner() {
    let owner = fixture(Reply::Accept);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    app.wait_for(SUMMARY_ZERO).unwrap();
    open_hosts(&mut app);
    type_row(&mut app, "work.example", "192.0.2.1");
    app.wait_for("text:work.example → 192.0.2.1").unwrap();
    app.wait_for(PENDING).unwrap();

    press_visible(&mut app, APPLY);
    app.wait_until("the owner received the hosts write", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[0].0, Some(expected_scope));
        let CommandIntent::ApplyDnsSettings { patch } = &calls[0].1 else {
            panic!("expected ApplyDnsSettings");
        };
        assert_eq!(patch.expected_profile.as_deref(), Some("main"));
        assert_eq!(
            patch.hosts.as_deref(),
            Some(&[entry("work.example", "192.0.2.1")][..])
        );
    }
    app.wait_for(SUMMARY_ONE).unwrap();
    app.wait_for(SAVED).unwrap();
    app.wait_for("text:work.example → 192.0.2.1").unwrap();
}

#[test]
fn mounted_hosts_editor_edits_an_existing_mapping_through_the_owner() {
    let owner = fixture_with(PageData::ready(profile(
        &[("live.example", "192.0.2.1")],
        &[],
    )));
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    app.wait_for(SUMMARY_ONE).unwrap();
    open_hosts(&mut app);
    press_visible(&mut app, EDIT);
    assert_eq!(
        app.screen().input_text(DOMAIN).unwrap(),
        Some("live.example".into())
    );
    assert_eq!(
        app.screen().input_text(ADDRESS).unwrap(),
        Some("192.0.2.1".into())
    );

    reveal_in_scroll(&mut app, ADDRESS);
    app.clear(ADDRESS).unwrap();
    app.type_text(ADDRESS, "198.51.100.8").unwrap();
    press_visible(&mut app, COMMIT);
    app.wait_for("text:live.example → 198.51.100.8").unwrap();
    app.wait_for(PENDING).unwrap();

    press_visible(&mut app, APPLY);
    app.wait_until("the owner received the edited hosts write", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[0].0, Some(expected_scope));
        let CommandIntent::ApplyDnsSettings { patch } = &calls[0].1 else {
            panic!("expected ApplyDnsSettings");
        };
        assert_eq!(patch.expected_profile.as_deref(), Some("main"));
        assert_eq!(
            patch.expected_hosts.as_deref(),
            Some(&[entry("live.example", "192.0.2.1")][..])
        );
        assert_eq!(
            patch.hosts.as_deref(),
            Some(&[entry("live.example", "198.51.100.8")][..])
        );
    }
    app.wait_for(SUMMARY_ONE).unwrap();
    app.wait_for(SAVED).unwrap();
    app.wait_for("text:live.example → 198.51.100.8").unwrap();
}

#[test]
fn mounted_hosts_editor_cancel_discard_drops_the_draft_without_a_write() {
    let owner = fixture(Reply::Accept);
    let mut app = start(owner.clone());
    app.wait_for(SUMMARY_ZERO).unwrap();
    open_hosts(&mut app);
    type_row(&mut app, "draft.example", "192.0.2.9");
    app.wait_for("text:draft.example → 192.0.2.9").unwrap();
    app.wait_for(PENDING).unwrap();

    press_visible(&mut app, CANCEL_DRAFT);
    app.wait_for_gone(DOMAIN, WAIT).unwrap();
    app.wait_for(OPEN).unwrap();
    app.wait_for(SUMMARY_ZERO).unwrap();
    open_hosts(&mut app);
    assert!(
        !app.screen()
            .matches("text:draft.example → 192.0.2.9")
            .unwrap()
    );
    assert_eq!(app.screen().input_text(DOMAIN).unwrap(), Some(""));
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_hosts_editor_refusal_keeps_the_draft_for_a_retry() {
    let owner = fixture(Reply::Reject(Failure::new(
        ErrorCode::Network,
        "fixture hosts write refused",
        true,
    )));
    let mut app = start(owner.clone());
    app.wait_for(SUMMARY_ZERO).unwrap();
    open_hosts(&mut app);
    type_row(&mut app, "retry.example", "192.0.2.8");
    app.wait_for(PENDING).unwrap();

    press_visible(&mut app, APPLY);
    app.wait_until("the owner received the refused write", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    app.wait_for("text:Hosts operation cannot complete: fixture hosts write refused")
        .unwrap();
    assert!(
        app.screen()
            .matches("text:retry.example → 192.0.2.8")
            .unwrap()
    );

    owner.accept();
    press_visible(&mut app, APPLY);
    app.wait_until("the owner received the retried write", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    app.wait_for(SUMMARY_ONE).unwrap();
    app.wait_for(SAVED).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 2);
}

#[test]
fn mounted_hosts_editor_previews_and_migrates_preserved_legacy_mappings() {
    let owner = fixture_with(PageData::ready(profile(
        &[],
        &[("legacy.example", "198.51.100.9")],
    )));
    let mut app = start(owner.clone());
    app.wait_for(SUMMARY_ZERO).unwrap();
    open_hosts(&mut app);
    app.wait_for("text:Found 1 unapplied legacy mappings; import to preview")
        .unwrap();

    press_visible(&mut app, IMPORT_LEGACY);
    app.wait_for(
        "text:Previewing 1 legacy mappings; apply to migrate, or cancel to retain the original file",
    )
    .unwrap();
    app.wait_for("text:legacy.example → 198.51.100.9").unwrap();
    app.wait_for(PENDING).unwrap();

    press_visible(&mut app, APPLY);
    app.wait_until("the owner received the legacy migration", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        let CommandIntent::ApplyDnsSettings { patch } = &calls[0].1 else {
            panic!("expected ApplyDnsSettings");
        };
        assert!(patch.remove_legacy_hosts);
        assert_eq!(
            patch.hosts.as_deref(),
            Some(&[entry("legacy.example", "198.51.100.9")][..])
        );
    }
    app.wait_for(SUMMARY_ONE).unwrap();
    app.wait_for_gone("text:/legacy mappings/", WAIT).unwrap();
}

#[test]
fn mounted_hosts_editor_stale_readback_blocks_save_until_cancel_reviews_the_latest() {
    let owner = fixture_with(PageData::ready(profile(
        &[("old.example", "192.0.2.1")],
        &[],
    )));
    let mut app = start(owner.clone());
    app.wait_for(SUMMARY_ONE).unwrap();
    open_hosts(&mut app);
    type_row(&mut app, "draft.example", "192.0.2.9");
    app.wait_for(PENDING).unwrap();

    owner.observe(|state| {
        state.dns_hosts = PageData::ready(profile(&[("new.example", "198.51.100.7")], &[]));
        state.revision += 1;
    });
    app.run_for(Duration::from_millis(1200)).unwrap();
    app.wait_for(
        "text:Hosts operation cannot complete: configuration changed; cancel this draft to review the latest mappings",
    )
    .unwrap();
    reveal_in_scroll(&mut app, APPLY);
    assert!(app.press(APPLY).is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());

    press_visible(&mut app, CANCEL_DRAFT);
    app.wait_for(OPEN).unwrap();
    open_hosts(&mut app);
    app.wait_for("text:new.example → 198.51.100.7").unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_hosts_editor_empty_profile_offers_nothing_to_apply() {
    let owner = fixture(Reply::Accept);
    let mut app = start(owner.clone());
    app.wait_for(SUMMARY_ZERO).unwrap();
    open_hosts(&mut app);
    app.wait_for(SAVED).unwrap();
    reveal_in_scroll(&mut app, APPLY);
    assert!(app.press(APPLY).is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_hosts_editor_unobserved_unsupported_hosts_reports_the_owner_reason() {
    let owner = fixture_with(PageData::unavailable(Failure::unsupported(
        "hosts adapter unavailable",
    )));
    let mut app = start(owner.clone());
    app.wait_for(UNOBSERVED).unwrap();
    press_visible(&mut app, OPEN);
    app.wait_for("text:Hosts operation cannot complete: hosts adapter unavailable")
        .unwrap();
    reveal_in_scroll(&mut app, APPLY);
    assert!(app.press(APPLY).is_err());
    press_visible(&mut app, CANCEL_DRAFT);
    app.wait_for(OPEN).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}
