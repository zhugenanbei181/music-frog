//! test-intent: behavior
//! Replay local text search on the mounted Proxies page; no network or probe.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::theme::{SystemAppearance, ThemePreference, ThemeSkin};
use infiltrator_contract::theme_palette::{ResolvedThemePalette, SystemDynamicColor};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::details::OutboundSnapshot;
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundInventorySnapshot, OutboundInventoryState, OutboundSelectionSet,
    OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundLayout, OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
};
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::Rgba;
use nsh_core::geometry::{Points, Size, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const COMPACT: Size<Points> = size(px(720.0), px(480.0));
const NAV: &str = "id:shell-side-proxies";
const SEARCH: &str = "id:proxies-search";
const SEARCH_PROMPT: &str = "Search groups or nodes…";
const GROUP: &str = "id:proxies-group-title-relay";
const CEDAR: &str = "id:proxies-member-relay-cedar";
const BIRCH: &str = "id:proxies-member-relay-birch";
const WILLOW: &str = "id:proxies-member-relay-willow";
const EMPTY: &str = "text:No matching nodes";
const GROUP_QUERY: &str = " aMbEr ReLaY ";

struct ReadOnlyOwner {
    snapshot: SurfaceSnapshot,
    reads: AtomicUsize,
    writes: AtomicUsize,
}

#[async_trait]
impl NshHost for ReadOnlyOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.snapshot.clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        Err(PortError::Failed(
            "synthetic read-only Proxies witness".into(),
        ))
    }
}

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn owner(skin: Option<ThemeSkin>) -> Arc<ReadOnlyOwner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic read-only Proxies witness"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("proxy-group-search-fixture").unwrap(),
        None,
    ));
    // A ready read model, not a running process. There are no latency facts
    // or probe settings, no endpoint addresses, and no command implementation.
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    if let Some(skin) = skin {
        snapshot.theme_readback = ResolvedThemePalette::resolve(
            ThemePreference::Fixed(skin),
            SystemAppearance::Unobserved,
            SystemDynamicColor::Unobserved,
        );
    }
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(
        OutboundInventorySnapshot::new(
            scope.clone(),
            SnapshotRevision::new(7),
            OutboundInventoryState::Ready {
                entries: [
                    ("relay", "Amber Relay"),
                    ("cedar", "Cedar"),
                    ("birch", "Birch"),
                    ("willow", "Willow"),
                ]
                .into_iter()
                .map(|(id, name)| OutboundSnapshot {
                    id: outbound(id),
                    display_name: Some(name.into()),
                })
                .collect(),
                collections: vec![OutboundSelectionSet {
                    id: outbound("relay"),
                    member_ids: ["cedar", "birch", "willow"]
                        .into_iter()
                        .map(outbound)
                        .collect(),
                    availability: SelectionAvailability::Selectable,
                    selection: OutboundSelectionState::Ready {
                        selected: outbound("cedar"),
                    },
                    hidden: Default::default(),
                    preferred: Default::default(),
                }],
            },
        )
        .unwrap(),
    );
    snapshot.outbound_ui_preferences = PageData::ready(
        OutboundUiPreferencesSnapshot::new(
            scope,
            SnapshotRevision::new(3),
            OutboundUiPreferencesValues {
                layout: OutboundLayout::Grid,
                ..Default::default()
            },
        )
        .unwrap(),
    );
    Arc::new(ReadOnlyOwner {
        snapshot,
        reads: AtomicUsize::new(0),
        writes: AtomicUsize::new(0),
    })
}

fn show_all(app: &mut Headless) {
    for row in [GROUP, CEDAR, BIRCH, WILLOW] {
        app.wait_for(row).unwrap();
    }
    assert!(!app.screen().matches(EMPTY).unwrap());
}

#[test]
fn mounted_proxy_search_finds_the_visible_group_name_without_hiding_its_members() {
    let owner = owner(None);
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = size(px(1180.0), px(780.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(NAV).unwrap();
    app.press(NAV).unwrap();
    app.wait_for(SEARCH).unwrap();
    app.set_viewport(COMPACT).unwrap();
    app.wait_until("actual compact desktop layout", WAIT, |screen| {
        let nodes = screen.layout_nodes();
        let Some(mut root) = nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some("shell-workspace"))
        else {
            return false;
        };
        while let Some(parent) = nodes.iter().find(|node| node.id == root.parent) {
            root = parent;
        }
        root.bounds.size == COMPACT
    })
    .unwrap();
    show_all(&mut app);
    app.wait_for("text:Amber Relay").unwrap();
    assert!(owner.reads.load(Ordering::SeqCst) > 0);
    assert!(!app.screen().matches("id:proxies-probe-all").unwrap());

    // Positive control: a member name matches just that member, and the
    // actual keyboard clear restores the same three observed members.
    app.type_text(SEARCH, "bIrCh").unwrap();
    app.wait_for(BIRCH).unwrap();
    app.wait_for_gone(CEDAR, WAIT).unwrap();
    app.wait_for_gone(WILLOW, WAIT).unwrap();
    app.clear(SEARCH).unwrap();
    show_all(&mut app);

    // This fixture is Ready, not merely unknown. A genuinely missing name
    // must give the honest no-match state, not a host request or blank page.
    app.type_text(SEARCH, "unmatched local fixture name")
        .unwrap();
    app.wait_for(EMPTY).unwrap();
    app.wait_for_gone(GROUP, WAIT).unwrap();
    app.clear(SEARCH).unwrap();
    show_all(&mut app);

    app.type_text(SEARCH, GROUP_QUERY).unwrap();
    let _ = app.settle();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some(GROUP_QUERY));
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
    let no_match = app.screen().matches(EMPTY).unwrap();
    let shown = [GROUP, CEDAR, BIRCH, WILLOW].map(|row| app.screen().matches(row).unwrap());
    assert!(
        !no_match && shown == [true; 4],
        "searching the observed group name must keep its original members (group/Cedar/Birch/Willow: {shown:?}; no-match shown: {no_match})"
    );
    app.clear(SEARCH).unwrap();
    show_all(&mut app);
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn mounted_proxy_search_pairs_the_active_theme_and_keeps_filtering_local() {
    for (skin, viewport) in [
        (ThemeSkin::Dark, COMPACT),
        (ThemeSkin::Light, size(px(1180.0), px(780.0))),
    ] {
        let owner = owner(Some(skin));
        let card = owner.snapshot.theme_readback.palette.core.card;
        let expected = u32::from(Rgba {
            r: card.r,
            g: card.g,
            b: card.b,
            a: card.a,
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.viewport = viewport;
        let mut app = Headless::start(config).unwrap();
        app.wait_for(NAV).unwrap();
        app.press(NAV).unwrap();
        app.wait_for(SEARCH).unwrap();
        show_all(&mut app);

        // The unchanged input id must reach the actual field's mounted paint,
        // not a new label or an implementation hook. Native paint separately
        // checks placeholder ink, typed ink and the keyboard focus outline.
        let screen = app.screen();
        let field = screen.layout(SEARCH).unwrap().unwrap();
        assert!(!field.hidden && !field.clipped);
        assert_eq!(
            screen.view_style(SEARCH).unwrap().unwrap().background_color,
            Some(expected),
            "{skin:?}: the mounted Proxies input should use the resolved card background"
        );
        assert_eq!(
            screen.accessibility(Some(SEARCH)).unwrap().unwrap().name,
            SEARCH_PROMPT
        );
        assert_eq!(screen.input_text(SEARCH).unwrap(), Some(""));

        app.type_text(SEARCH, "bIrCh").unwrap();
        app.wait_for(BIRCH).unwrap();
        app.wait_for_gone(CEDAR, WAIT).unwrap();
        app.wait_for_gone(WILLOW, WAIT).unwrap();
        assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("bIrCh"));
        app.clear(SEARCH).unwrap();
        show_all(&mut app);
        assert!(owner.reads.load(Ordering::SeqCst) > 0);
        assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
    }
}
