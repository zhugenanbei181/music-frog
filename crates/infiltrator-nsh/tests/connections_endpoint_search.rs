//! test-intent: behavior
//! Mount the real NSH connections route against an immutable in-memory owner.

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
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const TARGET: &str = "id:connections-row-west-wanted";
const WRONG_PORT: &str = "id:connections-row-west-other-port";
const WRONG_HOST: &str = "id:connections-row-east-same-port";
const PRINTED_ENDPOINT: &str = "west.fixture.test:8443";
const SEARCH: &str = "text:按域名/IP/进程即时搜索连接";

struct ReadOnlyOwner {
    snapshot: SurfaceSnapshot,
    writes: AtomicUsize,
}

#[async_trait]
impl NshHost for ReadOnlyOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.clone())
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
        snapshot,
        writes: AtomicUsize::new(0),
    })
}

#[test]
fn mounted_connections_find_the_complete_displayed_endpoint_without_matching_its_halves() {
    let owner = read_only_owner();
    queue_host(owner.clone());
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
