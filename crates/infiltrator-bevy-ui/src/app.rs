//! The app shell: left sidebar/rail/bottom-nav and content column composed with `bsn!`.
//! Seams: Responsive layout breakpoints (Compact, Medium, Expanded, Ultra), the
//! header theme toggle, AccessKit semantic nodes, and routing intent segment
//! control (BEVY-005).
//!
//! The sidebar column carries navigation and nothing else: the brand belongs
//! to the chrome bar, the rate/status/version facts to the dashboard, and the
//! appearance and density preferences to the Settings page.

#[path = "app_query_access.rs"]
pub mod query_access;
use self::query_access::{
    SyncResponsiveShellBottomNavsFilter, SyncResponsiveShellSidebarsFilter,
    SyncSafeAreaInsetsBottomNavsFilter, SyncSafeAreaInsetsChromeBarsFilter,
    SyncSafeAreaInsetsShellRootsFilter,
};

#[path = "shell_bidi.rs"]
pub mod shell_bidi;
#[path = "shell_focus.rs"]
pub mod shell_focus;

use crate::a11y::ShellA11yPlugin;
use crate::appearance::{
    PublishedThemeBaseline, SystemAppearance, ThemeMode, resolved_skin, sync_system_appearance,
    sync_theme_readback,
};
use crate::cadence::WindowCadenceState;
use crate::chrome::{
    ChromeSearchButton, ChromeTrafficCapsule, WindowChromePlugin, chrome_strip_height_px,
};
use crate::command::{CommandSinkHandle, UiCommand};
use crate::command_palette_shell::CommandPalettePlugin;
use crate::gesture::{GestureHostReport, ShellGesturePlugin};
use crate::host_capabilities::HostCapabilitiesPlugin;
use crate::ime::ShellImePlugin;
use crate::lifecycle::HostLifecyclePlugin;
use crate::localization::LocalizationPlugin;
use crate::mini_hud_shell::MiniHudPlugin;
use crate::pages::globe::GlobeSectionSlot;
use crate::pages::overview::{OverviewCardMoveControls, OverviewTrafficDetailSection};
use crate::pages::overview_speedtest::OverviewSpeedtestSection;
use crate::pages::profiles_editor::ProfilesEditorPlugin;
use crate::pages::profiles_editor_panes_sync::ProfilesEditorPanesPlugin;
use crate::route::{ActiveRoute, NavigateBack, NavigateForward, Route, RouteChanged};
use crate::shell_rail::{
    sync_bottom_nav_visuals, sync_nav_hover_fill, sync_nav_indicator, sync_rail_nav_tooltips,
    sync_sidebar_expansion_toggle, sync_sidebar_nav_active, sync_sidebar_nav_visibility,
    sync_sidebar_rail_morphology,
};
use crate::shell_readout::{sync_core_status, sync_text};
use crate::shell_scene::{shell_scene, stamp_status_dot};
use crate::shell_waveform;
use crate::shortcuts::ShortcutsPlugin;
use crate::surface::LatestSurfaceSnapshot;
use crate::surface::host_insets::{HostInsetsPlugin, KeyboardAvoidance};
use crate::toast::ShellToastPlugin;
use crate::tray_status::TrayStatusPlugin;
use crate::{shell_routing_intent, shell_routing_intent_issue};
use bevy::app::{App, Plugin, Startup, Update};
use bevy::asset::{AssetApp, Assets, Handle};
use bevy::camera::{Camera2d, ClearColor};
use bevy::color::Color;
use bevy::ecs::change_detection::DetectChanges;
use bevy::ecs::component::Component;
use bevy::ecs::observer::On;
use bevy::ecs::query::{Or, With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::image::{Image, ImagePlugin};
use bevy::scene::CommandsSceneExt;
use bevy::ui::prelude::{BackgroundColor, Display, Node, UiRect, Val, px};
use bevy::ui::widget::Text;
use bevy::ui_widgets::Activate;
use bevy::window::{PrimaryWindow, Window};
use infiltrator_bevy_widgets::WidgetsPlugin;
use infiltrator_bevy_widgets::feathers_theme::sync_ui_theme;
use infiltrator_bevy_widgets::icon::status_dot_image;
use infiltrator_bevy_widgets::localization::{LocalizedText, UiLocale};
use infiltrator_bevy_widgets::nav::NavVisualPaintSet;
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::palette::rem;
use infiltrator_bevy_widgets::responsive::{ResponsiveContext, SafeAreaInsets};
use infiltrator_bevy_widgets::theme::{Breakpoint, Theme, space};
use infiltrator_contract::command::RequestId;
use infiltrator_contract::responsive_viewport::card_spacing_px;
use infiltrator_contract::shell_gesture;
use infiltrator_contract::shell_sidebar_preference::{
    SidebarExpansionCapability, SidebarExpansionIntent, SidebarExpansionPreference,
    SidebarExpansionPresentation, resolve_sidebar_expansion,
};
use infiltrator_contract::sidebar_material::SidebarMaterialKind;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_contract::system_toggle::SystemToggleSnapshot;
use infiltrator_contract::theme::{self, ThemePreference};
use infiltrator_contract::window_chrome::DesktopPlatformKind;
use infiltrator_presentation::sidebar_material_projection::{
    project_sidebar_material, project_sidebar_surface_wash,
};
use lurker_ui_presentation::routing_intent_actions::{
    PendingRoutingIntentChange, RoutingIntentActions,
};

/// Sidebar rail standard width (px).
pub const SIDEBAR_WIDTH_PX: f32 = 240.0;
/// Sidebar rail mode slim width (px).
pub const SIDEBAR_RAIL_WIDTH_PX: f32 = 64.0;
/// Sidebar wide mode width (px).
pub const SIDEBAR_WIDE_WIDTH_PX: f32 = 280.0;
/// Identity tile edge (px).
pub const IDENTITY_TILE_PX: f32 = 40.0;
/// Content height of the compact bottom navigation in Bevy logical UI units.
pub const BOTTOM_NAV_CONTENT_HEIGHT: f32 = 58.0;

/// Shell layout mode corresponding to responsive breakpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LayoutMode {
    /// Mobile compact layout (<600px): collapsed sidebar + bottom navigation bar.
    BottomNav,
    /// Tablet / split screen medium layout (600px - 1024px): slim rail.
    Rail,
    /// Desktop expanded layout (1024px - 1440px): standard sidebar (240px).
    #[default]
    Sidebar,
    /// Ultrawide layout (>=1440px): wide sidebar (280px).
    Wide,
}

/// Live responsive shell layout state.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShellLayoutState {
    /// Current viewport or window width in pixels.
    pub width_px: f32,
    /// Active breakpoint category.
    pub breakpoint: Breakpoint,
    /// Active shell layout mode.
    pub mode: LayoutMode,
    /// The user-owned desktop sidebar expansion preference.
    pub sidebar_expansion: SidebarExpansionPreference,
    /// The navigation presentation the contract resolves for this frame.
    pub navigation: SidebarExpansionPresentation,
}

impl ShellLayoutState {
    /// Construct shell layout state from a viewport / window width in pixels.
    pub fn from_width(width_px: f32) -> Self {
        let breakpoint = Breakpoint::from_width(width_px);
        let mode = match breakpoint {
            Breakpoint::Compact => LayoutMode::BottomNav,
            Breakpoint::Medium => LayoutMode::Rail,
            Breakpoint::Expanded => LayoutMode::Sidebar,
            Breakpoint::Ultra => LayoutMode::Wide,
        };
        Self {
            width_px,
            breakpoint,
            mode,
            sidebar_expansion: SidebarExpansionPreference::default(),
            navigation: resolve_navigation(breakpoint, SidebarExpansionPreference::default()),
        }
    }

    /// Update the viewport width, re-resolving breakpoint and layout mode.
    /// Returns `true` if breakpoint or layout mode changed.
    pub fn set_width(&mut self, width_px: f32) -> bool {
        let next = Self::from_width(width_px);
        let navigation = resolve_navigation(next.breakpoint, self.sidebar_expansion);
        if self.width_px != width_px
            || self.breakpoint != next.breakpoint
            || self.mode != next.mode
            || self.navigation != navigation
        {
            self.width_px = width_px;
            self.breakpoint = next.breakpoint;
            self.mode = next.mode;
            self.navigation = navigation;
            true
        } else {
            false
        }
    }

    /// Apply the settings owner's readback. Returns whether the painted form
    /// changed, so the caller can rebuild only when the tree would differ.
    pub fn observe_sidebar_expansion(&mut self, preference: SidebarExpansionPreference) -> bool {
        let previous = self.navigation;
        self.sidebar_expansion = preference;
        self.navigation = resolve_navigation(self.breakpoint, preference);
        previous != self.navigation
    }

    /// Whether this viewport can honour an expansion preference at all.
    ///
    /// This is the same fact the exported `sidebar_variants` table publishes
    /// as `toggle_available`: an expanded/ultra tier owns a labelled-capable
    /// column; the medium rail and compact dock own no toggle.
    pub const fn toggle_available(&self) -> bool {
        matches!(self.breakpoint, Breakpoint::Expanded | Breakpoint::Ultra)
    }

    pub fn is_compact(&self) -> bool {
        self.mode == LayoutMode::BottomNav
    }
    pub fn is_rail(&self) -> bool {
        self.mode == LayoutMode::Rail
    }
    pub fn is_sidebar(&self) -> bool {
        self.mode == LayoutMode::Sidebar
    }
    pub fn is_wide(&self) -> bool {
        self.mode == LayoutMode::Wide
    }
}

fn resolve_navigation(
    breakpoint: Breakpoint,
    preference: SidebarExpansionPreference,
) -> SidebarExpansionPresentation {
    let form = match breakpoint {
        Breakpoint::Compact => infiltrator_contract::responsive_viewport::SidebarForm::BottomNav,
        Breakpoint::Medium => infiltrator_contract::responsive_viewport::SidebarForm::Rail,
        Breakpoint::Expanded => infiltrator_contract::responsive_viewport::SidebarForm::Standard,
        Breakpoint::Ultra => infiltrator_contract::responsive_viewport::SidebarForm::Wide,
    };
    resolve_sidebar_expansion(preference, SidebarExpansionCapability::from_form(form))
}

impl Default for ShellLayoutState {
    fn default() -> Self {
        Self::from_width(1180.0)
    }
}

/// The shell-level mirror of the shared system proxy/TUN toggle projection.
/// PagesPlugin replaces it from each accepted SurfaceSnapshot; ShellPlugin
/// alone starts in `Unknown` and therefore renders non-actionable controls.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemToggleMirror(pub SystemToggleSnapshot);

/// Marker for the content region product pages mount into.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ContentSlot;

/// Marker on the content column for responsive padding scaling.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContentColumn;

/// Marker for the shell root entity.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShellRoot;

/// Marker for the title row.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShellHeader;

/// Marker on the top header title text node.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContentTitleLabel;

/// Marker on navigation back button (<) (BEVY-GAP-011).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryBackButton;

/// Marker on navigation forward button (>) (BEVY-GAP-011).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryForwardButton;

/// Marker on global running status indicator dot (BEVY-GAP-007).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlobalStatusDot;

/// The inline status dot's shared image asset (capability norm ⑤). One
/// generated circle, one owner, inserted once at startup.
#[derive(Resource, Clone)]
pub struct StatusDotImage(pub Handle<Image>);

/// Marker on the global routing intent capsule (BEVY-GAP-007).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoutingIntentStatusCapsule;

/// Marker on the sidebar rail.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidebarPanel;

/// Marker on the sidebar's destination column, whose row gap follows the
/// presentation owner's capability-aware rail density.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidebarNavStack;

/// Marker on the collapse/expand affordance above the destinations.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidebarExpansionToggle;

/// The expanded-state chevron inside the sidebar toggle.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidebarExpansionToggleExpandedGlyph;

/// The collapsed-state chevron inside the sidebar toggle.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidebarExpansionToggleCollapsedGlyph;

/// Marker on a framed page's primary card: the card fills the page body that
/// remains after its page's fixed header/controls, so a short framed list does
/// not leave the surface's ground exposed below it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FramedPageCard;

/// Marker on a framed page's section column: its row rhythm follows the
/// contract's card spacing for the current page width.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FramedPageRhythm;

/// Marker on an individual item in the sidebar navigation with its target route.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidebarNavItem(pub Route);

/// Marker on the bottom navigation bar for mobile compact mode (<600px).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BottomNavBar;

/// Marker on an individual item in the bottom navigation bar with its target route.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BottomNavItem(pub Route);

/// Active state flag for bottom navigation items.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BottomNavActive(pub bool);

/// Marker on the bottom navigation icon's seat. The active route's seat
/// wears the shared selection-wash pill; the seat geometry never changes,
/// so a route switch cannot shift the bar.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BottomNavIconPill;

/// Marker on the sidebar nav item spacer between icon and label, hidden in rail mode.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavSpacer;

/// Marker on floating rail navigation tooltip bubble.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RailNavTooltip(pub Route);

/// Marker on sidebar elements that are only visible in Expanded/Wide mode and collapsed in Rail mode.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidebarExpandedOnly;

/// Correlates the shared routing transition with its command sink receipt.
#[derive(Resource, Debug, Default)]
pub struct PendingRoutingIntentRequest(pub Option<RoutingIntentRequest>);

#[derive(Debug)]
pub struct RoutingIntentRequest {
    pub transition: PendingRoutingIntentChange,
    pub request_id: RequestId,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct RoutingIntentActionState(pub RoutingIntentActions);

/// Back navigation button observer (BEVY-GAP-011).
fn on_history_back_activated(
    activate: On<Activate>,
    buttons: Query<(), With<HistoryBackButton>>,
    mut commands: Commands,
) {
    if buttons.contains(activate.entity) {
        commands.trigger(NavigateBack);
    }
}

/// Forward navigation button observer (BEVY-GAP-011).
fn on_history_forward_activated(
    activate: On<Activate>,
    buttons: Query<(), With<HistoryForwardButton>>,
    mut commands: Commands,
) {
    if buttons.contains(activate.entity) {
        commands.trigger(NavigateForward);
    }
}

/// Bottom navigation item activation observer.
fn on_bottom_nav_activated(
    activate: On<Activate>,
    items: Query<&BottomNavItem>,
    mut commands: Commands,
) {
    if let Ok(item) = items.get(activate.entity) {
        commands.trigger(RouteChanged(item.0));
    }
}

/// Sidebar navigation item activation observer.
fn on_sidebar_nav_activated(
    activate: On<Activate>,
    items: Query<&SidebarNavItem>,
    mut commands: Commands,
) {
    if let Ok(item) = items.get(activate.entity) {
        commands.trigger(RouteChanged(item.0));
    }
}

/// The sidebar toggle is a typed intent to the settings owner.
fn on_sidebar_expansion_activated(
    activate: On<Activate>,
    toggles: Query<(), With<SidebarExpansionToggle>>,
    sink: Option<Res<CommandSinkHandle>>,
) {
    if !toggles.contains(activate.entity) {
        return;
    }
    if let Some(sink) = sink {
        sink.submit(UiCommand::ApplySidebarExpansion {
            intent: SidebarExpansionIntent::Toggle,
        });
    }
}

/// Restamp the shell's resolved navigation form from the settings readback.
fn observe_sidebar_expansion(
    latest: Option<Res<LatestSurfaceSnapshot>>,
    mut layout: ResMut<ShellLayoutState>,
) {
    let Some(settings) = latest
        .as_ref()
        .and_then(|latest| latest.0.pages.settings.data.as_ref())
    else {
        return;
    };
    if layout.sidebar_expansion != settings.sidebar_expansion {
        layout.observe_sidebar_expansion(settings.sidebar_expansion);
    }
}

/// Make the framed page's primary card consume the remaining page height.
fn sync_framed_page_cards(mut cards: Query<&mut Node, With<FramedPageCard>>) {
    for mut node in &mut cards {
        if node.flex_grow != 1.0 {
            node.flex_grow = 1.0;
        }
        // Grow into leftover page height, but keep the card's content as the
        // basis and never let a short viewport squeeze it below that content:
        // the rows belong to the card, so a compressed card would spill them
        // onto the page ground and turn its own overflow into a dead band.
        if node.flex_basis != Val::Auto {
            node.flex_basis = Val::Auto;
        }
        if node.flex_shrink != 0.0 {
            node.flex_shrink = 0.0;
        }
        if node.min_height != Val::Auto {
            node.min_height = Val::Auto;
        }
    }
}

/// Keep framed page sections on the shared card-spacing rhythm.
fn sync_framed_page_rhythm(
    layout: Res<ShellLayoutState>,
    mut rows: Query<&mut Node, With<FramedPageRhythm>>,
) {
    let gap = rem(f32::from(card_spacing_px(
        layout.width_px.round().clamp(0.0, u16::MAX as f32) as u16,
    )));
    for mut node in &mut rows {
        if node.row_gap != gap {
            node.row_gap = gap;
        }
    }
}

/// App shell plugin.
pub struct ShellPlugin {
    preference: ThemePreference,
    initial_width_px: Option<f32>,
}

impl ShellPlugin {
    pub fn new(preference: ThemePreference) -> Self {
        Self {
            preference,
            initial_width_px: None,
        }
    }

    pub fn new_with_width(preference: ThemePreference, width_px: f32) -> Self {
        Self {
            preference,
            initial_width_px: Some(width_px),
        }
    }
}

impl Default for ShellPlugin {
    fn default() -> Self {
        Self::new(ThemePreference::default())
    }
}

impl Plugin for ShellPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(LocalizationPlugin);
        app.add_plugins(WidgetsPlugin::new(&Theme::for_mode(resolved_skin(
            self.preference,
            theme::SystemAppearance::Unobserved,
        ))));
        // BEVY-031/035/038: the screen-reader gate seam, the shell-level layout
        // direction, and the D-pad/analog focus controller are part of the
        // shell, so a headless composition exercises the same wiring.
        app.add_plugins(ShellA11yPlugin);
        app.add_plugins(shell_bidi::ShellBidiPlugin);
        app.add_plugins(shell_focus::ShellFocusPlugin);
        app.add_plugins(ShortcutsPlugin);
        app.add_plugins(ShellToastPlugin);
        app.add_plugins(CommandPalettePlugin);
        app.add_plugins(ProfilesEditorPlugin);
        app.add_plugins(ProfilesEditorPanesPlugin);
        app.add_plugins(MiniHudPlugin);
        // DUAL-15-13/02: the frameless chrome wiring and the honest tray
        // capability report are part of the shell, so headless compositions
        // get the same facts as the windowed launcher.
        app.add_plugins(WindowChromePlugin);
        app.add_plugins(TrayStatusPlugin);
        // DUAL-15-11: the OS IME path (enable + caret area + composition) is
        // part of the shell, so headless compositions see the same plan.
        app.add_plugins(ShellImePlugin);
        // DUAL-15-07: the real touch-gesture consumer (Bevy `TouchInput` →
        // widget recognizer → shared semantic snapshot) is part of the shell,
        // so headless compositions exercise the same recognition path.
        app.add_plugins(ShellGesturePlugin);
        // BANDROID-014: the typed host seams (haptics capability gate and the
        // reduce-motion / energy preference input) are part of the shell, so a
        // headless composition and the native host share the same defaults.
        app.add_plugins(HostCapabilitiesPlugin::default());
        // BANDROID-005: the typed Activity/surface lifecycle consumer (pause,
        // occlusion, surface loss/restore, recreation) and its observation gate.
        app.add_plugins(HostLifecyclePlugin);
        // BANDROID-006: the typed native window-insets seam (permanent safe
        // area vs transient keyboard avoidance).
        app.add_plugins(HostInsetsPlugin);
        app.insert_resource(ThemeMode(self.preference));
        app.init_resource::<SystemAppearance>();
        app.init_resource::<PublishedThemeBaseline>();
        app.add_systems(Update, sync_theme_readback);
        // ImagePlugin owns the live store, including the renderer's 3D LUTs.
        // Reinitializing it would recycle their handles into product textures.
        if !app.is_plugin_added::<ImagePlugin>() {
            app.init_asset::<Image>();
        }

        let width = self.initial_width_px.unwrap_or(1180.0);
        let initial_layout = ShellLayoutState::from_width(width);
        app.insert_resource(initial_layout);
        app.insert_resource(ResponsiveContext::new(width, 760.0));

        app.init_resource::<PendingRoutingIntentRequest>();
        app.init_resource::<RoutingIntentActionState>();
        app.init_resource::<SystemToggleMirror>();
        app.add_systems(Update, (sync_text, sync_core_status));
        app.add_systems(Update, shell_waveform::sync);
        app.add_systems(
            Update,
            (
                shell_routing_intent::sync,
                shell_routing_intent::sync_segments,
                shell_routing_intent_issue::sync,
            )
                .chain(),
        );
        app.init_resource::<SafeAreaInsets>();
        app.add_observer(stamp_status_dot);
        app.add_observer(shell_routing_intent::activate);
        app.add_observer(shell_routing_intent::request);
        app.add_observer(shell_routing_intent::completed);
        app.add_observer(shell_routing_intent_issue::retry);
        app.add_observer(shell_routing_intent_issue::dismiss);
        app.add_observer(shell_routing_intent_issue::settings);
        app.add_observer(on_bottom_nav_activated);
        app.add_observer(on_sidebar_nav_activated);
        app.add_observer(on_sidebar_expansion_activated);
        app.add_observer(on_history_back_activated);
        app.add_observer(on_history_forward_activated);
        app.init_resource::<ClearColor>();
        app.add_systems(
            Startup,
            (spawn_camera, spawn_status_dot_image, spawn_shell).chain(),
        );
        app.add_systems(
            Update,
            (
                sync_content_title,
                sync_sidebar_panel,
                // The theme chain is explicit: the widgets layer rebuilds
                // `UiTheme` from the palette, and the surfaces that read it
                // run after it, so a skin flip repaints in the same frame
                // instead of racing the theme sync.
                sync_sidebar_nav_active,
                sync_sidebar_nav_visibility,
                sync_bottom_nav_visuals.after(sync_ui_theme),
                sync_nav_indicator.after(sync_sidebar_nav_active),
                sync_responsive_shell,
                observe_sidebar_expansion.before(sync_responsive_shell),
                sync_responsive_mobile_nodes.after(sync_responsive_shell),
                sync_sidebar_rail_morphology.after(sync_sidebar_nav_visibility),
                sync_sidebar_expansion_toggle.after(sync_responsive_shell),
                sync_framed_page_cards,
                sync_framed_page_rhythm,
                sync_rail_nav_tooltips,
                sync_nav_hover_fill,
                sync_safe_area_insets.after(sync_responsive_shell),
                sync_window_clear,
                sync_system_appearance,
            ),
        );
        // The nav row's two halves live in different crates: this surface
        // flips [`NavActive`] from the routing fact, and the widget layer's
        // paint set is the only writer of the fill, ink and weight that
        // follow. The edge is declared, not inherited from plugin order, so a
        // selection never shows one frame late — which is what a stuck row
        // looks like to a reader.
        app.configure_sets(
            Update,
            NavVisualPaintSet
                .after(sync_sidebar_nav_active)
                .after(sync_bottom_nav_visuals),
        );
    }
}

/// Build the inline status dot image once (capability norm ⑤).
fn spawn_status_dot_image(mut images: ResMut<Assets<Image>>, mut commands: Commands) {
    let handle = images.add(status_dot_image());
    commands.insert_resource(StatusDotImage(handle));
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

fn spawn_shell(mut commands: Commands, palette: Res<UiPalette>) {
    commands.spawn_scene(shell_scene(
        SurfaceKind::BevyDesktop.product_name().to_string(),
        &palette,
    ));
}

/// Repaint the sidebar rail from the live palette and material adaptation (FLPARITY-039).
fn sync_sidebar_panel(
    palette: Res<UiPalette>,
    cadence: Option<Res<WindowCadenceState>>,
    mut panels: Query<&mut BackgroundColor, With<SidebarPanel>>,
) {
    let window_focused = cadence.map(|c| c.focused).unwrap_or(true);
    let material_state = project_sidebar_material(
        SidebarMaterialKind::OpaqueFallback,
        false,
        window_focused,
        DesktopPlatformKind::Linux,
        None,
    );
    let srgba = palette.sidebar.to_srgba();
    let is_dark = palette.surface.to_srgba().red < 0.3;
    let (r, g, b, a) = project_sidebar_surface_wash(
        &material_state,
        (srgba.red, srgba.green, srgba.blue),
        is_dark,
    );
    let target = Color::srgba(r, g, b, a);
    for mut fill in &mut panels {
        if fill.0 != target {
            fill.0 = target;
        }
    }
}

/// Sync top content title with the active route.
fn sync_content_title(
    active_route: Option<Res<ActiveRoute>>,
    locale: Res<UiLocale>,
    mut titles: Query<(&mut Text, &mut LocalizedText), With<ContentTitleLabel>>,
) {
    let target = active_route
        .as_ref()
        .and_then(|r| r.0)
        .unwrap_or(Route::Overview)
        .label_key();
    for (mut text, mut copy) in &mut titles {
        if copy.key != target {
            *copy = LocalizedText::plain(target);
        }
        text.0 = copy.render(&locale);
    }
}

type ContentColFilter = (
    With<ContentColumn>,
    Without<SidebarPanel>,
    Without<BottomNavBar>,
);

type ContentColQuery<'w, 's> = Query<'w, 's, &'static mut Node, ContentColFilter>;

/// Update layout mode and toggle sidebar vs bottom navigation bar display based on window width.
fn sync_responsive_shell(
    windows: Option<Query<&Window, With<PrimaryWindow>>>,
    mut layout: ResMut<ShellLayoutState>,
    mut responsive_ctx: Option<ResMut<ResponsiveContext>>,
    mut sidebars: Query<&mut Node, SyncResponsiveShellSidebarsFilter>,
    mut bottom_navs: Query<&mut Node, SyncResponsiveShellBottomNavsFilter>,
    mut content_cols: ContentColQuery,
) {
    if let Some(windows) = windows
        && let Ok(primary) = windows.single()
    {
        let w = primary.width();
        let h = primary.height();
        if (w - layout.width_px).abs() > 0.5 {
            layout.set_width(w);
            if let Some(ref mut ctx) = responsive_ctx {
                ctx.set_dimensions(w, h);
            }
        }
    }

    let navigation = layout.navigation.form();
    let is_compact = !navigation.has_column();
    let is_rail = navigation == infiltrator_contract::responsive_viewport::SidebarForm::Rail;
    for mut node in &mut sidebars {
        if is_compact {
            if node.display != Display::None {
                node.display = Display::None;
            }
        } else {
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            let target_w = navigation
                .width_px()
                .map_or(px(0.0), |width| rem(f32::from(width)));
            if node.width != target_w {
                node.width = target_w;
            }
            // The labelled reference selection wash is full-bleed: the column
            // owns no horizontal padding, and each row's own leading is the
            // one published to the receipt.
            let target_padding = if is_rail {
                UiRect::vertical(rem(space::S8))
            } else {
                UiRect::vertical(rem(space::S12))
            };
            if node.padding != target_padding {
                node.padding = target_padding;
            }
        }
    }

    for mut node in &mut bottom_navs {
        let target = if is_compact {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != target {
            node.display = target;
        }
    }

    // The page gutter is one contract fact (16px) at every tier. The compact
    // frame used to spend 12 here while its receipt claimed 13, so the judge
    // measured a body the shell never painted.
    let col_pad = UiRect::all(rem(f32::from(
        infiltrator_contract::responsive_viewport::PAGE_PADDING_PX,
    )));
    let col_gap = if is_compact {
        rem(space::S12)
    } else {
        rem(space::S16)
    };
    for mut node in &mut content_cols {
        if node.padding != col_pad {
            node.padding = col_pad;
        }
        if node.row_gap != col_gap {
            node.row_gap = col_gap;
        }
    }
}

/// Every node the compact phone viewport hides: the desktop history
/// buttons, the 3D globe slot, the desktop speedtest controls, the desktop
/// title bar's traffic capsule and search trigger, and the floating card
/// reorder arrows. One query, one visibility rule — the phone surface
/// carries its own readouts instead of the desktop chrome.
type MobileHiddenInCompactFilter = Or<(
    With<HistoryBackButton>,
    With<HistoryForwardButton>,
    With<GlobeSectionSlot>,
    With<OverviewSpeedtestSection>,
    With<ChromeTrafficCapsule>,
    With<ChromeSearchButton>,
    With<OverviewCardMoveControls>,
    With<OverviewTrafficDetailSection>,
)>;

/// Controls visibility of mobile-inappropriate controls (history buttons, 3D globe slot, speedtest, desktop title bar capsule and search trigger, card reorder arrows) in compact mode.
fn sync_responsive_mobile_nodes(
    layout: Res<ShellLayoutState>,
    mut mobile_nodes: Query<&mut Node, MobileHiddenInCompactFilter>,
) {
    let is_compact = !layout.navigation.form().has_column();
    let display = if is_compact {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut mobile_nodes {
        if node.display != display {
            node.display = display;
        }
    }
}

/// Synchronize logical safe-area insets (system bars, gesture region, cutouts)
/// across ShellRoot, ChromeDragBar, and BottomNavBar.
pub fn sync_safe_area_insets(
    mut safe_insets: Option<ResMut<SafeAreaInsets>>,
    mut host_report: Option<ResMut<GestureHostReport>>,
    keyboard: Option<Res<KeyboardAvoidance>>,
    layout: Res<ShellLayoutState>,
    mut shell_roots: Query<&mut Node, SyncSafeAreaInsetsShellRootsFilter>,
    mut bottom_navs: Query<&mut Node, SyncSafeAreaInsetsBottomNavsFilter>,
    mut chrome_bars: Query<&mut Node, SyncSafeAreaInsetsChromeBarsFilter>,
) {
    let host_changed = host_report.as_ref().is_some_and(|r| r.is_changed());
    let widget_changed = safe_insets.as_ref().is_some_and(|w| w.is_changed());

    let (insets_top, insets_bottom, insets_left, insets_right) = if widget_changed && !host_changed
    {
        let w = safe_insets.as_ref().unwrap();
        (w.top_px, w.bottom_px, w.left_px, w.right_px)
    } else if host_changed && !widget_changed {
        let r = host_report.as_ref().unwrap();
        (r.insets.top, r.insets.bottom, r.insets.left, r.insets.right)
    } else {
        let r_top = host_report.as_ref().map_or(0.0, |r| r.insets.top);
        let r_bottom = host_report.as_ref().map_or(0.0, |r| r.insets.bottom);
        let r_left = host_report.as_ref().map_or(0.0, |r| r.insets.left);
        let r_right = host_report.as_ref().map_or(0.0, |r| r.insets.right);

        let w_top = safe_insets.as_ref().map_or(0.0, |w| w.top_px);
        let w_bottom = safe_insets.as_ref().map_or(0.0, |w| w.bottom_px);
        let w_left = safe_insets.as_ref().map_or(0.0, |w| w.left_px);
        let w_right = safe_insets.as_ref().map_or(0.0, |w| w.right_px);

        if w_top > 0.0 || w_bottom > 0.0 || w_left > 0.0 || w_right > 0.0 {
            (w_top, w_bottom, w_left, w_right)
        } else {
            (r_top, r_bottom, r_left, r_right)
        }
    };

    // Bidirectional sync between widget SafeAreaInsets and contract GestureHostReport
    if let Some(ref mut widget_insets) = safe_insets
        && ((widget_insets.top_px - insets_top).abs() > 0.001
            || (widget_insets.bottom_px - insets_bottom).abs() > 0.001
            || (widget_insets.left_px - insets_left).abs() > 0.001
            || (widget_insets.right_px - insets_right).abs() > 0.001)
    {
        widget_insets.top_px = insets_top;
        widget_insets.bottom_px = insets_bottom;
        widget_insets.left_px = insets_left;
        widget_insets.right_px = insets_right;
    }
    if let Some(ref mut report) = host_report
        && ((report.insets.top - insets_top).abs() > 0.001
            || (report.insets.bottom - insets_bottom).abs() > 0.001
            || (report.insets.left - insets_left).abs() > 0.001
            || (report.insets.right - insets_right).abs() > 0.001)
    {
        report.insets = shell_gesture::SafeAreaInsets::new(
            insets_top,
            insets_right,
            insets_bottom,
            insets_left,
        );
    }

    // BANDROID-006: the IME inset is transient keyboard avoidance. It widens
    // the bottom avoidance to `max(permanent_bottom, ime)` and is never added
    // on top of the permanent navigation-bar margin (no duplicate margins).
    let keyboard_bottom = keyboard.as_ref().map_or(0.0, |k| k.bottom_px);
    let bottom_avoidance_inset = insets_bottom.max(keyboard_bottom);

    // 1. The compact bar extends through the host's bottom inset, while its
    //    content padding moves every navigation hit target above that region.
    //    The bar's own height is a scaling dimension and travels through the
    //    rem channel; the host's avoidance area is physical, so it rides on
    //    its own margin (bevy's `Val` cannot add a rem to a px). The content
    //    box therefore keeps its baseline height (58 - 6 = 52) and the hit
    //    targets still end above the gesture region.
    let bottom_nav_height = rem(BOTTOM_NAV_CONTENT_HEIGHT);
    let bottom_nav_margin = UiRect::bottom(Val::Px(bottom_avoidance_inset));
    let bottom_nav_padding = if insets_left > 0.0 || insets_right > 0.0 {
        UiRect::new(
            Val::Px(insets_left),
            Val::Px(insets_right),
            Val::Px(0.0),
            rem(space::S6),
        )
    } else {
        UiRect::bottom(rem(space::S6))
    };

    for mut node in &mut bottom_navs {
        if node.height != bottom_nav_height {
            node.height = bottom_nav_height;
        }
        if node.min_height != bottom_nav_height {
            node.min_height = bottom_nav_height;
        }
        if node.padding != bottom_nav_padding {
            node.padding = bottom_nav_padding;
        }
        if node.margin != bottom_nav_margin {
            node.margin = bottom_nav_margin;
        }
    }

    // 2. Chrome Drag Bar safe area avoidance (status bar / notch)
    //    The drag strip is the host window frame's own physical height (the
    //    contract owns the platform's strip height, and the scene in
    //    `chrome.rs` paints it in pixels), so it stays in the physical
    //    channel together with the host's status-bar inset.
    let chrome_height = Val::Px(chrome_strip_height_px() + insets_top);
    let chrome_padding = if insets_top > 0.0 || insets_left > 0.0 || insets_right > 0.0 {
        UiRect::new(
            Val::Px(space::S12 + insets_left),
            Val::Px(space::S12 + insets_right),
            Val::Px(insets_top),
            Val::Px(0.0),
        )
    } else {
        UiRect::horizontal(rem(space::S12))
    };

    let chrome_bar_count = chrome_bars.iter().count();
    for mut node in &mut chrome_bars {
        if node.height != chrome_height {
            node.height = chrome_height;
        }
        if node.min_height != chrome_height {
            node.min_height = chrome_height;
        }
        if node.padding != chrome_padding {
            node.padding = chrome_padding;
        }
    }

    // 3. Shell Root horizontal & fallback bottom/top safe area avoidance
    //    The fallback pads are the host's own physical insets, so they stay
    //    in the physical channel as named inset values (never bare literals).
    let is_compact = layout.mode == LayoutMode::BottomNav;
    let root_bottom_inset = if !is_compact && bottom_avoidance_inset > 0.0 {
        Val::Px(bottom_avoidance_inset)
    } else {
        Val::Px(0.0)
    };
    let root_top_inset = if chrome_bar_count == 0 && insets_top > 0.0 {
        Val::Px(insets_top)
    } else {
        Val::Px(0.0)
    };
    let root_padding = UiRect::new(
        Val::Px(insets_left),
        Val::Px(insets_right),
        root_top_inset,
        root_bottom_inset,
    );

    for mut node in &mut shell_roots {
        if node.padding != root_padding {
            node.padding = root_padding;
        }
    }
}

/// Repaint window canvas clear color.
fn sync_window_clear(palette: Res<UiPalette>, mut clear: Option<ResMut<ClearColor>>) {
    let Some(clear) = clear.as_deref_mut() else {
        return;
    };
    if clear.0 != palette.window_clear {
        clear.0 = palette.window_clear;
    }
}
