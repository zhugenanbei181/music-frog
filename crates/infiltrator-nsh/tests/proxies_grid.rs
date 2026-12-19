//! test-intent: behavior
//! Exercise the real App's grid and member hits with a synthetic owner.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::responsive_viewport::{PAGE_PADDING_PX, SidebarForm};
use infiltrator_contract::shell_sidebar_preference::SidebarExpansionPreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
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
use lurker_core_contract::outbound::probe::OutboundSelectionIntent;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Bounds, Points, Size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, LayoutNode};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const MAIN: [&str; 5] = ["alpha", "beta", "gamma", "delta", "epsilon"];
const INITIAL_REVISION: u64 = 17;
type Selection = (CoreScope, SnapshotRevision, OutboundId);

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn inventory(scope: CoreScope, revision: u64, selected: OutboundId) -> OutboundInventorySnapshot {
    let collection = |group, names: &[&str], selected| OutboundSelectionSet {
        id: outbound(group),
        member_ids: names.iter().copied().map(outbound).collect(),
        availability: SelectionAvailability::Selectable,
        selection: OutboundSelectionState::Ready { selected },
        hidden: Default::default(),
        preferred: Default::default(),
    };
    OutboundInventorySnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries: [
                ("main", "Main"),
                ("fallback", "Fallback"),
                ("alpha", "Alpha"),
                ("beta", "Beta"),
                ("gamma", "Gamma"),
                ("delta", "Delta"),
                (
                    "epsilon",
                    "LongUnbrokenNodeLabelLongUnbrokenNodeLabelLongUnbrokenNodeLabel",
                ),
                ("backup", "Backup"),
            ]
            .into_iter()
            .map(|(id, label)| OutboundSnapshot {
                id: outbound(id),
                display_name: Some(label.into()),
            })
            .collect(),
            collections: vec![
                collection("main", &MAIN, selected),
                collection("fallback", &["backup"], outbound("backup")),
            ],
        },
    )
    .unwrap()
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<Selection>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("proxy press bypassed its rendered scope");
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::SelectOutbound { request } = intent else {
            panic!("unexpected command {intent:?}");
        };
        let mut snapshot = self.snapshot.lock().unwrap();
        let scope = snapshot.core.scope().unwrap();
        let current = snapshot.outbound_inventory.data.as_ref().unwrap();
        assert_eq!(rendered.as_ref(), Some(&scope));
        assert_eq!(request.expected_revision(), current.revision());
        assert_eq!(request.collection_id(), &outbound("main"));
        let OutboundSelectionIntent::Select(node) = request.intent() else {
            panic!("expected an explicit node selection");
        };
        self.submitted
            .lock()
            .unwrap()
            .push((scope.clone(), current.revision(), node.clone()));
        let observed = inventory(scope, current.revision().value() + 1, node.clone());
        snapshot.outbound_inventory = PageData::ready(observed.clone());
        snapshot.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision),
            output: Box::new(CommandOutput::OutboundInventory(observed)),
        })
    }
}

impl Owner {
    fn set_layout(&self, layout: OutboundLayout, revision: u64) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.outbound_ui_preferences = PageData::ready(
            OutboundUiPreferencesSnapshot::new(
                snapshot.core.scope().unwrap(),
                SnapshotRevision::new(revision),
                OutboundUiPreferencesValues {
                    layout,
                    ..Default::default()
                },
            )
            .unwrap(),
        );
        snapshot.revision += 1;
    }

    fn collapse_sidebar(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.pages.settings = PageData::ready(SettingsPageSnapshot {
            close_to_tray: None,
            notifications_enabled: None,
            language: "zh-CN".into(),
            theme: "system".into(),
            autostart: None,
            system_proxy: false,
            lan_sharing: None,
            lan_security: None,
            ipv6_routing: None,
            pac: Default::default(),
            tun_enabled: None,
            tun_stack: None,
            tun_auto_route: None,
            tun_strict_route: None,
            controller_port: None,
            controller_revision: 0,
            log_level: None,
            core_channel: String::new(),
            mini_hud: Default::default(),
            refresh_current_profile_on_start: false,
            custom_accent_color: None,
            tray_icon_color_mode: Default::default(),
            sidebar_expansion: SidebarExpansionPreference::Collapsed,
            connection_view: Default::default(),
            core_channel_selection: None,
            webdav_credentials: None,
        });
        snapshot.revision += 1;
    }
}

fn owner_fixture() -> (Arc<Owner>, CoreScope) {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic grid owner"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("proxy-grid-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(42));
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(inventory(
        scope.clone(),
        INITIAL_REVISION,
        outbound("alpha"),
    ));
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    });
    owner.set_layout(OutboundLayout::Grid, 11);
    (owner, scope)
}

fn bounds(nodes: &[LayoutNode], id: &str) -> Option<Bounds<Points>> {
    nodes
        .iter()
        .find(|node| !node.hidden && node.test_id.as_deref() == Some(id))
        .map(|node| node.bounds)
}

#[derive(Debug)]
struct GridGeometry {
    body: Bounds<Points>,
    cards: Vec<Bounds<Points>>,
    buttons: Vec<Bounds<Points>>,
    fallback_title: Bounds<Points>,
    fallback_member: Bounds<Points>,
}

impl GridGeometry {
    fn collect(nodes: &[LayoutNode]) -> Option<Self> {
        Some(Self {
            body: bounds(nodes, "proxies-rows")?,
            cards: MAIN
                .iter()
                .map(|node| bounds(nodes, &format!("proxies-member-main-{node}")))
                .collect::<Option<_>>()?,
            buttons: MAIN
                .iter()
                .map(|node| bounds(nodes, &format!("proxies-select-main-{node}")))
                .collect::<Option<_>>()?,
            fallback_title: bounds(nodes, "proxies-group-title-fallback")?,
            fallback_member: bounds(nodes, "proxies-member-fallback-backup")?,
        })
    }

    fn matches(&self, window: u16, form: SidebarForm, columns: usize) -> bool {
        let left = f32::from(form.width_px().unwrap_or_default() + PAGE_PADDING_PX);
        let right = f32::from(window - PAGE_PADDING_PX);
        let close = |a: f32, b: f32| (a - b).abs() <= 1.0;
        close(self.body.origin.x.0, left)
            && close(self.body.size.width.0, right - left)
            && close(self.cards[0].origin.x.0, left)
            && close(
                self.cards[columns - 1].origin.x.0 + self.cards[columns - 1].size.width.0,
                right,
            )
            && self.cards.iter().enumerate().all(|(ix, card)| {
                let first_on_row = &self.cards[ix / columns * columns];
                let same_column = &self.cards[ix % columns];
                let button = &self.buttons[ix];
                close(card.origin.y.0, first_on_row.origin.y.0)
                    && close(card.origin.x.0, same_column.origin.x.0)
                    && close(card.size.width.0, self.cards[0].size.width.0)
                    && (ix < columns || self.cards[ix - columns].origin.y.0 < card.origin.y.0)
                    && (ix % columns == 0
                        || self.cards[ix - 1].origin.x.0 + self.cards[ix - 1].size.width.0
                            < card.origin.x.0)
                    && button.origin.x.0 >= card.origin.x.0 - 1.0
                    && button.origin.x.0 + button.size.width.0
                        <= card.origin.x.0 + card.size.width.0 + 1.0
            })
            && self.fallback_title.origin.y.0 > self.cards[MAIN.len() - 1].origin.y.0
            && self.fallback_member.origin.y.0 > self.fallback_title.origin.y.0
            && close(self.fallback_member.origin.x.0, left)
    }
}

fn wait_layout(app: &mut Headless, width: u16, form: SidebarForm, columns: usize) {
    app.wait_until("the grid fits the actual page body", WAIT, |screen| {
        GridGeometry::collect(&screen.layout_nodes())
            .is_some_and(|geometry| geometry.matches(width, form, columns))
    })
    .unwrap_or_else(|error| {
        panic!(
            "{width}pt / {form:?} / {columns} columns: {error}\n{:#?}",
            GridGeometry::collect(&app.screen().layout_nodes())
        )
    });
}

fn resize(app: &mut Headless, width: u16) {
    app.set_viewport(Size {
        width: px(f32::from(width)),
        height: px(1080.),
    })
    .unwrap();
}

fn select(app: &mut Headless, id: &str) {
    let selector = format!("id:proxies-select-main-{id}");
    app.press(&selector).unwrap();
    app.wait_until("owner-confirmed member is selected", WAIT, |screen| {
        screen.selected(&selector).unwrap_or(false)
    })
    .unwrap();
}

#[test]
fn mounted_proxy_grid_reflows_with_the_body_and_keeps_member_hits_scoped() {
    let (owner, scope) = owner_fixture();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    resize(&mut app, 390);
    let entry = "id:shell-dock-proxies";
    app.wait_for(entry).unwrap();
    app.press(entry).unwrap();
    wait_layout(&mut app, 390, SidebarForm::BottomNav, 1);
    select(&mut app, "beta");

    resize(&mut app, 720);
    wait_layout(&mut app, 720, SidebarForm::Rail, 3);
    select(&mut app, "gamma");

    resize(&mut app, 980);
    wait_layout(&mut app, 980, SidebarForm::Standard, 3);
    select(&mut app, "alpha");

    // Same window and tier. Only actual page-body width changes.
    owner.collapse_sidebar();
    wait_layout(&mut app, 980, SidebarForm::Rail, 4);
    select(&mut app, "delta");

    owner.set_layout(OutboundLayout::CompactList, 12);
    wait_layout(&mut app, 980, SidebarForm::Rail, 1);
    assert!(
        app.screen()
            .selected("id:proxies-select-main-delta")
            .unwrap()
    );
    assert_eq!(
        *owner.submitted.lock().unwrap(),
        ["beta", "gamma", "alpha", "delta"]
            .into_iter()
            .enumerate()
            .map(|(offset, id)| {
                (
                    scope.clone(),
                    SnapshotRevision::new(INITIAL_REVISION + offset as u64),
                    outbound(id),
                )
            })
            .collect::<Vec<_>>()
    );
}
