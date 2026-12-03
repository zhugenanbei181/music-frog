//! Iced desktop composition root.
//!
//! This module owns desktop-only process concerns: single-instance locking,
//! crash recovery, filesystem setup, and native window composition. The
//! `view`, `update`, and shared surface model modules remain inbound UI code;
//! they are not the place to decide how a desktop host is bootstrapped.

#[cfg(feature = "capture-tools")]
use crate::demo::{self, DemoEnv};
use crate::state::AppState;
use crate::surface::SurfaceBridge;
use crate::types::message::bus::Message;
use crate::window_chrome::present_main_window;
use iced::daemon;
use iced::window::Id;
use infiltrator_application::surface_application::SurfacePump;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_desktop::crash::write_sanitized_report;
use infiltrator_desktop::exit_cleanup::{install, run_now};
use infiltrator_desktop::product::{DesktopProductSession, DesktopProductSessionHandle};
use infiltrator_desktop::startup_host::{self, HostStartupPlan, HostWindowOperation};
use infiltrator_desktop::storage::home_dir;
use infiltrator_shared::effect_assets::FontFace;
use lurker_core_contract::error::{ErrorCode, Failure};
use single_instance::SingleInstance;
use std::backtrace::Backtrace;
use std::env::temp_dir;
use std::fs::{File, create_dir_all};
use std::io::Write;
use std::panic;
use std::path::Path;
use std::sync::Arc;

/// Run the desktop product composition.
pub fn run() -> iced::Result {
    #[cfg(feature = "capture-tools")]
    {
        let demo_env = DemoEnv::from_environment();
        if demo_env.enabled {
            return demo::run(demo_env);
        }
    }

    run_production(None)
}

/// Run the Iced desktop product with the application-owned shared surface
/// pump. The pump is retained by the Iced bridge, while all reads and runtime
/// details remain below the desktop/application composition boundary.
pub fn run_with_surface_pump(pump: SurfacePump) -> iced::Result {
    run_production(Some(SurfaceBridge::from_pump(pump)))
}

fn run_production(surface_bridge: Option<SurfaceBridge>) -> iced::Result {
    let _termination_handler = match install() {
        Ok(handler) => Some(handler),
        Err(error) => {
            eprintln!("failed to install process termination cleanup: {error}");
            None
        }
    };
    let exit_cleanup: Arc<dyn Fn() + Send + Sync> = Arc::new(run_now);
    let log_dir = home_dir().unwrap_or_else(|_| temp_dir());
    let _ = create_dir_all(&log_dir);
    let crash_log_path = log_dir.join("infiltrator_crash.log");

    let instance = match SingleInstance::new("com.musicfrog.infiltrator") {
        Ok(instance) => instance,
        Err(error) => {
            if let Ok(mut file) = File::create(log_dir.join("startup_critical.log")) {
                let _ = file.write_all(format!("Mutex failure: {error}\n").as_bytes());
            }
            return Ok(());
        }
    };
    if !instance.is_single() {
        return Ok(());
    }

    // The host reads the persisted startup policy before the first window
    // exists: the plan decides whether that window is presented at all and
    // which Core action the startup path owes.
    let (startup_plan, startup_failure) = match startup_host::read_startup_plan_blocking() {
        Ok(plan) => (plan, None),
        Err(failure) => {
            log::warn!("the host could not read the persisted startup policy: {failure}");
            (HostStartupPlan::interactive(), Some(failure))
        }
    };

    panic::set_hook(Box::new(move |info| {
        run_now();
        let message = info.to_string();
        if let Ok(mut file) = File::create(&crash_log_path) {
            let _ = file.write_all(message.as_bytes());
        }
        eprintln!("PANIC: {message}");
        write_sanitized_crash_report(&log_dir, &message);
    }));

    let (session, composition_failure) = if surface_bridge.is_none() {
        match DesktopProductSession::open(SurfaceKind::IcedDesktop) {
            Ok(session) => (Some(session.into_shared()), None),
            Err(error) => (
                None,
                Some(Failure::new(ErrorCode::NotReady, error.to_string(), true)),
            ),
        }
    } else {
        (None, None)
    };
    let initial_binding = session.as_ref().and_then(|session| session.binding().ok());
    let surface_bridge = surface_bridge.or_else(|| {
        initial_binding
            .as_ref()
            .map(|binding| SurfaceBridge::from_pump(binding.surface_pump.clone()))
    });
    let product_session: Option<DesktopProductSessionHandle> = session.clone();
    let initializer = move || {
        let (mut state, startup_task) = AppState::new_with_startup_plan(startup_plan);
        let mut tasks = vec![startup_task];
        if let Some(product_session) = product_session.clone() {
            match state.attach_desktop_product_session(product_session) {
                Ok(profiles_task) => {
                    tasks.push(profiles_task);
                    // The host's startup plan connects the active profile
                    // through the Core owner it just composed.
                    tasks.push(state.issue_host_core_action());
                }
                Err(failure) => {
                    state.runtime.host_composition_failure = Some(failure.clone());
                    state.runtime.fail_lifecycle(failure.clone());
                    state.shell.error_msg = Some(failure.message);
                }
            }
        }
        state.runtime.host_composition_failure = composition_failure.clone();
        if let Some(failure) = composition_failure.clone() {
            state.runtime.fail_lifecycle(failure.clone());
            state.shell.error_msg = Some(failure.message);
        }
        if let Some(failure) = startup_failure.clone() {
            state.shell.error_msg = Some(failure.message);
        }
        if let Some(bridge) = surface_bridge.clone() {
            state.attach_surface_bridge(bridge);
        }
        if startup_plan.window_operation() == HostWindowOperation::Present
            || state.shell.tray_controller.is_none()
            || state.product_session.is_none()
        {
            tasks.push(present_main_window());
        }
        state.attach_exit_cleanup(exit_cleanup.clone());
        (state, iced::Task::batch(tasks))
    };

    let mut app = daemon(initializer, AppState::update, daemon_view)
        .title(daemon_title)
        .theme(daemon_theme)
        .subscription(AppState::subscription);
    for font_data in FontFace::all_bytes() {
        app = app.font(font_data);
    }
    let result = app
        .default_font(iced::Font::with_name("HarmonyOS Sans SC"))
        .run();
    drop(session);
    result
}

fn daemon_view<'a>(state: &'a AppState, _window: Id) -> iced::Element<'a, Message> {
    state.view()
}

fn daemon_title(state: &AppState, _window: Id) -> String {
    state.title()
}

fn daemon_theme(state: &AppState, _window: Id) -> iced::Theme {
    state.theme()
}

fn write_sanitized_crash_report(log_dir: &Path, panic_message: &str) {
    let _ = panic::catch_unwind(panic::AssertUnwindSafe(|| {
        let backtrace = Backtrace::force_capture().to_string();
        write_sanitized_report(
            log_dir,
            panic_message,
            env!("CARGO_PKG_VERSION"),
            &crate::backtrace_summary(&backtrace),
        );
    }));
}
