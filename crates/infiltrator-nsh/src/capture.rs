//! Native capture backend for NSH pixel receipts (feature `capture-tools`).
//!
//! The capture host mounts the real product `App` on a deterministic shared
//! fixture snapshot in an isolated compositor. It drives the product's own
//! widgets through their GTK actions, renders the settled child widget tree
//! offscreen as `rendered-frame.png`, and only then publishes `CAPTURE_READY`
//! with the real interaction bounds. Nothing here writes product state or
//! connects a Core.

mod chrome;
mod fixture;
mod geometry;
mod gtk;
mod keyboard;
mod render;
mod scenario;
mod scenario_plans;

use crate::route::Route;
use crate::store::queue_host;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::shell_sidebar_preference::SidebarExpansionPreference;
use nsh_platform_linux::gtk4::glib::ExitCode;
use scenario::CaptureScenario;
use std::env;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set before the product root mounts so the root declares an undecorated
/// capture window (no compositor shadow padding around the viewport).
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether this process was started by the native receipt capture backend.
pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Whether the capture marker environment requests capture mode.
pub fn requested() -> bool {
    env::var_os("INFILTRATOR_CAPTURE_MARKER").is_some_and(|value| !value.is_empty())
}

/// The requested scenario of one capture row: either no interaction, a
/// business this backend knows how to activate, or a name it cannot activate.
#[derive(Clone, Debug)]
pub(crate) enum ScenarioSelection {
    None,
    Unknown(String),
    Known(CaptureScenario),
}

impl ScenarioSelection {
    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Unknown(name) => Some(name),
            Self::Known(scenario) => Some(scenario.name()),
        }
    }

    pub(crate) fn plan(&self) -> Option<scenario::ScenarioPlan> {
        match self {
            Self::Known(scenario) => Some(scenario.plan()),
            Self::None | Self::Unknown(_) => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CaptureSettings {
    pub(crate) page_marker: String,
    pub(crate) route: Route,
    pub(crate) skin_setting: &'static str,
    pub(crate) window_size: (i32, i32),
    pub(crate) sidebar: SidebarExpansionPreference,
    pub(crate) language: LanguagePreference,
    pub(crate) scenario: ScenarioSelection,
    pub(crate) marker: PathBuf,
    pub(crate) rendered_frame: PathBuf,
}

impl CaptureSettings {
    pub fn from_env() -> Self {
        let page_marker = env::var("INFILTRATOR_PAGE").unwrap_or_else(|_| "overview".into());
        let Some(route) = route_for(&page_marker) else {
            log::error!("native capture: unknown page selector {page_marker:?}");
            process::exit(2);
        };
        let raw_skin = env::var("INFILTRATOR_SKIN").unwrap_or_else(|_| "dark".into());
        let skin_setting = match raw_skin.trim().to_ascii_lowercase().as_str() {
            "light" => "light",
            "forest" => "forest",
            "amoled" => "amoled",
            "dark" => "dark",
            other => {
                log::error!("native capture: unknown skin {other:?}");
                process::exit(2);
            }
        };
        let raw_size = env::var("INFILTRATOR_WINDOW_SIZE").unwrap_or_else(|_| "1180x780".into());
        let Some((w, h)) = raw_size.split_once('x') else {
            log::error!("native capture: window size must be WxH, got {raw_size:?}");
            process::exit(2);
        };
        let (Ok(window_width), Ok(window_height)) = (w.parse::<i32>(), h.parse::<i32>()) else {
            log::error!("native capture: window size must be WxH, got {raw_size:?}");
            process::exit(2);
        };
        if window_width <= 0 || window_height <= 0 {
            log::error!("native capture: window size must be positive, got {raw_size:?}");
            process::exit(2);
        }
        let sidebar = match env::var("INFILTRATOR_SIDEBAR_EXPANSION").as_deref() {
            Ok("collapsed") => SidebarExpansionPreference::Collapsed,
            Ok("expanded") | Err(_) => SidebarExpansionPreference::Expanded,
            Ok(other) => {
                log::error!("native capture: unknown sidebar expansion {other:?}");
                process::exit(2);
            }
        };
        let raw_lang = env::var("INFILTRATOR_CAPTURE_LANG")
            .or_else(|_| env::var("INFILTRATOR_LANG"))
            .unwrap_or_else(|_| "zh-CN".into());
        let language = match raw_lang.trim() {
            "en-US" | "en" => LanguagePreference::English,
            "zh-CN" | "zh" => LanguagePreference::SimplifiedChinese,
            other => {
                log::error!("native capture: locale must be zh-CN or en-US, got {other:?}");
                process::exit(2);
            }
        };
        let scenario = match env::var("INFILTRATOR_SCENARIO")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
        {
            None => ScenarioSelection::None,
            Some(name) => match CaptureScenario::parse(&name) {
                Some(known) => ScenarioSelection::Known(known),
                None => {
                    log::error!("native capture: scenario {name:?} is not in the parity catalogue");
                    ScenarioSelection::Unknown(name)
                }
            },
        };
        let marker = PathBuf::from(env::var("INFILTRATOR_CAPTURE_MARKER").unwrap_or_else(|_| {
            log::error!("native capture: INFILTRATOR_CAPTURE_MARKER is required");
            process::exit(2);
        }));
        let rendered_frame = env::var("INFILTRATOR_CAPTURE_RENDERED_FRAME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                marker
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join("rendered-frame.png")
            });
        Self {
            page_marker,
            route,
            skin_setting,
            window_size: (window_width, window_height),
            sidebar,
            language,
            scenario,
            marker,
            rendered_frame,
        }
    }
}

fn route_for(raw: &str) -> Option<Route> {
    match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "overview" | "home" => Some(Route::Overview),
        "proxies" => Some(Route::Proxies),
        "profiles" => Some(Route::Profiles),
        "rules" => Some(Route::Rules),
        "connections" => Some(Route::Connections),
        "logs" => Some(Route::Logs),
        "traffic" => Some(Route::Traffic),
        "dns" => Some(Route::Dns),
        "doctor" => Some(Route::Doctor),
        "app_routing" => Some(Route::AppRouting),
        "sync" => Some(Route::Sync),
        "settings" => Some(Route::Settings),
        "tools" => Some(Route::Tools),
        "about" => Some(Route::About),
        "disclaimer" => Some(Route::Disclaimer),
        "licenses" => Some(Route::Licenses),
        "editor" => Some(Route::Editor),
        "runtime" => Some(Route::Runtime),
        _ => None,
    }
}

/// Runs the NSH product window in native capture mode.
pub fn run() -> ExitCode {
    ACTIVE.store(true, Ordering::SeqCst);
    let settings = CaptureSettings::from_env();
    let snapshot = fixture::snapshot(&settings);
    queue_host(fixture::host(snapshot, settings.scenario.name()));
    crate::queue_initial_route(settings.route);
    gtk::install_driver(settings.clone());
    gtk::spawn_driver_thread();
    let title = format!("MusicFrog NSH Capture {}", settings.page_marker);
    nsh_platform_linux::run_app(
        nsh_platform_linux::AppSource::Rust(nsh_platform_linux::Root::of::<crate::App>()),
        nsh_platform_linux::AppOptions {
            title,
            app_id: "com.musicfrog.capture.nsh".into(),
            size: settings.window_size,
            ..Default::default()
        },
    )
}
