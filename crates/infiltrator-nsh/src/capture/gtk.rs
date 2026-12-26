//! GTK-side native capture driver: real widget actions, settled offscreen
//! renderer readback and the `CAPTURE_READY` receipt marker.
//!
//! Outcome checks compare only the anchor's rendered pixel region. Every
//! wait has an explicit deadline; failures publish an atomic `CAPTURE_FAILED`
//! marker instead of a receipt.

use super::CaptureSettings;
use super::chrome;
use super::geometry::{Bounds, bounds_in, effective_bounds};
use super::keyboard;
use super::render::{RenderedFrame, render_frame};
use super::scenario::{Outcome, Step};
use crate::route::Route;
use crate::shell;
use infiltrator_contract::responsive_viewport::SidebarForm;
use infiltrator_contract::shell_sidebar_preference::SidebarExpansionPreference;
use nsh_platform_linux::gtk4::{self, glib, prelude::*};
use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const WAITING_TIMEOUT: Duration = Duration::from_secs(20);
const SETTLING_TIMEOUT: Duration = Duration::from_secs(10);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(29);
const BYTES_PER_PIXEL: usize = 4;
const MAX_SCROLL_STEPS: u32 = 30;
const MAX_WAIT_ATTEMPTS: u32 = 2;
/// Route-only frames must outlive the host's initial snapshot hydration;
/// compact editor pages can otherwise settle once in the default locale and
/// once again after the owner publishes the requested capture locale.
const ROUTE_STABLE_FRAMES: u32 = 12;

static TEMP_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

enum Phase {
    Waiting {
        deadline: Instant,
        stable: u32,
        last_frame: Option<RenderedFrame>,
        last_issue: String,
        scroll_attempts: u32,
        /// Consecutive `Wait` retries (the target has not rendered and is not
        /// known to be offscreen). After this count the driver scrolls, so a
        /// control that is offscreen-culled and will never render in place is
        /// still reached, while a freshly opened panel is given a settle to
        /// draw before the page is moved.
        wait_attempts: u32,
        /// Index of the next plan step to perform. A step that is not
        /// reachable on one frame (the panel a previous press opened has
        /// not rendered yet, or the control is below the fold) resumes
        /// here instead of replaying the steps that already succeeded:
        /// replaying a press whose control the first press replaced would
        /// fail on a control that no longer exists.
        next_step: usize,
        /// The settled frame and anchor bounds captured immediately before
        /// step 0, so the outcome compares the settled page before any
        /// gesture with the page after the last one.
        baseline: Option<(RenderedFrame, Option<Bounds>)>,
    },
    Awaiting {
        deadline: Instant,
        baseline: RenderedFrame,
        baseline_anchor: Option<Bounds>,
        last_frame: Option<RenderedFrame>,
        stable: u32,
        ticks: u32,
        outcome: Outcome,
        /// Page-Up/Page-Down moves spent revealing a `Visible` anchor
        /// that appeared off-viewport, capped like the Waiting budget.
        reveal_scrolls: u32,
    },
    Finished,
}

enum Next {
    Pending,
    Activated {
        baseline: RenderedFrame,
        baseline_anchor: Option<Bounds>,
        outcome: Outcome,
        deadline: Instant,
    },
    Ready {
        bounds: Bounds,
        frame: RenderedFrame,
        chrome: String,
    },
    Inactive {
        frame: RenderedFrame,
        chrome: String,
    },
    Failed(String),
}

struct Driver {
    settings: CaptureSettings,
    started: Instant,
    phase: Phase,
}

impl Driver {
    fn new(settings: CaptureSettings) -> Self {
        let started = Instant::now();
        Self {
            settings,
            started,
            phase: Phase::Waiting {
                deadline: started + WAITING_TIMEOUT,
                stable: 0,
                last_frame: None,
                last_issue: "capture window not ready".to_owned(),
                scroll_attempts: 0,
                wait_attempts: 0,
                next_step: 0,
                baseline: None,
            },
        }
    }

    fn tick(&mut self) -> bool {
        if matches!(self.phase, Phase::Finished) {
            return true;
        }
        match self.advance() {
            Next::Pending => false,
            Next::Failed(reason) => self.fail(reason),
            Next::Activated {
                baseline,
                baseline_anchor,
                outcome,
                deadline,
            } => {
                self.phase = Phase::Awaiting {
                    deadline,
                    baseline,
                    baseline_anchor,
                    last_frame: None,
                    stable: 0,
                    ticks: 0,
                    outcome,
                    reveal_scrolls: 0,
                };
                false
            }
            Next::Ready {
                bounds,
                frame,
                chrome,
            } => match publish_marker(&self.settings, Some(bounds), &frame.png, &chrome) {
                Ok(()) => {
                    self.phase = Phase::Finished;
                    true
                }
                Err(error) => self.fail(format!("could not publish CAPTURE_READY: {error}")),
            },
            Next::Inactive { frame, chrome } => {
                match publish_marker(&self.settings, None, &frame.png, &chrome) {
                    Ok(()) => {
                        self.phase = Phase::Finished;
                        true
                    }
                    Err(error) => self.fail(format!("could not publish CAPTURE_READY: {error}")),
                }
            }
        }
    }

    fn fail(&mut self, reason: String) -> bool {
        log::error!("native capture: failed: {reason}");
        if let Err(error) = publish_failure_marker(&self.settings, &reason) {
            log::error!("native capture: could not write CAPTURE_FAILED marker: {error}");
        }
        self.phase = Phase::Finished;
        true
    }

    fn waiting_issue(&mut self, now: Instant, issue: String) -> Next {
        match &mut self.phase {
            Phase::Waiting {
                deadline,
                last_issue,
                ..
            } => {
                *last_issue = issue.clone();
                if now >= *deadline {
                    Next::Failed(format!("timed out waiting for {issue}"))
                } else {
                    Next::Pending
                }
            }
            Phase::Awaiting { .. } => Next::Failed(issue),
            Phase::Finished => Next::Pending,
        }
    }

    fn total_timeout_reason(&self) -> String {
        match &self.phase {
            Phase::Waiting { last_issue, .. } => {
                format!("capture timed out while waiting for {last_issue}")
            }
            Phase::Awaiting { outcome, .. } => format!(
                "scenario {} did not settle; outcome {outcome:?} was not observed",
                self.settings.scenario.name().unwrap_or("unknown")
            ),
            Phase::Finished => "capture finished".to_owned(),
        }
    }

    fn advance(&mut self) -> Next {
        let now = Instant::now();
        let total_deadline = self.started + TOTAL_TIMEOUT;
        if now >= total_deadline {
            return Next::Failed(self.total_timeout_reason());
        }
        let scenario_name = self
            .settings
            .scenario
            .name()
            .unwrap_or("unknown")
            .to_owned();
        let plan = self.settings.scenario.plan();
        let expected = self.settings.window_size;
        let Some(window) = capture_window() else {
            return self.waiting_issue(now, "capture window".to_owned());
        };
        if (window.width(), window.height()) != expected {
            return self.waiting_issue(
                now,
                format!(
                    "window size {}x{} (expected {}x{})",
                    window.width(),
                    window.height(),
                    expected.0,
                    expected.1
                ),
            );
        }
        let Some(content) = window.child() else {
            return self.waiting_issue(now, "capture window content".to_owned());
        };
        if (content.width(), content.height()) != expected {
            return self.waiting_issue(
                now,
                format!(
                    "content size {}x{} (expected {}x{})",
                    content.width(),
                    content.height(),
                    expected.0,
                    expected.1
                ),
            );
        }
        let ready_id = ready_widget_id(self.settings.route);
        if matches!(self.phase, Phase::Waiting { .. })
            && ready_widget(&content, self.settings.route).is_none()
        {
            return self.waiting_issue(now, format!("ready widget {ready_id:?}"));
        }
        let frame = match render_frame(&window) {
            Ok(frame) => frame,
            Err(error) => return Next::Failed(format!("offscreen frame failed: {error}")),
        };
        if (frame.width, frame.height) != (expected.0 as u32, expected.1 as u32) {
            return Next::Failed(format!(
                "rendered frame is {}x{}, expected {}x{}",
                frame.width, frame.height, expected.0, expected.1
            ));
        }
        // The chrome this frame painted, read back out of the live widget
        // tree. A frame that cannot describe its own geometry publishes no
        // line, and the judge refuses it rather than measuring a remembered
        // box.
        let chrome = chrome::shell_chrome_facts(
            &content,
            self.settings.sidebar,
            false,
            shell_form_for(expected.0 as u32, self.settings.sidebar),
        )
        .map(|facts| facts.to_marker_line())
        .unwrap_or_default();

        match &mut self.phase {
            Phase::Waiting {
                deadline,
                stable,
                last_frame,
                last_issue,
                scroll_attempts,
                wait_attempts,
                next_step,
                baseline,
            } => {
                if now >= *deadline {
                    return Next::Failed(format!("timed out waiting for {last_issue}"));
                }
                if last_frame
                    .as_ref()
                    .is_some_and(|last| last.same_pixels(&frame))
                {
                    *stable += 1;
                } else {
                    *stable = 0;
                    *last_frame = Some(frame.clone());
                }
                let required_stable = if plan.is_some() {
                    4
                } else {
                    ROUTE_STABLE_FRAMES
                };
                if *stable < required_stable {
                    return Next::Pending;
                }
                if let Some(plan) = plan {
                    if *next_step == 0 {
                        let anchor = anchor_bounds(&content, plan_anchor(plan.outcome));
                        *baseline = Some((frame.clone(), anchor));
                    }
                    let step = plan.steps[*next_step];
                    match perform_step(&content, step, plan_anchor(plan.outcome)) {
                        Ok(()) => {
                            if *next_step + 1 >= plan.steps.len() {
                                let (baseline, baseline_anchor) =
                                    baseline.clone().expect("step zero captured a baseline");
                                log::info!("native capture: activated {scenario_name}");
                                Next::Activated {
                                    baseline,
                                    baseline_anchor,
                                    outcome: plan.outcome,
                                    deadline: (now + SETTLING_TIMEOUT).min(total_deadline),
                                }
                            } else {
                                *next_step += 1;
                                *scroll_attempts = 0;
                                *wait_attempts = 0;
                                *stable = 0;
                                *last_frame = None;
                                *last_issue = format!("step {} to settle", *next_step);
                                Next::Pending
                            }
                        }
                        Err(StepError::Wait(target)) => {
                            *stable = 0;
                            *last_frame = None;
                            if *wait_attempts >= MAX_WAIT_ATTEMPTS {
                                if !keyboard::scroll_toward(
                                    &window,
                                    self.settings.route,
                                    scroll_attempts,
                                    MAX_SCROLL_STEPS,
                                ) {
                                    return Next::Failed(format!(
                                        "scenario {scenario_name} could not execute: control \
                                         {target:?} is not reachable after scrolling"
                                    ));
                                }
                                *wait_attempts = 0;
                                *last_issue = format!("control {target:?} to scroll into view");
                            } else {
                                *wait_attempts += 1;
                                *last_issue = format!("control {target:?} to render");
                            }
                            Next::Pending
                        }
                        Err(StepError::NeedsScroll(target)) => {
                            if !keyboard::scroll_toward(
                                &window,
                                self.settings.route,
                                scroll_attempts,
                                MAX_SCROLL_STEPS,
                            ) {
                                return Next::Failed(format!(
                                    "scenario {scenario_name} could not execute: control \
                                     {target:?} is not reachable after scrolling"
                                ));
                            }
                            *wait_attempts = 0;
                            *stable = 0;
                            *last_frame = None;
                            *last_issue = format!("control {target:?} to scroll into view");
                            Next::Pending
                        }
                        Err(StepError::Failed(reason)) => {
                            log::warn!("native capture: {scenario_name}: {reason}");
                            Next::Failed(format!(
                                "scenario {scenario_name} could not execute: {reason}"
                            ))
                        }
                    }
                } else {
                    Next::Inactive { frame, chrome }
                }
            }
            Phase::Awaiting {
                deadline,
                baseline,
                baseline_anchor,
                last_frame,
                stable,
                ticks,
                outcome,
                reveal_scrolls,
            } => {
                *ticks += 1;
                if last_frame
                    .as_ref()
                    .is_some_and(|last| last.same_pixels(&frame))
                {
                    *stable += 1;
                } else {
                    *stable = 0;
                    *last_frame = Some(frame.clone());
                }
                let anchor = plan_anchor(*outcome);
                let raw_bounds = anchor_bounds(&content, anchor);
                let result_bounds = match *outcome {
                    Outcome::Changed { .. } => {
                        changed_region_bounds(*baseline_anchor, raw_bounds, expected)
                    }
                    Outcome::Visible { .. } => {
                        raw_bounds.and_then(|bounds| clip_to_viewport(bounds, expected))
                    }
                };
                let outcome_holds = match *outcome {
                    Outcome::Changed { .. } => {
                        anchor_changed(baseline, &frame, *baseline_anchor, raw_bounds)
                    }
                    Outcome::Visible { .. } => raw_bounds.is_some(),
                };
                // A `Visible` anchor that appeared off-viewport (the
                // gesture scrolled to reach its control, and the result
                // renders elsewhere) is revealed by scrolling toward it,
                // as an operator would. `Visible` holds on the anchor's
                // existence, never a pixel diff, so this cannot fabricate
                // the outcome; `Changed` anchors are never scrolled toward.
                if keyboard::reveal_offscreen(
                    &window,
                    self.settings.route,
                    *outcome,
                    &raw_bounds,
                    result_bounds.is_none(),
                    expected.1 as f32,
                    reveal_scrolls,
                    MAX_SCROLL_STEPS,
                ) {
                    *stable = 0;
                    *last_frame = None;
                    return Next::Pending;
                }
                if now >= *deadline {
                    return Next::Failed(format!(
                        "scenario {scenario_name} did not settle within deadline \
                         (stable={stable}, ticks={ticks}, outcome_holds={outcome_holds}, \
                         anchor={raw_bounds:?}, result={result_bounds:?})"
                    ));
                }
                if outcome_holds
                    && *stable >= 2
                    && *ticks >= 2
                    && let Some(bounds) = result_bounds
                {
                    Next::Ready {
                        bounds,
                        frame,
                        chrome,
                    }
                } else {
                    Next::Pending
                }
            }
            Phase::Finished => Next::Pending,
        }
    }
}

fn plan_anchor(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Changed { anchor } | Outcome::Visible { anchor } => anchor,
    }
}

/// The navigation form the shell mounts at this width, asked of the shell's
/// own resolver rather than of a second copy of the rule.
fn shell_form_for(width_px: u32, preference: SidebarExpansionPreference) -> SidebarForm {
    shell::form_for(width_px as f32, false, preference)
}

fn anchor_bounds(content: &gtk4::Widget, anchor: &str) -> Option<Bounds> {
    find_widget(content, anchor)
        .filter(|widget| widget.is_visible() && widget.is_mapped())
        .and_then(|widget| bounds_in(content, &widget))
}

/// The visible result region that proves a `Changed` outcome: the union of
/// the baseline and current result anchors, clipped to the viewport. An
/// anchor may shrink (or vanish) while filtering, and the removed rows lie
/// outside the intersection while still inside the result region. The search
/// input is never part of either anchor.
fn changed_region_bounds(
    baseline_anchor: Option<Bounds>,
    current_anchor: Option<Bounds>,
    viewport: (i32, i32),
) -> Option<Bounds> {
    let baseline = baseline_anchor.and_then(|bounds| clip_to_viewport(bounds, viewport));
    let current = current_anchor.and_then(|bounds| clip_to_viewport(bounds, viewport));
    match (baseline, current) {
        (Some(left), Some(right)) => {
            let x = left.x.min(right.x);
            let y = left.y.min(right.y);
            let right_edge = (left.x + left.width).max(right.x + right.width);
            let bottom_edge = (left.y + left.height).max(right.y + right.height);
            Some(Bounds {
                x,
                y,
                width: right_edge - x,
                height: bottom_edge - y,
            })
        }
        (Some(bounds), None) | (None, Some(bounds)) => Some(bounds),
        (None, None) => None,
    }
}

/// Clips a widget's rendered bounds to the visible capture viewport. A
/// scrollable result list can extend below the window even though its visible
/// rows are exactly the region whose pixels prove the interaction. The outer
/// one-pixel window edge is excluded: compositor screenshots round the window
/// border differently from the GSK texture, and a one-pixel strip must not
/// count as the surface showing another frame.
fn clip_to_viewport(bounds: Bounds, (width, height): (i32, i32)) -> Option<Bounds> {
    let inner_width = width - 1;
    let inner_height = height - 1;
    if inner_width <= 1 || inner_height <= 1 {
        return None;
    }
    let left = bounds.x.max(1.0);
    let top = bounds.y.max(1.0);
    let right = (bounds.x + bounds.width).min(inner_width as f32);
    let bottom = (bounds.y + bounds.height).min(inner_height as f32);
    if !left.is_finite()
        || !top.is_finite()
        || !right.is_finite()
        || !bottom.is_finite()
        || right <= left
        || bottom <= top
    {
        return None;
    }
    Some(Bounds {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// Whether the rendered pixels inside the visible result region differ. The
/// whole window is never compared, so input text or caret movement outside
/// the result anchors cannot satisfy a `Changed` outcome.
fn anchor_changed(
    baseline: &RenderedFrame,
    current: &RenderedFrame,
    baseline_anchor: Option<Bounds>,
    current_anchor: Option<Bounds>,
) -> bool {
    if baseline.width != current.width
        || baseline.height != current.height
        || baseline.stride != current.stride
    {
        return false;
    }
    let viewport = (
        i32::try_from(current.width).unwrap_or(i32::MAX),
        i32::try_from(current.height).unwrap_or(i32::MAX),
    );
    let Some(region) = changed_region_bounds(baseline_anchor, current_anchor, viewport) else {
        return false;
    };
    let left = region.x.floor().max(0.0) as usize;
    let top = region.y.floor().max(0.0) as usize;
    let right = (region.x + region.width).ceil().min(current.width as f32) as usize;
    let bottom = (region.y + region.height).ceil().min(current.height as f32) as usize;
    if right <= left || bottom <= top {
        return false;
    }
    for row in top..bottom {
        let Some(row_start) = row.checked_mul(current.stride) else {
            return false;
        };
        let Some(start) = row_start.checked_add(left * BYTES_PER_PIXEL) else {
            return false;
        };
        let Some(end) = row_start.checked_add(right * BYTES_PER_PIXEL) else {
            return false;
        };
        let (Some(base_row), Some(current_row)) = (
            baseline.pixels.get(start..end),
            current.pixels.get(start..end),
        ) else {
            return false;
        };
        if base_row != current_row {
            return true;
        }
    }
    false
}

enum StepError {
    /// The target exists but is clipped out of the current scroll viewport;
    /// the driver scrolls the page and retries after the next stable frame.
    NeedsScroll(String),
    /// The target has not rendered yet (a panel opened by the previous step
    /// is still flushing). Wait for the next stable frame without scrolling,
    /// so a control that is already in view is not pushed off screen.
    Wait(String),
    Failed(String),
}

/// Perform one plan step on a settled frame.
fn perform_step(content: &gtk4::Widget, step: Step, anchor: &str) -> Result<(), StepError> {
    match step {
        Step::Type { target, value } => type_into(content, target, value, anchor),
        Step::Press { target } => press(content, target, anchor),
    }
}

/// The Rules ready marker is the section switcher (mounted on every
/// tab), but its scroll container is the list pane.
fn press(content: &gtk4::Widget, target: &str, anchor: &str) -> Result<(), StepError> {
    let Some(widget) = find_widget(content, target) else {
        return Err(StepError::Wait(target.to_owned()));
    };
    if !(widget.is_visible() && widget.is_mapped()) {
        return Err(StepError::Wait(target.to_owned()));
    }
    // A widget inside a scrolled container stays GTK-visible and mapped
    // even when its allocation lies below the container's visible bottom
    // edge, where GTK clips it out of the paint entirely. When the control
    // being pressed IS the outcome anchor, it must be painted to prove
    // anything — a control clipped out of the paint cannot show the pixel
    // change the anchor promises — so its *painted* region (the allocation
    // intersected with every clipping ancestor) decides reachability and
    // the driver scrolls until some painted part meets the viewport. When
    // the control is separate from the anchor, the anchor itself proves
    // the outcome, so the window-clip rule below applies exactly as
    // before: a control whose allocation meets the window is pressed even
    // if an inner scroll container clips a sliver of it, and scrolling
    // would only push the separate anchor off-screen.
    if target == anchor && effective_bounds(content, &widget).is_none() {
        return Err(StepError::NeedsScroll(target.to_owned()));
    }
    let Some(bounds) = bounds_in(content, &widget) else {
        return Err(StepError::Wait(target.to_owned()));
    };
    if clip_to_viewport(bounds, (content.width(), content.height())).is_none() {
        return Err(StepError::NeedsScroll(target.to_owned()));
    }
    match widget.activate_action("nsh.activate", None) {
        Ok(()) => Ok(()),
        Err(error) if error.to_string().contains("Action does not exist") => {
            // Reactive NSH widgets can be replaced after the settled frame
            // while their action table is still being attached. Re-find the
            // same production control on the next settled frame; do not turn
            // a transient mount race into a business failure.
            Err(StepError::Wait(target.to_owned()))
        }
        Err(error) => Err(StepError::Failed(format!(
            "control {target:?} refused its press: {error}"
        ))),
    }
}

fn type_into(
    content: &gtk4::Widget,
    target: &str,
    value: &str,
    anchor: &str,
) -> Result<(), StepError> {
    let Some(host) =
        find_widget(content, target).filter(|widget| widget.is_visible() && widget.is_mapped())
    else {
        // The target may not exist yet on this tick: a preceding `Press`
        // that opened a panel renders its form on the next flush. Mirror
        // `press` and let the driver wait for the next settled frame without
        // scrolling the newly rendered form out of view.
        return Err(StepError::Wait(target.to_owned()));
    };
    // Same anchor-conditional rule as `press`: when the field being typed
    // into IS the outcome anchor, it must be painted to prove anything,
    // so a field clipped out of the paint entirely forces a scroll. When
    // the field is separate from the anchor, the anchor proves the
    // outcome and the field is typed into as before, without a reachability
    // check — scrolling would only push the separate anchor off-screen.
    if target == anchor && effective_bounds(content, &host).is_none() {
        return Err(StepError::NeedsScroll(target.to_owned()));
    }
    let widgets = descendants(&host);
    if let Some(text) = widgets.iter().find_map(|w| w.downcast_ref::<gtk4::Text>()) {
        text.grab_focus();
        let existing = i32::from(text.text_length());
        if !text.text().is_empty() {
            text.select_region(0, existing);
            text.delete_selection();
        }
        let mut position = i32::from(text.text_length());
        text.insert_text(value, &mut position);
        return Ok(());
    }
    if let Some(view) = widgets
        .iter()
        .find_map(|w| w.downcast_ref::<gtk4::TextView>())
    {
        view.grab_focus();
        let buffer = view.buffer();
        buffer.set_text("");
        let mut end = buffer.end_iter();
        buffer.insert(&mut end, value);
        return Ok(());
    }
    Err(StepError::Failed(format!(
        "input {target:?} has no native text editor"
    )))
}

fn capture_window() -> Option<gtk4::Window> {
    gtk4::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk4::Window>().ok())
        .find(|window| window.is_visible() && window.child().is_some())
}

pub(super) fn ready_widget_id(route: Route) -> &'static str {
    match route {
        Route::Overview => "overview-cards-band",
        Route::Proxies => "proxies-viewport",
        Route::Profiles => "profiles-catalog-summary",
        // A widget mounted on the page itself, not on one tab: the rules
        // page's three tabs replace each other, so the list's search field
        // cannot be the readiness marker for a scenario that switches tabs.
        Route::Rules => "rules-section-switcher",
        Route::Connections => "connections-viewport",
        Route::Logs => "log-viewport",
        Route::Traffic => "traffic-waveform",
        Route::Dns => "dns-viewport",
        Route::Doctor => "doctor-viewport",
        Route::AppRouting => "routing-search",
        Route::Sync => "sync-summary",
        Route::Settings => "shell-workspace",
        Route::Tools => "shell-workspace",
        Route::About => "about-viewport",
        Route::Disclaimer => "disclaimer-viewport",
        Route::Licenses => "licenses-viewport",
        Route::Editor => "shell-workspace",
        Route::Runtime => "runtime-check",
    }
}

fn ready_widget(content: &gtk4::Widget, route: Route) -> Option<gtk4::Widget> {
    let id = ready_widget_id(route);
    find_widget(content, id).filter(|widget| widget.is_visible() && widget.is_mapped())
}

pub(super) fn descendants(root: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut found = vec![root.clone()];
    let mut child = root.first_child();
    while let Some(widget) = child {
        found.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    found
}

pub(super) fn find_widget(root: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = find_widget(&widget, name) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn marker_number(value: f32) -> String {
    if (value - value.round()).abs() < 0.001 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "create capture output directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("capture");
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_file_name(format!(".{name}.{}.{sequence}.tmp", process::id()));
    if let Err(error) = fs::write(&temporary, bytes) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("write {}: {error}", temporary.display()));
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "rename {} to {}: {error}",
            temporary.display(),
            path.display()
        ));
    }
    Ok(())
}

fn publish_marker(
    settings: &CaptureSettings,
    bounds: Option<Bounds>,
    frame: &[u8],
    chrome: &str,
) -> Result<(), String> {
    write_atomic(&settings.rendered_frame, frame)
        .map_err(|error| format!("write rendered frame: {error}"))?;
    let mut text = format!(
        "CAPTURE_READY page={} skin={}\n",
        settings.page_marker, settings.skin_setting
    );
    // The chrome line describes the geometry that drew these pixels, so the
    // judge measures the box this frame really painted instead of a box it
    // remembers.
    text.push_str(chrome);
    if let Some(name) = settings.scenario.name() {
        match bounds {
            Some(bounds) => {
                text.push_str(&format!(
                    "scenario={name} activated=true bounds={},{},{},{}\n",
                    marker_number(bounds.x),
                    marker_number(bounds.y),
                    marker_number(bounds.width),
                    marker_number(bounds.height),
                ));
            }
            None => text.push_str(&format!("scenario={name} activated=false\n")),
        }
    }
    write_atomic(&settings.marker, text.as_bytes())
        .map_err(|error| format!("write ready marker: {error}"))
}

fn publish_failure_marker(settings: &CaptureSettings, reason: &str) -> Result<(), String> {
    let clean: String = reason
        .chars()
        .map(|character| match character {
            '\n' | '\r' => ' ',
            other => other,
        })
        .collect();
    let clean = clean.trim();
    let reason = if clean.is_empty() {
        "unknown failure"
    } else {
        clean
    };
    let text = format!("CAPTURE_FAILED {reason}\n");
    write_atomic(&settings.marker, text.as_bytes())
        .map_err(|error| format!("write failure marker: {error}"))
}

thread_local! {
    static DRIVER: RefCell<Option<Driver>> = const { RefCell::new(None) };
}

pub fn install_driver(settings: CaptureSettings) {
    DRIVER.with(|slot| *slot.borrow_mut() = Some(Driver::new(settings)));
}

pub fn spawn_driver_thread() {
    let _ = thread::Builder::new()
        .name("nsh-capture-driver".into())
        .spawn(|| {
            loop {
                thread::sleep(Duration::from_millis(80));
                let (tx, rx) = mpsc::channel();
                glib::MainContext::default().invoke(move || {
                    let done = DRIVER.with(|slot| {
                        let mut slot = slot.borrow_mut();
                        slot.as_mut().is_none_or(Driver::tick)
                    });
                    let _ = tx.send(done);
                });
                match rx.recv_timeout(Duration::from_secs(120)) {
                    Ok(true) | Err(_) => break,
                    Ok(false) => {}
                }
            }
        });
}

#[cfg(test)]
#[path = "gtk_tests.rs"]
mod tests;
