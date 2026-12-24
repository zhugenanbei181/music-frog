//! test-intent: behavior
//! Mount the real NSH connections route against a read-only in-memory owner.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ConnectionSnapshot, ConnectionsPageSnapshot, SurfaceSnapshot,
};
use infiltrator_domain::connection_view::display_endpoint;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::{Size, px};
use nsh_core::{AttributedText, Hsla};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TARGET: &str = "id:connections-row-west-wanted";
const WRONG_PORT: &str = "id:connections-row-west-other-port";
const WRONG_HOST: &str = "id:connections-row-east-same-port";
const PRINTED_ENDPOINT: &str = "west.fixture.test:8443";
const SEARCH: &str = "text:按域名/IP/进程即时搜索连接";
const FEED: &str = "id:connections-feed-toggle";
const WAIT: Duration = Duration::from_secs(5);
static MOUNT: Mutex<()> = Mutex::new(());

struct ReadOnlyOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    last_read: AtomicU64,
    writes: AtomicUsize,
}

#[async_trait]
impl NshHost for ReadOnlyOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        self.last_read.store(snapshot.revision, Ordering::SeqCst);
        Ok(snapshot)
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        Err(PortError::Failed(format!(
            "unexpected search command: {intent:?}"
        )))
    }
}

fn observed_connection(id: &str, host: &str, destination_port: &str) -> ConnectionSnapshot {
    ConnectionSnapshot {
        id: id.into(),
        start: "2026-12-16T05:00:00Z".into(),
        destination_host: host.into(),
        // This is the same distinction the production owner publishes:
        // the displayed endpoint includes the port; the structured host doesn't.
        host: display_endpoint(host, destination_port),
        process: String::new(),
        rule: String::new(),
        rule_payload: String::new(),
        chain: "DIRECT".into(),
        chains: vec!["DIRECT".into()],
        network: "tcp".into(),
        source_ip: "192.0.2.32".into(),
        source_port: "51000".into(),
        destination_ip: String::new(),
        destination_port: destination_port.into(),
        destination_geo_ip: None,
        destination_ip_asn: String::new(),
        rate_observation: Default::default(),
        upload_bps: 0.0,
        download_bps: 0.0,
        upload_total: 0,
        download_total: 0,
    }
}

fn read_only_owner() -> Arc<ReadOnlyOwner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("isolated connection search fixture"),
    );
    snapshot.revision = 1;
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("connection-search-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 1;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
    snapshot.pages.connections = PageData::ready(ConnectionsPageSnapshot {
        total_connections: 3,
        total_upload_bytes: 0,
        total_download_bytes: 0,
        connections: vec![
            observed_connection("west-wanted", "west.fixture.test", "8443"),
            observed_connection("west-other-port", "west.fixture.test", "9443"),
            observed_connection("east-same-port", "east.fixture.test", "8443"),
        ],
    });
    Arc::new(ReadOnlyOwner {
        snapshot: Mutex::new(snapshot),
        last_read: AtomicU64::new(0),
        writes: AtomicUsize::new(0),
    })
}

fn mounted_connections(owner: Arc<ReadOnlyOwner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(900.0),
    })
    .unwrap();
    app.wait_for("连接审计").unwrap();
    app.press("连接审计").unwrap();
    app.wait_for("id:connections-viewport").unwrap();
    for row in [TARGET, WRONG_PORT, WRONG_HOST] {
        app.wait_for(row).unwrap();
    }
    app
}

#[test]
fn mounted_connections_find_the_complete_displayed_endpoint_without_matching_its_halves() {
    let _mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
    let owner = read_only_owner();
    let mut app = mounted_connections(owner.clone());
    assert!(
        app.screen()
            .accessibility(Some(TARGET))
            .unwrap()
            .unwrap()
            .name
            .contains(PRINTED_ENDPOINT),
        "the complete endpoint must be visible before typing its search"
    );

    // Select the empty field by its existing placeholder and use its real
    // keyboard path, so this very test can fail on the unmodified product.
    app.type_text(SEARCH, " WeSt.FIXTURE.TEST:8443 ").unwrap();
    app.wait_until(
        "one live row matching the complete displayed endpoint",
        Duration::from_secs(3),
        |screen| {
            screen.matches("text:显示 1 / 3 条连接").unwrap()
                && screen.matches(TARGET).unwrap()
                && !screen.matches(WRONG_PORT).unwrap()
                && !screen.matches(WRONG_HOST).unwrap()
        },
    )
    .unwrap();
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
}

const MARK: &str = "est.fixture.test:8443";
const QUERY: &str = " eST.FiXTUrE.TeST:8443 ";
const OLD_HOST: &str = "前置🧭-west.fixture.test";
const NEW_HOST: &str = "different🛰️-prefix-west.fixture.test";
const SYNTHETIC_PROCESS: &str = "/fixture/privacy-probe/client.exe";
const HIDDEN_RULE_PAYLOAD: &str = "sentinel-hidden-fixture-rule-tail";
const HIDDEN_ONLY_QUERY: &str = " HiDDEN-FIXTURE-RULE ";

/// The endpoint headline is its own text node; the process is a separate
/// field, so the headline is the displayed endpoint alone.
fn headline(host: &str) -> String {
    display_endpoint(host, "8443")
}

fn mounted_headline(app: &Headless, expected: &str) -> Arc<AttributedText> {
    let test_id = TARGET.strip_prefix("id:").unwrap();
    app.screen()
        .layout_nodes()
        .into_iter()
        .filter(|node| !node.hidden && node.bounds.size.width.0 > 0.0)
        .find_map(|node| {
            if node.test_id.as_deref() != Some(test_id) {
                return None;
            }
            node.text.map(|layout| layout.text)
        })
        .filter(|text| text.text == expected)
        .unwrap_or_else(|| panic!("the original connection headline must be mounted: {expected:?}"))
}

fn assert_plain(text: &AttributedText) {
    assert!(!text.spans.is_empty());
    assert!(
        text.spans
            .iter()
            .all(|span| { !span.style.decoration.underline && span.style.background.is_none() })
    );
}

fn assert_exact_endpoint_mark(app: &Headless, expected: &str) {
    let text = mounted_headline(app, expected);
    let units: Vec<_> = text.text.encode_utf16().collect();
    let mark_at = expected.find(MARK).unwrap();
    let start = expected[..mark_at].encode_utf16().count();
    let end = start + MARK.encode_utf16().count();
    let marked: Vec<_> = text
        .spans
        .iter()
        .filter(|span| span.style.decoration.underline)
        .map(|span| {
            let range = span.start as usize..span.end as usize;
            (range.clone(), String::from_utf16(&units[range]).unwrap())
        })
        .collect();
    assert_eq!(
        marked,
        [(start..end, MARK.to_owned())],
        "the filtered row must mark the exact substring of the original visible endpoint"
    );
    for span in &text.spans {
        assert_eq!(
            span.style.decoration.underline,
            span.style.background.is_some()
        );
        if let Some(background) = span.style.background {
            let contrast =
                Hsla::from(span.style.color).contrast_ratio(Hsla::from(background.color));
            assert!(contrast >= 4.5, "marked endpoint contrast: {contrast:.2}:1");
        }
    }
    assert_eq!(
        app.screen()
            .accessibility(Some(TARGET))
            .unwrap()
            .unwrap()
            .name,
        expected,
        "rich text must preserve the accessible headline and not announce match metadata"
    );
}

fn one_target(app: &mut Headless) {
    app.wait_until(
        "only the original matching connection row",
        WAIT,
        |screen| {
            screen.matches("text:显示 1 / 3 条连接").unwrap()
                && screen.matches(TARGET).unwrap()
                && !screen.matches(WRONG_PORT).unwrap()
                && !screen.matches(WRONG_HOST).unwrap()
        },
    )
    .unwrap();
}

fn prepared_highlight_owner() -> Arc<ReadOnlyOwner> {
    let owner = read_only_owner();
    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        let target = &mut snapshot
            .pages
            .connections
            .data
            .as_mut()
            .unwrap()
            .connections[0];
        target.destination_host = OLD_HOST.into();
        target.host = display_endpoint(OLD_HOST, "8443");
        target.process = SYNTHETIC_PROCESS.into();
        target.rule_payload = HIDDEN_RULE_PAYLOAD.into();
    }
    owner
}

#[test]
fn mounted_connection_search_marks_only_the_original_visible_endpoint() {
    let _mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
    let owner = prepared_highlight_owner();
    let old = headline(OLD_HOST);
    let mut app = mounted_connections(owner.clone());
    assert_plain(&mounted_headline(&app, &old));
    app.type_text(SEARCH, QUERY).unwrap();
    one_target(&mut app);
    // Old paint reaches this exact mounted assertion: matching and filtering
    // already work. A Unicode prefix and a process suffix remain untouched.
    assert_exact_endpoint_mark(&app, &old);

    app.press(FEED).unwrap();
    app.wait_for("text:继续").unwrap();
    let fresh_revision = {
        let mut snapshot = owner.snapshot.lock().unwrap();
        let target = &mut snapshot
            .pages
            .connections
            .data
            .as_mut()
            .unwrap()
            .connections[0];
        target.destination_host = NEW_HOST.into();
        target.host = display_endpoint(NEW_HOST, "8443");
        target.start = "2026-12-16T05:01:00Z".into();
        snapshot.revision += 1;
        snapshot.revision
    };
    // Wait for a real read, not a new paint: the feed is deliberately frozen.
    let deadline = Instant::now() + WAIT;
    while owner.last_read.load(Ordering::SeqCst) != fresh_revision {
        assert!(
            Instant::now() < deadline,
            "the owner did not read the replacement"
        );
        app.next_change(Duration::from_millis(20)).unwrap();
    }
    let _ = app.settle();
    assert_exact_endpoint_mark(&app, &old);
    app.press(FEED).unwrap();
    let replacement = headline(NEW_HOST);
    app.wait_until("resumed connection shows the replacement", WAIT, |screen| {
        screen
            .accessibility(Some(TARGET))
            .unwrap()
            .is_some_and(|node| node.name == replacement)
    })
    .unwrap();
    assert_exact_endpoint_mark(&app, &replacement);

    app.clear(&format!("text:{}", QUERY.trim())).unwrap();
    app.wait_for(WRONG_PORT).unwrap();
    app.wait_for(WRONG_HOST).unwrap();
    assert_plain(&mounted_headline(&app, &replacement));
    app.type_text(SEARCH, "absent-fixture.invalid").unwrap();
    app.wait_for("text:显示 0 / 3 条连接").unwrap();
    app.wait_for_gone(TARGET, WAIT).unwrap();
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn metadata_only_connection_matches_do_not_echo_details_or_mark_the_headline() {
    let _mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
    let owner = prepared_highlight_owner();
    let old = headline(OLD_HOST);
    let mut app = mounted_connections(owner.clone());
    app.type_text(SEARCH, HIDDEN_ONLY_QUERY).unwrap();
    one_target(&mut app);
    assert_plain(&mounted_headline(&app, &old));
    assert!(
        app.screen()
            .layout_nodes()
            .into_iter()
            .filter(|node| !node.hidden)
            .filter_map(|node| node.text)
            .all(|text| !text.text.text.contains(HIDDEN_RULE_PAYLOAD)),
        "a hidden-only match must not disclose the unexpanded rule payload"
    );

    app.clear(&format!("text:{}", HIDDEN_ONLY_QUERY.trim()))
        .unwrap();
    app.type_text(SEARCH, "privacy-probe").unwrap();
    one_target(&mut app);
    assert_plain(&mounted_headline(&app, &old));
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
}
