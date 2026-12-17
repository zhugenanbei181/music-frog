//! Headless Slint platform and the harness that drives the real callbacks.
//!
//! The harness owns a real [`AppWindow`] with the product callbacks registered,
//! so every gesture below runs the same code the running product runs. It
//! reports the owner actions the surface dispatched and the typed failure the
//! surface raised, plus the owner-visible projection the surface wrote.
//!
//! The harness must be created and used on one thread: Slint components are
//! bound to the thread that created them.

use super::{FailureObserver, install_failure_observer};
use crate::callbacks;
use crate::lumen_projection;
use crate::surface::focus_ime::KeyDispatchOutcome;
use crate::surface::focus_ime::SlintKeyboardDispatcher;
use crate::surface::workbenches::Workbenches;
use crate::widget_vocabulary;
use crate::{
    AppWindow, ObservationRow, PageChromeBand, PageFilterBand, SlintAction, SlintProductHost,
    SurfaceSnapshot, WorkbenchItem, WorkerRequest, page_chrome_driver,
};
use infiltrator_contract::ProductVersion;
use infiltrator_contract::cadence::RenderCadence;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::ime::ImeCompositionAction;
use infiltrator_contract::ime::ImeCompositionEvent;
use infiltrator_contract::ime::ImeCursorRect;
use infiltrator_contract::ime::ImeFocusPlan;
use infiltrator_contract::ime::ImePhase;
use infiltrator_contract::ime::ImeViewport;
use infiltrator_contract::responsive_viewport::ViewportTier;
use infiltrator_contract::shortcuts::KeyModifiers;
use lurker_core_contract::error::{ErrorCode, Failure};
use slint::ComponentHandle;
use slint::Model;
use slint::platform;
use slint::platform::software_renderer;
use slint::platform::{EventLoopProxy, Platform, PlatformError, WindowAdapter};
use std::cell::{Cell, RefCell};
use std::mem;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread;

/// A queued event loop callback that the harness runs on demand.
type QueuedEvent = Box<dyn FnOnce() + Send>;

/// Events the surface scheduled on the event loop, tagged with the thread that
/// scheduled them so every harness only runs the events of its own window.
static QUEUED_EVENTS: Mutex<Vec<(thread::ThreadId, QueuedEvent)>> = Mutex::new(Vec::new());

thread_local! {
    /// Whether this thread already installed the headless Slint platform.
    #[allow(clippy::missing_const_for_thread_local)]
    static PLATFORM_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// The outcome of one driven surface gesture.
#[derive(Debug)]
pub enum SurfaceOutcome {
    /// The surface dispatched these owner actions. An empty list means the
    /// gesture was handled by the surface without an owner command.
    Dispatched(Vec<SlintAction>),
    /// The surface refused the gesture. The typed failure was projected to the
    /// owner-visible notice.
    Rejected {
        /// The typed failure the surface raised.
        failure: Failure,
        /// Owner actions the surface dispatched before refusing.
        actions: Vec<SlintAction>,
    },
}

/// A headless Slint surface that drives the real product callbacks.
pub struct SurfaceHarness {
    window: AppWindow,
    requests: Receiver<WorkerRequest>,
    latest: Arc<Mutex<Option<SurfaceSnapshot>>>,
    workbenches: Arc<Workbenches>,
    failures: Rc<RefCell<Vec<Failure>>>,
    previous_observer: Option<FailureObserver>,
    reads: Cell<u32>,
    dispatcher: RefCell<SlintKeyboardDispatcher>,
}

impl SurfaceHarness {
    /// Creates a headless surface with the real callbacks registered.
    ///
    /// `snapshot` is the owner snapshot the surface observes; `None` models an
    /// owner that has not published its first snapshot yet.
    pub fn new(snapshot: Option<SurfaceSnapshot>) -> Result<Self, PlatformError> {
        install_headless_platform();
        let window = AppWindow::new()?;
        // The product entry point publishes the version through
        // `project_initial`; a harness that constructed its window directly
        // would otherwise show the empty non-authoritative default that
        // REL-0752 deliberately left in `ProductIdentity.version`. The one
        // version owner is injected here so a driven surface reads the same
        // identity fact the running product reads.
        window.set_product_version(ProductVersion::SEMVER.into());
        let (requests, receiver) = channel::<WorkerRequest>();
        let latest = Arc::new(Mutex::new(snapshot));
        let workbenches = Arc::new(Workbenches::default());
        callbacks::register_callbacks(
            &window,
            requests,
            Arc::clone(&latest),
            Arc::clone(&workbenches),
        );
        let failures = Rc::new(RefCell::new(Vec::new()));
        let observed = Rc::clone(&failures);
        let observer: FailureObserver = Rc::new(move |failure: Failure| {
            observed.borrow_mut().push(failure);
        });
        let previous_observer = install_failure_observer(observer);
        Ok(Self {
            window,
            requests: receiver,
            latest,
            workbenches,
            failures,
            previous_observer,
            reads: Cell::new(0),
            dispatcher: RefCell::new(SlintKeyboardDispatcher::new()),
        })
    }

    /// Publishes an owner snapshot to the surface, exactly as the owner worker
    /// does when the shared owner hands over a new snapshot.
    pub fn publish_snapshot(&self, snapshot: SurfaceSnapshot) {
        if let Ok(mut latest) = self.latest.lock() {
            *latest = Some(snapshot.clone());
        }
        lumen_projection::project_snapshot(&self.window, &snapshot, None);
        self.window
            .invoke_profile_settings_observation_changed(true);
        lumen_projection::project_workbench(&self.window, &snapshot, &self.workbenches);
    }

    /// Dispatches a key event through the surface keyboard and IME model.
    pub fn dispatch_key(&self, key: &str, modifiers: KeyModifiers) -> KeyDispatchOutcome {
        self.dispatcher.borrow_mut().dispatch_key(key, modifiers)
    }

    /// Feeds an IME composition event to the active composition session.
    pub fn feed_ime_event(&self, event: ImeCompositionEvent) -> ImeCompositionAction {
        self.dispatcher.borrow_mut().ime_mut().apply_event(event)
    }

    /// The current phase of the IME composition session.
    pub fn ime_phase(&self) -> ImePhase {
        self.dispatcher.borrow().ime().phase()
    }

    /// Computes the focus plan for the given viewport.
    pub fn ime_focus_plan(&self, viewport: ImeViewport) -> ImeFocusPlan {
        self.dispatcher.borrow().ime().focus_plan(viewport)
    }

    /// Sets the active caret position for candidate window placement.
    pub fn set_ime_cursor_rect(&self, rect: Option<ImeCursorRect>) {
        self.dispatcher.borrow_mut().ime_mut().set_cursor_rect(rect);
    }

    /// Updates window focus and returns the corresponding cadence.
    pub fn set_window_focus(&self, focused: bool) -> RenderCadence {
        self.window.set_window_focused(focused);
        self.dispatcher.borrow_mut().set_window_focus(focused)
    }

    /// Sets the count of focusable items for Tab navigation.
    pub fn set_focusable_count(&self, count: usize) {
        self.dispatcher.borrow_mut().set_focusable_count(count);
    }

    /// The current focused item index.
    pub fn current_focus_index(&self) -> usize {
        self.dispatcher.borrow().current_focus_index()
    }

    /// The window the harness drives.
    ///
    /// A test that needs the surface state a capture path publishes reads it
    /// from this window, so the capture path and the test observe the same
    /// surface.
    pub fn window(&self) -> &AppWindow {
        &self.window
    }

    /// Runs the events the surface scheduled on the event loop of this thread.
    ///
    /// A projection the page schedules is delivered on the next turn of the
    /// event loop, so a test that drives a page's own business runs the
    /// pending events before it reads the page.
    pub fn run_pending_events(&self) {
        self.drain_events();
    }

    /// The workbench reducers the surface owns.
    ///
    /// A capture activation projects the workbench page it opens, so a test
    /// that activates a scenario drives the same reducers the product drives.
    pub fn workbenches(&self) -> &Workbenches {
        &self.workbenches
    }

    /// Drives rendered controls with real platform events and records only
    /// the actions routed through the product's registered callbacks.
    pub fn drive_window(&self, gesture: impl FnOnce(&AppWindow)) -> SurfaceOutcome {
        self.drive(|| gesture(&self.window))
    }

    /// Routes already-queued settings gestures through the production
    /// worker reducer, using an isolated host's independent current snapshot.
    pub fn route_profile_settings(
        &self,
        host: &dyn SlintProductHost,
    ) -> Result<usize, &'static str> {
        self.drain_events();
        let mut routed = 0;
        while let Ok(request) = self.requests.try_recv() {
            match request {
                WorkerRequest::ProfileSettings(request) => {
                    let reply = request.route(host);
                    let snapshot = self.latest.lock().ok().and_then(|state| state.clone());
                    reply.project(&self.window, snapshot.as_ref());
                    routed += 1;
                }
                WorkerRequest::Read => self.reads.set(self.reads.get() + 1),
                WorkerRequest::Action(_) | WorkerRequest::ProfileUrlImport(_) => {
                    return Err("unexpected non-settings action");
                }
            }
        }
        Ok(routed)
    }

    /// Drives the real `navigate` callback.
    pub fn navigate(&self, page: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_navigate(page.into()))
    }

    /// Drives the real title-bar search callback.
    pub fn title_bar_search(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_title_bar_search_clicked())
    }

    /// Drives the real `set-route-mode` callback.
    pub fn set_route_mode(&self, mode: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| {
            window.invoke_set_route_mode(widget_vocabulary::route_mode_from_action_name(mode))
        })
    }

    /// Drives the real `set-network-mode` callback.
    pub fn set_network_mode(&self, mode: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| {
            window.invoke_set_network_mode(widget_vocabulary::network_mode_from_action_name(mode))
        })
    }

    /// Drives the real `select-proxy` callback.
    pub fn select_proxy(&self, group: &str, node: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_select_proxy(group.into(), node.into()))
    }

    /// Drives the real `test-proxy` callback.
    pub fn test_proxy(&self, group: &str, node: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_test_proxy(group.into(), node.into()))
    }

    /// Drives the real `search-proxy-nodes` callback.
    pub fn search_proxy_nodes(&self, query: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_search_proxy_nodes(query.into()))
    }

    /// Drives the real `set-proxy-sort` callback.
    pub fn set_proxy_sort(&self, sort: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_set_proxy_sort(sort.into()))
    }

    /// Drives the real `close-connection` callback.
    pub fn close_connection(&self, id: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_close_connection(id.into()))
    }

    /// Drives the real `set-connection-view` callback.
    pub fn set_connection_view(&self, show_closed: bool) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_set_connection_view(show_closed))
    }

    /// Drives the real `set-connection-sort` callback.
    ///
    /// The widget binds the selected sort to the window property before it
    /// calls the callback, so the harness does the same.
    pub fn set_connection_sort(&self, sort: &str) -> SurfaceOutcome {
        let window = &self.window;
        window.set_connection_sort(widget_vocabulary::connection_sort_from_action_name(sort));
        self.drive(|| {
            window.invoke_set_connection_sort(widget_vocabulary::connection_sort_from_action_name(
                sort,
            ))
        })
    }

    /// Drives the real `set-log-level` callback.
    ///
    /// The widget binds the selected level to the window property before it
    /// calls the callback, so the harness does the same.
    pub fn set_log_level(&self, level: &str) -> SurfaceOutcome {
        let window = &self.window;
        window.set_log_level(widget_vocabulary::log_level_from_action_name(level));
        self.drive(|| {
            window.invoke_set_log_level(widget_vocabulary::log_level_from_action_name(level))
        })
    }

    /// Drives the real `search-logs` callback.
    ///
    /// The widget binds the typed text to the window property before it calls
    /// the callback, so the harness does the same.
    pub fn search_logs(&self, query: &str) -> SurfaceOutcome {
        let window = &self.window;
        window.set_log_search(query.into());
        self.drive(|| window.invoke_search_logs(query.into()))
    }

    /// Drives the real `set-rule-enabled` callback.
    pub fn set_rule_enabled(&self, index: &str, enabled: bool) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_set_rule_enabled(index.into(), enabled))
    }

    /// Drives the real `search-rules` callback.
    ///
    /// The widget binds the typed text to the window property before it
    /// calls the callback, so the harness does the same.
    pub fn search_rules(&self, query: &str) -> SurfaceOutcome {
        let window = &self.window;
        window.set_rule_search(query.into());
        self.drive(|| window.invoke_search_rules(query.into()))
    }

    /// Drives the real `update-provider` callback.
    pub fn update_provider(&self, name: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_update_provider(name.into()))
    }

    /// Drives the real `set-theme-mode` callback.
    pub fn set_theme_mode(&self, mode: &str) -> SurfaceOutcome {
        let Some(mode) = widget_vocabulary::theme_mode_from_setting_name(mode) else {
            // The gesture is refused before it reaches the owner, so the
            // surface has to project the refusal itself: the notice the
            // owner sees is the same one the failure path publishes.
            let failure = Failure::new(ErrorCode::InvalidInput, "Unknown theme mode", false);
            self.window.set_notice(failure.message.clone().into());
            return SurfaceOutcome::Rejected {
                failure,
                actions: Vec::new(),
            };
        };
        let window = &self.window;
        self.drive(|| window.invoke_set_theme_mode(mode))
    }

    /// Drives the real `set-theme-color` callback.
    pub fn set_theme_color(&self, hex: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_set_theme_color(hex.into()))
    }

    /// Drives the real `set-application-language` callback.
    pub fn set_application_language(&self, language: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_set_application_language(language.into()))
    }

    /// Drives the real sidebar-collapse callback.
    ///
    /// The surface owns no collapsed flag: the gesture sends the one typed
    /// intent to the settings owner, and the owner readback decides what the
    /// sidebar paints next.
    pub fn toggle_sidebar_expansion(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_toggle_sidebar_expansion())
    }

    /// Opens the add-profile sheet, exactly as the "添加配置" tile does.
    ///
    /// The sheet is opened by the surface itself, so the owner-visible
    /// projection reports the open sheet and no owner command is dispatched.
    pub fn open_profile_add(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.set_profile_add_open(true))
    }

    /// Opens the clear-traffic confirmation, exactly as its traffic tile does.
    ///
    /// The confirmation is the toolkit's popup window, so the surface only
    /// asks the popup to open and the popup owns the open state.
    pub fn open_clear_traffic_dialog(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_open_clear_traffic_dialog())
    }

    /// Whether the toolkit's clear-traffic popup is open.
    pub fn clear_traffic_dialog_open(&self) -> bool {
        self.window.get_clear_traffic_dialog_open()
    }

    /// Opens the network-mode confirmation, exactly as its control does.
    pub fn open_network_mode_dialog(&self, draft: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| {
            window.invoke_open_network_mode_dialog(
                widget_vocabulary::network_mode_from_action_name(draft),
            )
        })
    }

    /// Whether the toolkit's network-mode popup is open.
    pub fn network_mode_dialog_open(&self) -> bool {
        self.window.get_network_mode_dialog_open()
    }

    /// Drives the back gesture, exactly as the platform's back event does.
    ///
    /// The window turns the request into its own back navigation, so the
    /// gesture closes the popups the way a user gesture closes them.
    pub fn go_back(&self) {
        let window = &self.window;
        self.drive(|| window.invoke_go_back());
    }

    /// Dismisses the add-profile sheet, exactly as its close button does.
    pub fn cancel_profile_add(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.set_profile_add_open(false))
    }

    /// Fills the add-profile sheet draft, exactly as its fields do.
    pub fn fill_profile_add(&self, name: &str, url: &str, age_key: &str) {
        self.window.set_profile_name(name.into());
        self.window.set_profile_url(url.into());
        self.window.set_profile_age_key(age_key.into());
    }

    /// Confirms the add-profile sheet with the draft the sheet holds.
    ///
    /// The sheet passes its own draft to the product callback, so the test
    /// observes the command the surface really sends.
    pub fn confirm_profile_add(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| {
            let name = window.get_profile_name();
            let url = window.get_profile_url();
            let age_key = window.get_profile_age_key();
            window.invoke_add_url_profile(name, url, age_key);
        })
    }

    /// Requests the deletion of a profile, exactly as the profile card's
    /// delete button does.
    pub fn request_delete_profile(&self, profile_id: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_delete_profile(profile_id.into()))
    }

    /// Confirms the pending deletion, exactly as the delete sheet does.
    pub fn confirm_delete_profile(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| {
            let profile_id = window.get_pending_delete_id();
            window.set_pending_delete_id("".into());
            window.set_pending_delete_name("".into());
            window.invoke_confirm_delete_profile(profile_id);
        })
    }

    /// Dismisses the delete sheet, exactly as its cancel button does.
    pub fn cancel_delete_profile(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| {
            window.set_pending_delete_id("".into());
            window.set_pending_delete_name("".into());
        })
    }

    /// Publishes the typed failure of an owner action the owner refused.
    ///
    /// The owner worker reports a refused command to the surface with this
    /// projection, so a driven surface test observes the same notice the
    /// product shows. The refusal also reaches the reducer that started the
    /// command, so the business learns its own failure.
    pub fn publish_owner_failure(&self, failure: &Failure) {
        self.workbenches.settle(Err(failure.clone()));
        crate::project_action_failure(&self.window, failure);
        self.project_workbench();
    }

    /// Publishes the typed readback of an owner action the owner completed.
    ///
    /// The owner worker hands the typed readback to the surface, so a driven
    /// surface test observes the same correlation the product performs.
    pub fn publish_owner_output(&self, output: CommandOutput) {
        self.workbenches.settle(Ok(output));
        self.project_workbench();
    }

    /// Publishes the completion of an owner action that carries no readback.
    pub fn publish_owner_success(&self) {
        self.workbenches.settle(Ok(CommandOutput::Unit));
        self.project_workbench();
    }

    /// Projects the workbench pages again after the owner's terminal.
    ///
    /// The owner's terminal moved the reducer's phase, so the panel that
    /// waits for it shows the owner's answer at once instead of the state it
    /// had before the command. The product projects the same way.
    fn project_workbench(&self) {
        let snapshot = self.latest.lock().ok().and_then(|guard| guard.clone());
        if let Some(snapshot) = snapshot {
            lumen_projection::project_workbench(&self.window, &snapshot, &self.workbenches);
        }
    }

    /// How many times the surface asked the owner for a fresh snapshot.
    pub fn read_requests(&self) -> u32 {
        self.reads.get()
    }

    /// Whether the add-profile sheet is open.
    pub fn profile_add_open(&self) -> bool {
        self.window.get_profile_add_open()
    }

    /// The draft the add-profile sheet holds.
    pub fn profile_add_draft(&self) -> (String, String, String) {
        (
            self.window.get_profile_name().to_string(),
            self.window.get_profile_url().to_string(),
            self.window.get_profile_age_key().to_string(),
        )
    }

    /// The profile the delete sheet is waiting for.
    pub fn pending_delete_id(&self) -> String {
        self.window.get_pending_delete_id().to_string()
    }

    /// The profile name the delete sheet shows.
    pub fn pending_delete_name(&self) -> String {
        self.window.get_pending_delete_name().to_string()
    }

    /// The owner-visible notice the surface last projected.
    pub fn notice(&self) -> String {
        self.window.get_visible_notice().to_string()
    }

    /// The projected Core lifecycle label.
    pub fn runtime_status(&self) -> String {
        widget_vocabulary::runtime_status_text(self.window.get_runtime_status()).to_owned()
    }

    /// The projected routing mode label.
    pub fn route_mode(&self) -> String {
        widget_vocabulary::route_mode_text(self.window.get_route_mode()).to_owned()
    }

    /// The projected network mode label.
    pub fn network_mode(&self) -> String {
        widget_vocabulary::network_mode_text(self.window.get_network_mode()).to_owned()
    }

    /// The warning the surface projects when the owner publishes a bounded
    /// window of observations.
    pub fn snapshot_window_warning(&self) -> String {
        self.window.get_snapshot_window_warning().to_string()
    }

    /// The projected connection rows.
    pub fn connection_rows(&self) -> Vec<ObservationRow> {
        model_rows(&self.window.get_connections())
    }

    /// The projected log rows.
    pub fn log_rows(&self) -> Vec<ObservationRow> {
        model_rows(&self.window.get_logs())
    }

    /// The reason the shared log search could not apply the typed query.
    pub fn log_search_error(&self) -> String {
        self.window.get_log_search_error().to_string()
    }

    /// The projected rule rows.
    pub fn rule_rows(&self) -> Vec<ObservationRow> {
        model_rows(&self.window.get_rules())
    }

    /// The rows one product page shows.
    ///
    /// The page models are the shared reductions the page renders, so a test
    /// that drives a page's own business reads the rows the page really
    /// shows.
    pub fn page_rows(&self, page: &str) -> Vec<ObservationRow> {
        match page {
            "Connections" => model_rows(&self.window.get_connections()),
            "Logs" => model_rows(&self.window.get_logs()),
            "Rules" => model_rows(&self.window.get_rules()),
            "Proxy" => model_rows(&self.window.get_proxy_nodes()),
            _ => Vec::new(),
        }
    }

    /// Drives the search of one product page, exactly as its search box does.
    ///
    /// The search box owns the typed text, so the harness writes the text and
    /// asks the page to search for it, the way the widget tree does.
    pub fn search_page(&self, page: &str, query: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| match page {
            "Connections" => {
                window.set_connection_search(query.into());
                window.invoke_search_connections(query.into());
            }
            "Logs" => {
                window.set_log_search(query.into());
                window.invoke_search_logs(query.into());
            }
            "Rules" => {
                window.set_rule_search(query.into());
                window.invoke_search_rules(query.into());
            }
            _ => {}
        })
    }

    /// The projected proxy node rows.
    pub fn proxy_node_rows(&self) -> Vec<ObservationRow> {
        model_rows(&self.window.get_proxy_nodes())
    }

    /// The query the proxies page search box holds.
    pub fn proxy_search(&self) -> String {
        self.window.get_proxy_search().to_string()
    }

    /// The accent colour draft the surface is editing.
    pub fn theme_color_code(&self) -> String {
        self.window.get_theme_color_code().to_string()
    }

    /// The accent colour error the surface projected.
    pub fn theme_color_error(&self) -> String {
        self.window.get_theme_color_error().to_string()
    }

    /// The rule the surface marked as pending.
    pub fn rule_pending_index(&self) -> String {
        self.window.get_rule_pending_index().to_string()
    }

    /// Opens one page of the surface, exactly as the navigation does.
    ///
    /// The projection of the page follows the owner snapshot the surface
    /// already observes.
    pub fn open_page(&self, page: &str) {
        self.window.set_page(page.into());
        // The band placement belongs to the page that was just opened, so the
        // driven surface publishes it exactly as the product does.
        page_chrome_driver::project(&self.window);
        let snapshot = self.latest.lock().ok().and_then(|guard| guard.clone());
        if let Some(snapshot) = snapshot {
            lumen_projection::project_snapshot(&self.window, &snapshot, None);
            lumen_projection::project_workbench(&self.window, &snapshot, &self.workbenches);
        }
    }

    /// The filter-band placement the host published for the current page.
    pub fn page_filter_band(&self) -> PageFilterBand {
        self.window.global::<PageChromeBand>().get_filter_band()
    }

    /// The viewport tier the host resolved for this window.
    pub fn viewport_tier(&self) -> ViewportTier {
        page_chrome_driver::tier_of(&self.window)
    }

    /// Drives one workbench panel action, exactly as the panel button does.
    pub fn workbench_action(&self, action: &str, row: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_workbench_action(action.into(), row.into()))
    }

    /// Drives one workbench draft edit, exactly as the panel input does.
    pub fn workbench_draft_edited(&self, id: &str, value: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_workbench_draft_edited(id.into(), value.into()))
    }

    /// Sets the draft the panel input holds, exactly as typing does.
    ///
    /// Typing reaches the surface through the real draft callback, so the
    /// shared reducer that owns the draft receives the value exactly as the
    /// product receives it.
    pub fn set_workbench_draft(&self, value: &str) {
        let window = &self.window;
        window.set_workbench_draft(value.into());
        let id = self.primary_draft_id();
        if !id.is_empty() {
            window.invoke_workbench_draft_edited(id.into(), value.into());
        }
    }

    /// Sets the secondary draft the panel input holds, exactly as typing does.
    pub fn set_workbench_draft_2(&self, value: &str) {
        let window = &self.window;
        window.set_workbench_draft_2(value.into());
        let id = self.secondary_draft_id();
        if !id.is_empty() {
            window.invoke_workbench_draft_edited(id.into(), value.into());
        }
    }

    /// The draft the primary input of the open page holds.
    pub fn workbench_draft(&self) -> String {
        self.window.get_workbench_draft().to_string()
    }

    /// The draft the secondary input of the open page holds.
    pub fn workbench_draft_2(&self) -> String {
        self.window.get_workbench_draft_2().to_string()
    }

    /// The draft field the open page binds to its primary input.
    fn primary_draft_id(&self) -> &'static str {
        match self.window.get_page().as_str() {
            "Dns" => "dns-query-name",
            "Editor" => "script-code",
            "Filters" => "filter-include",
            "Sync" => "backup-passphrase",
            _ => "",
        }
    }

    /// The draft field the open page binds to its secondary input.
    fn secondary_draft_id(&self) -> &'static str {
        match self.window.get_page().as_str() {
            "Dns" => "dns-hosts-row",
            "Filters" => "aggregator-target",
            "AppRouting" => "app-routing-rule",
            _ => "",
        }
    }

    /// Drives the subscription refresh callback of the profile action sheet.
    pub fn refresh_profile(&self, profile_id: &str) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_refresh_profile(profile_id.into()))
    }

    /// Drives the public egress re-probe callback of the home page.
    pub fn refresh_home_egress(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_refresh_home_egress())
    }

    /// Opens the Overview card order sheet, exactly as the overview page does.
    pub fn open_overview_order(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_open_overview_order())
    }

    /// Drives the Overview card move, exactly as the card list's own move
    /// control does.
    pub fn move_overview_card(&self, id: &str, up: bool) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_move_overview_card(id.into(), up))
    }

    /// Drives the Overview card order reset, exactly as the card list's own
    /// reset control does.
    pub fn reset_overview_card_order(&self) -> SurfaceOutcome {
        let window = &self.window;
        self.drive(|| window.invoke_reset_overview_card_order())
    }

    /// The Overview card order the owner published.
    pub fn overview_card_order(&self) -> Vec<String> {
        let model = self.window.get_overview_cards();
        (0..model.row_count())
            .filter_map(|row| model.row_data(row))
            .map(|card| card.id.as_str().to_owned())
            .collect()
    }

    /// The workbench cells the surface projects for the open page.
    pub fn workbench_items(&self) -> Vec<WorkbenchItem> {
        let model = self.window.get_workbench_items();
        (0..model.row_count())
            .filter_map(|row| model.row_data(row))
            .collect()
    }

    /// The workbench cell the surface projects for one business.
    pub fn workbench_item(&self, id: &str) -> Option<WorkbenchItem> {
        self.workbench_items()
            .into_iter()
            .find(|item| item.id.as_str() == id)
    }

    /// The connection the surface marked as pending.
    pub fn connection_breaking_id(&self) -> String {
        self.window.get_connection_breaking_id().to_string()
    }

    /// The proxy group the surface is probing.
    pub fn proxy_testing_group(&self) -> String {
        self.window.get_proxy_testing_group().to_string()
    }

    /// The proxy node the surface is probing.
    pub fn proxy_testing_node(&self) -> String {
        self.window.get_proxy_testing_node().to_string()
    }

    /// Runs one gesture and reports what the surface did with it.
    fn drive(&self, gesture: impl FnOnce()) -> SurfaceOutcome {
        self.failures.borrow_mut().clear();
        gesture();
        self.drain_events();
        let actions = self.take_actions();
        let failure = self.failures.borrow_mut().pop();
        match failure {
            Some(failure) => SurfaceOutcome::Rejected { failure, actions },
            None => SurfaceOutcome::Dispatched(actions),
        }
    }

    /// Runs the events the surface scheduled on the event loop of this thread.
    fn drain_events(&self) {
        let thread_id = thread::current().id();
        let events = {
            let mut queue = QUEUED_EVENTS.lock().expect("surface event queue");
            let scheduled = mem::take(&mut *queue);
            let mut mine = Vec::new();
            for (owner, event) in scheduled {
                if owner == thread_id {
                    mine.push(event);
                } else {
                    queue.push((owner, event));
                }
            }
            mine
        };
        for event in events {
            event();
        }
    }

    /// Takes the owner actions the surface dispatched to the owner worker.
    fn take_actions(&self) -> Vec<SlintAction> {
        let mut actions = Vec::new();
        while let Ok(request) = self.requests.try_recv() {
            match request {
                WorkerRequest::Action(action) => actions.push(action),
                WorkerRequest::ProfileUrlImport(request) => actions.push(request.into_action()),
                WorkerRequest::Read => self.reads.set(self.reads.get() + 1),
                WorkerRequest::ProfileSettings(request) => {
                    if let Some(action) = request.into_recorded_action() {
                        actions.push(action);
                    }
                }
            }
        }
        actions
    }
}

impl Drop for SurfaceHarness {
    fn drop(&mut self) {
        if let Some(previous) = self.previous_observer.take() {
            install_failure_observer(previous);
        }
    }
}

/// Reads every row of a projected Slint model.
fn model_rows(model: &slint::ModelRc<ObservationRow>) -> Vec<ObservationRow> {
    (0..model.row_count())
        .filter_map(|row| model.row_data(row))
        .collect()
}

/// Installs the headless Slint platform for this thread.
///
/// The Slint event loop proxy is a process wide slot, so only the first thread
/// provides it; every later thread installs a platform without one. Each
/// thread still owns its own Slint context and its own window.
fn install_headless_platform() {
    if PLATFORM_INSTALLED.with(Cell::get) {
        return;
    }
    static INSTALL_LOCK: Mutex<()> = Mutex::new(());
    static PROXY_PROVIDED: AtomicBool = AtomicBool::new(false);
    let _guard = INSTALL_LOCK.lock().expect("surface platform lock");
    if PLATFORM_INSTALLED.with(Cell::get) {
        return;
    }
    let provide_proxy = !PROXY_PROVIDED.swap(true, Ordering::AcqRel);
    let _ = platform::set_platform(Box::new(HeadlessPlatform { provide_proxy }));
    PLATFORM_INSTALLED.with(|installed| installed.set(true));
}

/// A Slint platform that renders into memory and never opens a window.
struct HeadlessPlatform {
    provide_proxy: bool,
}

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(software_renderer::MinimalSoftwareWindow::new(
            software_renderer::RepaintBufferType::NewBuffer,
        ))
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        self.provide_proxy
            .then(|| Box::new(QueueEventLoopProxy) as Box<dyn EventLoopProxy>)
    }
}

/// An event loop proxy that parks the scheduled work until a harness runs it.
struct QueueEventLoopProxy;

impl EventLoopProxy for QueueEventLoopProxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        Ok(())
    }

    fn invoke_from_event_loop(&self, event: QueuedEvent) -> Result<(), slint::EventLoopError> {
        let owner = thread::current().id();
        QUEUED_EVENTS
            .lock()
            .expect("surface event queue")
            .push((owner, event));
        Ok(())
    }
}
