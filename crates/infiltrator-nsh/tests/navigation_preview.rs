//! test-intent: behavior
//! The mounted desktop App's search entry, the window keymap, and input focus.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_core::{ROOT_ID, ViewKind};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, LayoutNode};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(3);
type Viewport = (f32, f32);
const VIEWPORTS: [Viewport; 2] = [(1180.0, 780.0), (720.0, 480.0)];
const OPEN: &str = "id:shell-navigation-search";
const PREVIEW: &str = "id:shell-navigation-preview";
const QUERY: &str = "id:shell-navigation-query";
const EMPTY: &str = "id:shell-navigation-empty";
const RULES_SEARCH: &str = "id:rules-search";
const PROFILES: &str = "id:shell-navigation-result-nav.profiles";
const RULES: &str = "id:shell-navigation-result-nav.rules";

struct Owner {
    snapshot: SurfaceSnapshot,
    reads: AtomicUsize,
    writes: AtomicUsize,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.snapshot.clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        Err(PortError::PermissionDenied(
            "synthetic owner is read-only".into(),
        ))
    }
}

fn mount(width: f32, height: f32) -> (Headless, Arc<Owner>) {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("the local navigation fixture has no real runtime"),
    );
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("navigation-preview-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(1));
    let owner = Arc::new(Owner {
        snapshot,
        reads: AtomicUsize::new(0),
        writes: AtomicUsize::new(0),
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    app.wait_until("synthetic owner was read", WAIT, |_| {
        owner.reads.load(Ordering::SeqCst) > 0
    })
    .unwrap();
    // Only resize once the desktop window owns the rendered workspace;
    // the first open can otherwise replace the hidden host's viewport.
    assert!(app.window_state("main").unwrap().unwrap().visible);
    app.set_viewport(Size {
        width: px(width),
        height: px(height),
    })
    .unwrap();
    app.wait_until(
        "the owner window reaches the requested layout",
        WAIT,
        |screen| workspace_window(&screen.layout_nodes()).map(size_of) == Some((width, height)),
    )
    .unwrap();
    (app, owner)
}

fn window_above<'a>(nodes: &'a [LayoutNode], node: &'a LayoutNode) -> Option<&'a LayoutNode> {
    let mut root = node;
    while root.parent != ROOT_ID {
        root = nodes.iter().find(|parent| parent.id == root.parent)?;
    }
    (root.id != node.id && !root.hidden).then_some(root)
}

fn workspace_window(nodes: &[LayoutNode]) -> Option<&LayoutNode> {
    let workspace = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("shell-workspace") && !node.hidden)?;
    window_above(nodes, workspace)
}

fn size_of(node: &LayoutNode) -> Viewport {
    (node.bounds.size.width.0, node.bounds.size.height.0)
}

fn measured_layout(app: &Headless, requested: Viewport) -> (Viewport, Viewport, Viewport) {
    let nodes = app.screen().layout_nodes();
    let window = workspace_window(&nodes).expect("a rendered window outside shell-workspace");
    let modal = nodes
        .iter()
        .find(|node| {
            node.test_id.as_deref() == Some("shell-navigation-preview")
                && node.kind == ViewKind::Modal
                && !node.hidden
        })
        .expect("the mounted navigation preview's outer modal frame");
    assert_eq!(
        window_above(&nodes, modal).map(|node| node.id),
        Some(window.id),
        "the preview and workspace must belong to the same mounted window"
    );
    (requested, size_of(window), size_of(modal))
}

fn assert_viewports(measured: &[(Viewport, Viewport, Viewport)]) {
    assert_eq!(
        measured,
        &VIEWPORTS.map(|size| (size, size, size)),
        "actual layout points for (requested, outer owner window, outer preview modal)"
    );
}

fn shown(app: &Headless, selector: &str) -> bool {
    app.screen().matches(selector).unwrap()
}

fn dismiss_with_escape(app: &mut Headless) {
    app.press_key("Escape").unwrap();
    // NSH can give the first Escape to a focused input, before the
    // dialog receives it. Never bypass the widget by invoking on_cancel.
    if shown(app, PREVIEW) {
        app.press_key("Escape").unwrap();
    }
    app.wait_for_gone(PREVIEW, WAIT).unwrap();
}

fn search_button_background(app: &Headless) -> Option<u32> {
    app.screen()
        .view_style(OPEN)
        .unwrap()
        .unwrap()
        .background_color
}

#[test]
fn cold_window_opens_local_navigation_preview_at_both_widths() {
    let mut measured = Vec::new();
    for (width, height) in VIEWPORTS {
        let (mut app, owner) = mount(width, height);
        for key in ["k", "Ctrl+Shift+k", "Ctrl+Alt+k"] {
            app.press_key(key).unwrap();
            assert!(!shown(&app, PREVIEW), "{key} opened a preview");
        }

        // This is a cold window. Do not click, Tab or construct the dialog
        // in the fixture before sending the real window shortcut.
        app.press_key("Ctrl+k").unwrap();
        assert!(
            app.wait_for_within(PREVIEW, WAIT).is_ok(),
            "Ctrl+K opened no mounted navigation preview at {width}×{height}"
        );
        app.wait_for(QUERY).unwrap();
        measured.push(measured_layout(&app, (width, height)));
        app.wait_for(PROFILES).unwrap();
        app.wait_for(RULES).unwrap();

        // Type the first key without using a selector that would focus the field.
        app.press_key("g").unwrap();
        assert_eq!(app.screen().input_text(QUERY).unwrap(), Some("g"));
        app.type_text(QUERY, "o to profiles").unwrap();
        app.wait_for("text:Go to Profiles").unwrap();
        app.wait_for_gone(RULES, WAIT).unwrap();
        assert!(app.screen().press_target(PROFILES).unwrap().is_some());

        app.type_text(QUERY, " zz-no-page").unwrap();
        app.wait_for(EMPTY).unwrap();
        app.wait_for_gone(PROFILES, WAIT).unwrap();
        dismiss_with_escape(&mut app);

        app.wait_for(&format!("{OPEN} >> text:Search pages"))
            .unwrap();
        app.press(OPEN).unwrap();
        app.wait_for(PREVIEW).unwrap();
        app.wait_for(QUERY).unwrap();
        assert_eq!(app.screen().input_text(QUERY).unwrap(), Some(""));
        dismiss_with_escape(&mut app);

        let idle = search_button_background(&app);
        assert!(
            (0..64).any(|_| {
                app.press_key("Tab").unwrap();
                search_button_background(&app) != idle
            }),
            "the visible Search button is not reachable by Tab"
        );
        app.press_key("Enter").unwrap();
        app.wait_for(PREVIEW).unwrap();
        dismiss_with_escape(&mut app);
        app.press_key("Enter").unwrap();
        app.wait_for(PREVIEW).unwrap();
        dismiss_with_escape(&mut app);

        assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
    }
    assert_viewports(&measured);
}

#[test]
fn the_window_shortcut_does_not_steal_rules_text_or_synthetic_preedit() {
    let (mut app, owner) = mount(1180.0, 780.0);
    app.press("id:shell-side-rules").unwrap();
    app.wait_for(RULES_SEARCH).unwrap();
    app.type_text(RULES_SEARCH, "a").unwrap();
    app.press_key("Ctrl+k").unwrap();
    assert!(!shown(&app, PREVIEW));
    assert_eq!(app.screen().input_text(RULES_SEARCH).unwrap(), Some("a"));
    app.press_key("Ctrl+a").unwrap();
    app.press_key("b").unwrap();
    assert_eq!(app.screen().input_text(RULES_SEARCH).unwrap(), Some("b"));

    // Inject a marked preedit into the real field's native-input simulation.
    // If the shortcut moves focus or discards composition, Escape blurs the
    // now non-composing field and the next key cannot append there.
    app.compose(RULES_SEARCH, "gui").unwrap();
    app.press_key("Ctrl+k").unwrap();
    assert!(!shown(&app, PREVIEW));
    assert_eq!(app.screen().input_text(RULES_SEARCH).unwrap(), Some("b"));
    app.press_key("Escape").unwrap();
    app.press_key("c").unwrap();
    assert_eq!(app.screen().input_text(RULES_SEARCH).unwrap(), Some("bc"));
    app.compose(RULES_SEARCH, "").unwrap();
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn navigation_results_open_real_pages_by_keyboard_and_pointer_without_owner_writes() {
    let mut measured = Vec::new();
    for (width, height) in VIEWPORTS {
        let (mut app, owner) = mount(width, height);
        app.press("id:shell-side-rules").unwrap();
        app.wait_for(RULES_SEARCH).unwrap();
        app.type_text(RULES_SEARCH, "cedar").unwrap();

        // A deliberate click can open Search even when a draft is focused.
        app.press(OPEN).unwrap();
        app.wait_for(QUERY).unwrap();
        measured.push(measured_layout(&app, (width, height)));
        app.type_text(QUERY, "Restart Core Service").unwrap();
        app.wait_for(EMPTY).unwrap();
        app.press_key("Ctrl+a").unwrap();
        app.type_text(QUERY, "Go to Logs").unwrap();
        app.wait_for("id:shell-navigation-result-nav.logs").unwrap();

        // Really press the focused result; do not invoke a route or callback
        // from the harness. In the read-only baseline Tab reaches Close.
        app.press_key("Tab").unwrap();
        app.press_key("Enter").unwrap();
        assert!(
            app.wait_for_within("id:log-viewport", WAIT).is_ok(),
            "the visible Logs result did not open its real page at {width}×{height}"
        );
        app.wait_for_gone(PREVIEW, WAIT).unwrap();
        app.wait_for_gone(RULES_SEARCH, WAIT).unwrap();

        // The route stack, not the modal, owns Back. Keep the previous Rules
        // draft and return focus to the shell Search button that opened Logs.
        app.press_key("Alt+Left").unwrap();
        app.wait_for(RULES_SEARCH).unwrap();
        assert_eq!(
            app.screen().input_text(RULES_SEARCH).unwrap(),
            Some("cedar")
        );
        app.press_key("Enter").unwrap();
        app.wait_for(QUERY).unwrap();

        app.type_text(QUERY, "Go to Profiles").unwrap();
        app.wait_for(PROFILES).unwrap();
        app.press(PROFILES).unwrap();
        app.wait_for("id:profiles-catalog-summary").unwrap();
        app.wait_for_gone(PREVIEW, WAIT).unwrap();
        assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
    }
    assert_viewports(&measured);
}
