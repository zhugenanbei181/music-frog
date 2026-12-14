//! The headless screenshot forensics seam (capture-bevy pipeline).
//!
//! Three environment knobs, read once by the windowed launcher
//! ([`crate::run`]) and nowhere else, mirror the iced demo's capture
//! contract so the nested-niri screenshot harness can drive this frontend
//! exactly like the iced one:
//!
//! - `INFILTRATOR_BEVY_SKIN=dark|light` — the cold-start appearance. The
//!   pure parser is [`parse_skin`]; the resolved mode seeds both the
//!   shell's [`crate::appearance::ThemeMode`] mirror and the widget layer's
//!   initial theme so the whole tree starts on one token set.
//! - `INFILTRATOR_BEVY_WINDOW_SIZE=WxH` — the requested window
//!   resolution ([`parse_window_size`]).
//! - `INFILTRATOR_CAPTURE_MARKER=path` — after ~60 rendered frames the
//!   [`CapturePlugin`] writes `CAPTURE_READY page=overview skin=<mode>`
//!   to the file, once. The capture script waits for exactly that line
//!   before binding the niri-IPC screenshot to the window; the frame
//!   count (not a sleep) is what makes the readiness honest. A live
//!   run (`waiting_for_first_snapshot`) additionally holds the marker
//!   until the trend ring holds a drawable sample count — a one-sample
//!   chart plots nothing, so firing that early would ship a screenshot
//!   indistinguishable from the pre-data placeholder.

mod primary_content;

use crate::appearance::{SystemAppearance, ThemeMode, resolved_skin};
use crate::controller::PumpSnapshotSeen;
use crate::history::TrafficHistory;
use crate::host_capabilities::{EnergyPreference, HostPreferences, MotionPreference};
use crate::interaction_capture::geometry::CaptureGeometry;
use crate::interaction_capture::geometry::GeometryRejections;
use crate::interaction_capture::scroll::request_scroll;
use crate::interaction_capture::{CaptureObservationSet, InteractionCapture, ObservedInteraction};
use crate::pages::globe::GlobeSectionSlot;
use crate::pages::overview::OverviewResourceGaugeCard;
use crate::pages::overview::OverviewServiceHealthCard;
use crate::pages::overview_policy_groups::{
    OverviewPolicyGroupCard, PolicyGroupPickerButton, PolicyGroupPickerState,
};
use crate::pages::profiles_editor::ProfileEditorRoot;
use crate::pages::profiles_editor_panes::ProfileEditorOptionsState;
use crate::pages::profiles_editor_panes::ProfileEditorPane;
use crate::pages::settings::settings_dialogs::FontLicenseButton;
use crate::route::{ActiveRoute, PageRoot, Route};
use crate::shell_receipt::{ShellChromePlugin, measure_shell_chrome};
use crate::shell_receipt::{ShellChromeReceipt, page_scale_percent, shell_chrome_facts};
use crate::surface::LatestSurfaceSnapshot;
use bevy::app::{App, Plugin, PostUpdate, Update};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::Local;
use bevy::ecs::system::{Commands, Query, Res, ResMut, SystemParam};
use bevy::ecs::{event::Event, observer::On};
use bevy::text::RemSize;
use bevy::ui_widgets::{Activate, ScrollArea};
use bevy::window::{PrimaryWindow, Window};
use infiltrator_bevy_widgets::theme::ThemeSkin;
use std::path::PathBuf;
use std::{env, fs};
use zhuge_ui_kit_bevy::surface::CardSurface;

/// Parse the capture skin knob. Case-insensitive, whitespace-tolerant;
/// anything else is `None` (the launcher falls back to the shared
/// system-follow preference). Pure function — unit-tested below without any
/// env access.
pub fn parse_skin(raw: &str) -> Option<ThemeSkin> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "dark" => Some(ThemeSkin::Dark),
        "light" => Some(ThemeSkin::Light),
        "forest" | "eyeforest" | "eye-forest" => Some(ThemeSkin::Forest),
        "amoled" | "black" | "pitch-black" | "pitch_black" | "pitchblack" => {
            Some(ThemeSkin::Amoled)
        }
        _ => None,
    }
}

/// The capture skin from the environment, if it parses.
pub fn skin_from_env() -> Option<ThemeSkin> {
    env::var("INFILTRATOR_BEVY_SKIN")
        .ok()
        .and_then(|raw| parse_skin(&raw))
}

/// Parse `WxH` (pixels, positive). Pure function — unit-tested below.
pub fn parse_window_size(raw: &str) -> Option<(u32, u32)> {
    let (width, height) = raw.trim().split_once('x')?;
    let width: u32 = width.trim().parse().ok()?;
    let height: u32 = height.trim().parse().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

/// The capture window size from the environment, if it parses.
pub fn window_size_from_env() -> Option<(u32, u32)> {
    env::var("INFILTRATOR_BEVY_WINDOW_SIZE")
        .ok()
        .and_then(|raw| parse_window_size(&raw))
}

/// Parse the root font scale knob. A positive, finite multiplier of the shared
/// `REM_BASE`; anything else is `None` (the launcher keeps the default root).
/// Pure function — unit-tested below without any env access.
pub fn parse_font_scale(raw: &str) -> Option<f32> {
    let scale = raw.trim().parse::<f32>().ok()?;
    (scale.is_finite() && scale > 0.0).then_some(scale)
}

/// The capture font scale from the environment, if it parses.
///
/// The rem channel makes the root font size the only scaling entry
/// (capability spec ①), so this knob is how a capture proves that a user
/// font-scale preference actually moves the whole layout.
pub fn font_scale_from_env() -> Option<f32> {
    env::var("INFILTRATOR_BEVY_FONT_SCALE")
        .ok()
        .and_then(|raw| parse_font_scale(&raw))
}

/// The capture marker path from the environment, if set and non-empty.
pub fn marker_path_from_env() -> Option<PathBuf> {
    env::var("INFILTRATOR_CAPTURE_MARKER")
        .ok()
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

/// Parse a page name into its corresponding route.
pub fn parse_page(raw: &str) -> Option<Route> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "overview" => Some(Route::Overview),
        "proxies" => Some(Route::Proxies),
        "profiles" => Some(Route::Profiles),
        // The editor card is the profiles workspace's own editor surface;
        // the pane itself is the typed capture section below.
        "editor" | "mixin" | "filter" => Some(Route::Profiles),
        "rules" => Some(Route::Rules),
        "connections" => Some(Route::Connections),
        "requests" => Some(Route::Requests),
        "logs" => Some(Route::Logs),
        "dns" => Some(Route::Dns),
        "doctor" => Some(Route::Doctor),
        "app_routing" | "approuting" | "app-routing" => Some(Route::AppRouting),
        "globe" => Some(Route::Overview),
        "service-health" | "service_health" => Some(Route::Overview),
        "resource-gauges" | "resource_gauges" => Some(Route::Overview),
        "policy-groups" | "policy_groups" => Some(Route::Overview),
        "policy-picker" | "policy_picker" => Some(Route::Overview),
        "sync" => Some(Route::Sync),
        "settings" => Some(Route::Settings),
        "tools" => Some(Route::Tools),
        "about" | "font-license" | "settings-about" => Some(Route::Settings),
        "disclaimer" => Some(Route::Disclaimer),
        "licenses" => Some(Route::Licenses),
        _ => None,
    }
}

/// The typed page-capture target beyond the plain route: the anchored
/// section a page capture must really render. `INFILTRATOR_BEVY_PAGE`
/// carries it exactly like the iced demo's `INFILTRATOR_PAGE`:
/// `editor|mixin|filter` select the profiles page's editor card with that
/// pane active, and `about` opens the settings page's font-attribution
/// details dialog. Pure function — unit-tested below without any env access.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureSection {
    EditorCard(ProfileEditorPane),
    FontLicenseDialog,
    GlobeCard,
    OverviewServiceHealthCard,
    OverviewResourceGaugeCard,
    OverviewPolicyGroupCard,
    OverviewPolicyGroupPicker,
}

/// Parse the capture section knob. Pure function.
pub fn parse_section(raw: &str) -> Option<CaptureSection> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "editor" => Some(CaptureSection::EditorCard(ProfileEditorPane::Profile)),
        "mixin" => Some(CaptureSection::EditorCard(ProfileEditorPane::Mixin)),
        "filter" => Some(CaptureSection::EditorCard(ProfileEditorPane::Filter)),
        "about" => Some(CaptureSection::FontLicenseDialog),
        "globe" => Some(CaptureSection::GlobeCard),
        "service-health" | "service_health" => Some(CaptureSection::OverviewServiceHealthCard),
        "resource-gauges" | "resource_gauges" => Some(CaptureSection::OverviewResourceGaugeCard),
        "policy-groups" | "policy_groups" => Some(CaptureSection::OverviewPolicyGroupCard),
        "policy-picker" | "policy_picker" => Some(CaptureSection::OverviewPolicyGroupPicker),
        _ => None,
    }
}

/// The capture section from the environment, if set.
pub fn section_from_env() -> Option<CaptureSection> {
    env::var("INFILTRATOR_BEVY_PAGE")
        .ok()
        .and_then(|raw| parse_section(&raw))
}

/// The capture page from the environment, if set.
pub fn page_from_env() -> Option<Route> {
    env::var("INFILTRATOR_BEVY_PAGE")
        .ok()
        .and_then(|raw| parse_page(&raw))
}

pub fn route_slug(route: Route) -> &'static str {
    match route {
        Route::Overview => "overview",
        Route::Proxies => "proxies",
        Route::Profiles => "profiles",
        Route::Rules => "rules",
        Route::Connections => "connections",
        Route::Requests => "requests",
        Route::Logs => "logs",
        Route::Dns => "dns",
        Route::Doctor => "doctor",
        Route::AppRouting => "app_routing",
        Route::Sync => "sync",
        Route::Settings => "settings",
        Route::Tools => "tools",
        Route::About => "about",
        Route::Disclaimer => "disclaimer",
        Route::Licenses => "licenses",
    }
}

/// The readiness line the capture script waits on. Pure function.
pub fn capture_marker_line(route: Route, skin: ThemeSkin) -> String {
    let page_str = route_slug(route);
    format!("CAPTURE_READY page={page_str} skin={}\n", skin.as_setting())
}

/// Where the marker goes. Injected by the launcher; a resource so the
/// writer system stays a plain function.
#[derive(Resource, Clone, Debug)]
struct CaptureMarkerPath(PathBuf);

/// Present only in a real capture run. Interaction captures use this gate to
/// defer a post-shot confirmation until the screenshot harness has had time
/// to capture the visible review state.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub(crate) struct CaptureInteractionGate;

/// A capture-only business gesture reached its owner-backed terminal readback.
///
/// The marker writer stores this beside the readiness marker, so the launcher
/// can verify that the interaction happened after the screenshot was taken.
#[derive(Event, Clone, Debug)]
pub(crate) struct CaptureInteractionCommitted {
    pub scenario: &'static str,
    pub readback: String,
}

/// Whether the readiness marker must wait for the live pump's data: a
/// delivered snapshot plus a drawable trend ring. Demo captures mount no
/// pump, so the gate is a plain bool resource the writer reads.
#[derive(Resource, Clone, Copy, Debug, Default)]
struct WaitForLiveSnapshot(bool);

/// Adds the frame-counted marker writer. The launcher installs this only
/// when `INFILTRATOR_CAPTURE_MARKER` is set — a normal windowed run never
/// touches the filesystem.
///
/// `waiting_for_first_snapshot` (live-controller runs only) hardens the
/// marker's honesty: readiness then requires the page to have received the
/// pump's real data AND a drawable trend (the rate ring's sample count,
/// [`live_trend_ready`]), not just rendered 60 frames of the pre-sample
/// placeholder.
pub struct CapturePlugin {
    marker_path: PathBuf,
    waiting_for_first_snapshot: bool,
}

impl CapturePlugin {
    pub fn new(marker_path: PathBuf) -> Self {
        Self {
            marker_path,
            waiting_for_first_snapshot: false,
        }
    }

    /// Gate `CAPTURE_READY` on [`PumpSnapshotSeen`] (live-controller runs).
    pub fn waiting_for_first_snapshot(mut self) -> Self {
        self.waiting_for_first_snapshot = true;
        self
    }
}

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        // Screenshot determinism (FLPARITY-017): captures freeze non-essential
        // motion — the breathing halos and card pulses follow the typed
        // motion preference, so two runs of one scenario render identical
        // pixels instead of racing the wall clock.
        app.insert_resource(HostPreferences {
            motion: MotionPreference::Reduced,
            energy: EnergyPreference::Saver,
        });
        app.insert_resource(CaptureMarkerPath(self.marker_path.clone()));
        app.insert_resource(CaptureInteractionGate);
        app.insert_resource(WaitForLiveSnapshot(self.waiting_for_first_snapshot));
        app.init_resource::<CaptureProgress>();
        app.add_plugins(ShellChromePlugin);
        app.add_observer(write_interaction_marker);
        app.add_systems(
            PostUpdate,
            write_capture_marker
                .after(CaptureObservationSet)
                .after(measure_shell_chrome),
        );
        if let Some(section) = section_from_env() {
            app.init_resource::<GeometryRejections>();
            app.insert_resource(CaptureSectionTarget(section));
            app.add_systems(Update, bootstrap_capture_section);
        }
    }
}

/// The parsed page-capture section, present only when a page capture asks
/// for one.
#[derive(Resource)]
struct CaptureSectionTarget(CaptureSection);

/// The scroll-driven capture section has reached a fully visible target.
#[derive(Resource)]
struct CaptureScrollSettled;

#[derive(SystemParam)]
struct CaptureSectionControls<'w, 's> {
    target: Res<'w, CaptureSectionTarget>,
    options: ResMut<'w, ProfileEditorOptionsState>,
    editor_roots: Query<'w, 's, Entity, With<ProfileEditorRoot>>,
    parents: Query<'w, 's, &'static ChildOf>,
    cards: Query<'w, 's, (), With<CardSurface>>,
    globe_slots: Query<'w, 's, Entity, With<GlobeSectionSlot>>,
    resource_gauge_cards: Query<'w, 's, Entity, With<OverviewResourceGaugeCard>>,
    service_health_cards: Query<'w, 's, Entity, With<OverviewServiceHealthCard>>,
    policy_group_cards: Query<'w, 's, Entity, With<OverviewPolicyGroupCard>>,
    policy_group_tiles: Query<'w, 's, Entity, With<PolicyGroupPickerButton>>,
    // The picker's own typed state. Readiness must wait for it, because the
    // Activate trigger only lands when the queued commands flush: settling in
    // the same frame photographed the page a beat before the modal appeared.
    picker_state: Option<Res<'w, PolicyGroupPickerState>>,
    page_roots: Query<'w, 's, (Entity, &'static PageRoot)>,
    scroll_children: Query<'w, 's, (Entity, &'static ChildOf), With<ScrollArea>>,
    overview_scroll_roots: Query<'w, 's, (Entity, &'static PageRoot), With<ScrollArea>>,
    license_buttons: Query<'w, 's, Entity, With<FontLicenseButton>>,
}

/// Drive the page-capture section the env asked for: switch the editor
/// card's pane, top-align the anchored card inside the page's own scroll
/// viewport and open the font-attribution details dialog — the same business
/// states the shared receipts anchor, reached through the page's own
/// controls, never a second state owner.
fn bootstrap_capture_section(
    mut controls: CaptureSectionControls,
    geometry: CaptureGeometry,
    mut commands: Commands,
    mut dialog_fired: Local<bool>,
    mut policy_picker_fired: Local<bool>,
) {
    match controls.target.0 {
        CaptureSection::EditorCard(pane) => {
            if controls.options.pane != pane {
                controls.options.pane = pane;
                return;
            }
            let Ok(root) = controls.editor_roots.single() else {
                return;
            };
            let Ok(parent) = controls.parents.get(root) else {
                return;
            };
            let card = parent.parent();
            if controls.cards.get(card).is_err() {
                return;
            }
            // The profiles page nests its ScrollArea one level below the
            // PageRoot entity (the page node clips; the inner child scrolls).
            let Some((scroll, _)) = controls.scroll_children.iter().find(|(_, parent)| {
                controls
                    .page_roots
                    .get(parent.parent())
                    .is_ok_and(|(_, root)| root.0 == Route::Profiles)
            }) else {
                return;
            };
            let (Some(card_rect), Some(viewport)) = (geometry.rect(card), geometry.rect(scroll))
            else {
                return;
            };
            // request_scroll scrolls one step per frame until the card is
            // fully inside the page viewport (top-aligned for a card taller
            // than the viewport); the readiness marker fires afterwards.
            request_scroll(&mut commands, scroll, card_rect, viewport);
        }
        CaptureSection::FontLicenseDialog => {
            if *dialog_fired {
                return;
            }
            let Ok(button) = controls.license_buttons.single() else {
                return;
            };
            commands.trigger(Activate { entity: button });
            *dialog_fired = true;
        }
        CaptureSection::GlobeCard => {
            let Ok(globe_slot) = controls.globe_slots.single() else {
                return;
            };
            let Some((scroll, _root)) = controls
                .overview_scroll_roots
                .iter()
                .find(|(_, root)| root.0 == Route::Overview)
                .map(|(entity, root)| (entity, *root))
            else {
                return;
            };
            let (Some(globe_rect), Some(viewport)) =
                (geometry.rect(globe_slot), geometry.rect(scroll))
            else {
                return;
            };
            if request_scroll(&mut commands, scroll, globe_rect, viewport) {
                commands.insert_resource(CaptureScrollSettled);
            }
        }
        CaptureSection::OverviewServiceHealthCard => {
            // The service-health tile is the smallest visible contract anchor;
            // top-aligning it proves all four latency cells rather than a
            // below-the-fold accidental edge.
            let Ok(health_tile) = controls.service_health_cards.single() else {
                return;
            };
            let Some((scroll, _root)) = controls
                .overview_scroll_roots
                .iter()
                .find_map(|(entity, root)| (root.0 == Route::Overview).then_some((entity, *root)))
            else {
                return;
            };
            let (Some(tile_rect), Some(viewport)) =
                (geometry.rect(health_tile), geometry.rect(scroll))
            else {
                return;
            };
            if request_scroll(&mut commands, scroll, tile_rect, viewport) {
                commands.insert_resource(CaptureScrollSettled);
            }
        }
        CaptureSection::OverviewResourceGaugeCard => {
            let Ok(resource_card) = controls.resource_gauge_cards.single() else {
                return;
            };
            let Some((scroll, _root)) = controls
                .overview_scroll_roots
                .iter()
                .find_map(|(entity, root)| (root.0 == Route::Overview).then_some((entity, *root)))
            else {
                return;
            };
            let (Some(card_rect), Some(viewport)) =
                (geometry.rect(resource_card), geometry.rect(scroll))
            else {
                return;
            };
            if request_scroll(&mut commands, scroll, card_rect, viewport) {
                commands.insert_resource(CaptureScrollSettled);
            }
        }
        CaptureSection::OverviewPolicyGroupCard => {
            let Ok(policy_card) = controls.policy_group_cards.single() else {
                return;
            };
            let Some((scroll, _root)) = controls
                .overview_scroll_roots
                .iter()
                .find_map(|(entity, root)| (root.0 == Route::Overview).then_some((entity, *root)))
            else {
                return;
            };
            let (Some(card_rect), Some(viewport)) =
                (geometry.rect(policy_card), geometry.rect(scroll))
            else {
                return;
            };
            if request_scroll(&mut commands, scroll, card_rect, viewport) {
                commands.insert_resource(CaptureScrollSettled);
            }
        }
        CaptureSection::OverviewPolicyGroupPicker => {
            let Ok(policy_card) = controls.policy_group_cards.single() else {
                return;
            };
            let Some((scroll, _root)) = controls
                .overview_scroll_roots
                .iter()
                .find_map(|(entity, root)| (root.0 == Route::Overview).then_some((entity, *root)))
            else {
                return;
            };
            let (Some(card_rect), Some(viewport)) =
                (geometry.rect(policy_card), geometry.rect(scroll))
            else {
                return;
            };
            if request_scroll(&mut commands, scroll, card_rect, viewport) {
                if !*policy_picker_fired
                    && let Some(tile) = controls.policy_group_tiles.iter().next()
                {
                    commands.trigger(Activate { entity: tile });
                    *policy_picker_fired = true;
                }
                // Settle on the picker's own state, not on the frame the
                // activation was queued: the modal is open only once the
                // owner's typed transition has been applied and re-skinned.
                if *policy_picker_fired
                    && matches!(
                        controls.picker_state.as_deref(),
                        Some(PolicyGroupPickerState::Open { .. })
                    )
                {
                    commands.insert_resource(CaptureScrollSettled);
                }
            }
        }
    }
}

/// Rendered frames to wait before declaring readiness: enough for the
/// scene to mount, fonts to shape and several presented frames to land,
/// still fast enough that the capture budget stays seconds, not minutes.
const CAPTURE_READY_FRAME: u32 = 60;

/// The minimum recorded samples before a LIVE capture may fire. The
/// trend chart draws nothing for a single-sample series (one point has no
/// segment — the widget pins it to the newest edge, chart.rs), so a live
/// screenshot taken one sample in would show an indistinguishable-from-
/// empty plot. Two recorded samples project the first drawable segment;
/// three make the readiness robust against one anomalous tick.
const LIVE_MIN_TREND_SAMPLES: usize = 3;

/// The live run's readiness decision: the pump must have delivered at
/// least one snapshot (never the pre-sample placeholder) *and* the trend
/// ring must hold a drawable sample count. A run without a ring (no pump
/// mounted) passes on the delivered-snapshot latch alone. Pure function.
fn live_trend_ready(snapshot_seen: bool, ring_len: Option<usize>) -> bool {
    if !snapshot_seen {
        return false;
    }
    ring_len.is_none_or(|len| len >= LIVE_MIN_TREND_SAMPLES)
}

#[derive(Resource, Default)]
struct CaptureProgress {
    frames: u32,
    done: bool,
}

/// Observe real surfaces; no route-only frame can emit an interaction receipt.
#[derive(SystemParam)]
pub struct MarkerInputs<'w, 's> {
    progress: ResMut<'w, CaptureProgress>,
    path: Res<'w, CaptureMarkerPath>,
    wait: Res<'w, WaitForLiveSnapshot>,
    interaction: Option<Res<'w, InteractionCapture>>,
    observed: Option<Res<'w, ObservedInteraction>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    seen: Option<Res<'w, PumpSnapshotSeen>>,
    history: Option<Res<'w, TrafficHistory>>,
    mode: Option<Res<'w, ThemeMode>>,
    appearance: Option<Res<'w, SystemAppearance>>,
    route: Option<Res<'w, ActiveRoute>>,
    section: Option<Res<'w, CaptureSectionTarget>>,
    scroll_settled: Option<Res<'w, CaptureScrollSettled>>,
    chrome: Option<Res<'w, ShellChromeReceipt>>,
    rem_size: Option<Res<'w, RemSize>>,
    snapshot: Option<Res<'w, LatestSurfaceSnapshot>>,
}
fn write_capture_marker(mut marker: MarkerInputs, rows: primary_content::ConnectionRows) {
    if marker.progress.done {
        return;
    }
    marker.progress.frames += 1;
    let frames = marker.progress.frames;
    if frames < CAPTURE_READY_FRAME {
        return;
    }
    let waiting_for_scroll = marker.section.as_deref().is_some_and(|target| {
        matches!(
            target.0,
            CaptureSection::GlobeCard
                | CaptureSection::OverviewServiceHealthCard
                | CaptureSection::OverviewResourceGaugeCard
                | CaptureSection::OverviewPolicyGroupCard
                | CaptureSection::OverviewPolicyGroupPicker
        )
    });
    if waiting_for_scroll && marker.scroll_settled.is_none() {
        return;
    }
    let bounds = if let Some(interaction) = &marker.interaction {
        if !interaction.activated {
            return;
        }
        let Some(bounds) = marker.observed.as_ref().and_then(|observed| observed.0) else {
            return;
        };
        let Ok(window) = marker.windows.single() else {
            return;
        };
        if !visible_bounds(
            bounds[0],
            bounds[1],
            bounds[2],
            bounds[3],
            window.physical_width() as f32,
            window.physical_height() as f32,
        ) {
            if frames == CAPTURE_READY_FRAME {
                eprintln!(
                    "capture blocked: bounds={bounds:?} viewport={}x{}",
                    window.physical_width(),
                    window.physical_height()
                );
            }
            return;
        }
        Some(bounds)
    } else {
        None
    };
    if marker.wait.0
        && !live_trend_ready(
            marker.seen.as_ref().is_some_and(|seen| seen.0),
            marker.history.as_ref().map(|history| history.len()),
        )
    {
        return;
    }
    let skin = resolved_skin(
        marker.mode.as_ref().map(|mode| mode.0).unwrap_or_default(),
        marker
            .appearance
            .as_ref()
            .map(|appearance| appearance.0)
            .unwrap_or_default(),
    );
    let route = marker
        .route
        .as_ref()
        .and_then(|route| route.0)
        .or_else(page_from_env)
        .unwrap_or_default();
    let mut line = capture_marker_line(route, skin);
    if let Some(interaction) = &marker.interaction {
        line = format!(
            "{} scenario={} activated=true",
            line.trim_end(),
            interaction.feature.spec().id
        );
        if let Some(bounds) = bounds {
            line.push_str(&format!(
                " bounds={},{},{},{}",
                bounds[0], bounds[1], bounds[2], bounds[3]
            ));
        }
        line.push('\n');
    }
    line.push_str(&chrome_line(&marker));
    // An interaction can intentionally scroll to the target. Only the native
    // untouched demo frame can attest to the first row at page entry.
    if route == Route::Connections
        && marker.interaction.is_none()
        && marker.section.is_none()
        && !marker.wait.0
    {
        let Ok(window) = marker.windows.single() else {
            return;
        };
        let Some(content) = rows.measure(window).to_marker_line() else {
            return;
        };
        line.push_str(&content);
    }
    if fs::write(&marker.path.0, line).is_ok() {
        marker.progress.done = true;
    }
}

/// The chrome line for this frame: the geometry the shell really painted.
///
/// The receipt is what the space-utilization judge measures a frame against,
/// so it travels with the frame: a judge that had to remember the page
/// margin or the shell air would be measuring a box no surface drew. A frame
/// whose layout has not been measured yet publishes no line, and the judge
/// reports it rather than measuring it against a number the shell kept.
fn chrome_line(marker: &MarkerInputs) -> String {
    let (Some(receipt), Some(window)) = (marker.chrome.as_ref(), marker.windows.single().ok())
    else {
        return String::new();
    };
    let expansion = marker
        .snapshot
        .as_ref()
        .and_then(|snapshot| {
            snapshot
                .0
                .pages
                .settings
                .data
                .as_ref()
                .map(|settings| settings.sidebar_expansion)
        })
        .unwrap_or_default();
    shell_chrome_facts(
        (window.width(), window.height()),
        page_scale_percent(marker.rem_size.as_deref()),
        expansion,
        &receipt.0,
    )
    .map(|facts| facts.to_marker_line())
    .unwrap_or_default()
}

fn write_interaction_marker(
    commit: On<CaptureInteractionCommitted>,
    marker: Res<CaptureMarkerPath>,
) {
    let path = marker.0.with_extension("interaction");
    let line = format!(
        "CAPTURE_INTERACTION scenario={} readback={}\n",
        commit.scenario, commit.readback
    );
    let _ = fs::write(path, line);
}

fn visible_bounds(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> bool {
    [x, y, width, height, viewport_width, viewport_height]
        .iter()
        .all(|value| value.is_finite())
        && width > 0.0
        && height > 0.0
        && x >= 0.0
        && y >= 0.0
        && x + width <= viewport_width
        && y + height <= viewport_height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_or_unlaid_out_confirmation_cannot_emit_readiness() {
        assert!(!visible_bounds(120.0, 374.0, 420.0, 176.0, 720.0, 480.0));
        assert!(visible_bounds(120.0, 140.0, 420.0, 176.0, 720.0, 480.0));
        assert!(!visible_bounds(0.0, 0.0, 0.0, 0.0, 720.0, 480.0));
        assert!(!visible_bounds(f32::NAN, 0.0, 420.0, 176.0, 720.0, 480.0));
    }

    #[test]
    fn skin_parses_every_shared_skin_and_rejects_junk() {
        assert_eq!(parse_skin("dark"), Some(ThemeSkin::Dark));
        assert_eq!(parse_skin("light"), Some(ThemeSkin::Light));
        assert_eq!(parse_skin("forest"), Some(ThemeSkin::Forest));
        assert_eq!(parse_skin("EyeForest"), Some(ThemeSkin::Forest));
        assert_eq!(parse_skin("amoled"), Some(ThemeSkin::Amoled));
        assert_eq!(parse_skin("pitch-black"), Some(ThemeSkin::Amoled));
        assert_eq!(parse_skin(" LIGHT "), Some(ThemeSkin::Light));
        assert_eq!(parse_skin("Dark"), Some(ThemeSkin::Dark));
        assert_eq!(parse_skin("blue"), None);
        assert_eq!(parse_skin(""), None);
        assert_eq!(parse_skin("system"), None, "system is not a skin");
    }

    #[test]
    fn font_scale_parses_a_positive_multiplier_and_rejects_junk() {
        assert_eq!(parse_font_scale("1.0"), Some(1.0));
        assert_eq!(parse_font_scale(" 1.5 "), Some(1.5));
        assert_eq!(parse_font_scale("2"), Some(2.0));
        assert_eq!(parse_font_scale("0"), None);
        assert_eq!(parse_font_scale("-1.0"), None);
        assert_eq!(parse_font_scale("nan"), None);
        assert_eq!(parse_font_scale("inf"), None);
        assert_eq!(parse_font_scale("big"), None);
    }

    #[test]
    fn window_size_parses_wxh_and_rejects_junk() {
        assert_eq!(parse_window_size("1180x760"), Some((1180, 760)));
        assert_eq!(parse_window_size(" 800x600 "), Some((800, 600)));
        assert_eq!(parse_window_size("1180"), None);
        assert_eq!(parse_window_size("1180x"), None);
        assert_eq!(parse_window_size("x760"), None);
        assert_eq!(parse_window_size("0x100"), None);
        assert_eq!(parse_window_size("-5x100"), None);
        assert_eq!(parse_window_size("axb"), None);
    }

    #[test]
    fn page_parses_all_eleven_routes_and_rejects_junk() {
        assert_eq!(parse_page("overview"), Some(Route::Overview));
        assert_eq!(parse_page("proxies"), Some(Route::Proxies));
        assert_eq!(parse_page("PROFILES"), Some(Route::Profiles));
        assert_eq!(parse_page("rules"), Some(Route::Rules));
        assert_eq!(parse_page("connections"), Some(Route::Connections));
        assert_eq!(parse_page("logs"), Some(Route::Logs));
        assert_eq!(parse_page("dns"), Some(Route::Dns));
        assert_eq!(parse_page("doctor"), Some(Route::Doctor));
        assert_eq!(parse_page("app_routing"), Some(Route::AppRouting));
        assert_eq!(parse_page("app-routing"), Some(Route::AppRouting));
        assert_eq!(parse_page("sync"), Some(Route::Sync));
        assert_eq!(parse_page("settings"), Some(Route::Settings));
        assert_eq!(parse_page("about"), Some(Route::Settings));
        assert_eq!(parse_page("font-license"), Some(Route::Settings));
        assert_eq!(parse_page("invalid_page"), None);
    }

    #[test]
    fn globe_capture_section_targets_the_overview_route() {
        assert_eq!(parse_page("globe"), Some(Route::Overview));
        assert_eq!(parse_section("globe"), Some(CaptureSection::GlobeCard));
        assert_eq!(parse_page("resource-gauges"), Some(Route::Overview));
        assert_eq!(
            parse_section("resource-gauges"),
            Some(CaptureSection::OverviewResourceGaugeCard)
        );
        assert_eq!(parse_page("policy-groups"), Some(Route::Overview));
        assert_eq!(
            parse_section("policy-groups"),
            Some(CaptureSection::OverviewPolicyGroupCard)
        );
        assert_eq!(parse_page("policy-picker"), Some(Route::Overview));
        assert_eq!(
            parse_section("policy-picker"),
            Some(CaptureSection::OverviewPolicyGroupPicker)
        );
    }

    #[test]
    fn marker_line_names_the_route_and_skin() {
        assert_eq!(
            capture_marker_line(Route::Overview, ThemeSkin::Dark),
            "CAPTURE_READY page=overview skin=dark\n"
        );
        assert_eq!(
            capture_marker_line(Route::Proxies, ThemeSkin::Light),
            "CAPTURE_READY page=proxies skin=light\n"
        );
        assert_eq!(
            capture_marker_line(Route::Settings, ThemeSkin::Forest),
            "CAPTURE_READY page=settings skin=forest\n"
        );
        assert_eq!(
            capture_marker_line(Route::Sync, ThemeSkin::Amoled),
            "CAPTURE_READY page=sync skin=amoled\n"
        );
    }

    /// The live readiness gate: the delivered-snapshot latch alone is not
    /// enough — a drawable trend (≥ `LIVE_MIN_TREND_SAMPLES` recorded
    /// samples) is required; a run without a ring falls back to the latch.
    #[test]
    fn live_trend_ready_needs_a_drawable_ring() {
        assert!(!live_trend_ready(false, Some(5)), "nothing delivered yet");
        assert!(!live_trend_ready(true, Some(0)), "no samples recorded");
        assert!(!live_trend_ready(true, Some(1)), "one point draws nothing");
        assert!(!live_trend_ready(true, Some(2)));
        assert!(
            live_trend_ready(true, Some(LIVE_MIN_TREND_SAMPLES)),
            "the trend is drawable"
        );
        assert!(
            live_trend_ready(true, None),
            "no ring mounted: the latch decides"
        );
    }
}
