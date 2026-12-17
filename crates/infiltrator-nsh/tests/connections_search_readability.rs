//! test-intent: behavior
//! Mount the real Connections search with an observed, empty read-only feed.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{ConnectionsPageSnapshot, SurfaceSnapshot};
use infiltrator_contract::theme::{SystemAppearance, ThemePreference, ThemeSkin};
use infiltrator_contract::theme_palette::{ResolvedThemePalette, SystemDynamicColor};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Points;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::{Size, px};
use nsh_core::{Hsla, Rgba};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const TARGET: &str = "id:shell-side-connections";
const PROMPT: &str = "text:Search connections by domain, IP or process";
const INPUT: &str = "id:connections-search";
const LABEL: &str = "Search connections";
const LABEL_TEXT: &str = "text:Search connections";
const LABEL_SELECTOR: &str = "label:Search connections";
const FEED: &str = "id:connections-feed-toggle";
const COUNT: &str = "text:Showing 0 of 0 connections";
const WAIT: Duration = Duration::from_secs(5);

struct Owner {
    snapshot: SurfaceSnapshot,
    writes: AtomicUsize,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        Err(PortError::Failed("test-only read-only owner".into()))
    }
}

fn mount(skin: ThemeSkin, viewport: Size<Points>) -> (Headless, Arc<Owner>, Rgba) {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("test-only Connections fixture"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.theme_readback = ResolvedThemePalette::resolve(
        ThemePreference::Fixed(skin),
        SystemAppearance::Unobserved,
        SystemDynamicColor::Unobserved,
    );
    let color = snapshot.theme_readback.palette.core.card;
    let card = Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    };
    snapshot.pages.connections = PageData::empty(ConnectionsPageSnapshot {
        total_connections: 0,
        total_upload_bytes: 0,
        total_download_bytes: 0,
        connections: Vec::new(),
    });
    let owner = Arc::new(Owner {
        snapshot,
        writes: AtomicUsize::new(0),
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.viewport = Size {
        width: px(1180.0),
        height: px(780.0),
    };
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for(TARGET).unwrap();
    app.press(TARGET).unwrap();
    app.wait_for(PROMPT).unwrap();
    app.wait_for(FEED).unwrap();
    app.set_viewport(viewport).unwrap();
    app.wait_until(
        "actual desktop layout reached requested viewport",
        WAIT,
        |screen| {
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
            root.bounds.size == viewport
        },
    )
    .unwrap();
    let _ = app.settle();
    (app, owner, card)
}

#[test]
fn mounted_connections_search_has_paired_paint_a_unique_name_and_read_only_pause() {
    for (skin, width, height) in [
        (ThemeSkin::Dark, 1180.0, 780.0),
        (ThemeSkin::Light, 720.0, 480.0),
    ] {
        let viewport = Size {
            width: px(width),
            height: px(height),
        };
        let (mut app, owner, card) = mount(skin, viewport);
        // Use the pre-existing placeholder first: the baseline must reach
        // the mounted input's paint assertion before any new selector.
        let background = app
            .screen()
            .view_style(PROMPT)
            .unwrap()
            .unwrap()
            .background_color;
        assert_eq!(
            background,
            Some(u32::from(card)),
            "{skin:?}: paired background on the actual Connections search"
        );
        let control = app.screen().accessibility(Some(INPUT)).unwrap().unwrap();
        assert_eq!(control.name, LABEL);
        assert_eq!(app.screen().input_text(LABEL_SELECTOR).unwrap(), Some(""));
        let field_position = app.screen().layout(INPUT).unwrap().unwrap();
        let label_position = app.screen().layout(LABEL_TEXT).unwrap().unwrap();
        assert!(!field_position.hidden && !field_position.clipped);
        assert!(
            !label_position.hidden
                && label_position.bounds.origin.y < field_position.bounds.origin.y
        );
        let ink = app.screen().span_style(LABEL_TEXT).unwrap().color;
        assert!(Hsla::from(ink).contrast_ratio(Hsla::from(card)) >= 4.5);

        // The native renderer's placeholder, input ink and focus rim are
        // measured visually separately. Here the same field is operable.
        app.type_text(LABEL_SELECTOR, "west").unwrap();
        app.wait_for(COUNT).unwrap();
        app.press(FEED).unwrap();
        app.wait_for("text:Resume").unwrap();
        assert!(!app.screen().enabled(INPUT).unwrap());
        assert!(app.screen().matches(COUNT).unwrap());
        app.press(FEED).unwrap();
        app.wait_for("text:Pause").unwrap();
        assert!(app.screen().enabled(INPUT).unwrap());
        assert_eq!(app.screen().input_text(INPUT).unwrap(), Some("west"));
        assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
    }
}
