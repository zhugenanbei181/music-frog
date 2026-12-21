//! GTK-side native capture driver: real widget actions, settled offscreen
//! renderer readback and the `CAPTURE_READY` receipt marker.
//!
//! Outcome checks compare only the anchor's rendered pixel region. Every
//! wait has an explicit deadline; failures publish an atomic `CAPTURE_FAILED`
//! marker instead of a receipt.

use super::CaptureSettings;
use super::keyboard;
use super::scenario::{Outcome, ScenarioPlan, Step};
use crate::route::Route;
use nsh_platform_linux::gtk4::{self, gdk, glib, graphene, prelude::*};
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
const MAX_SCROLL_STEPS: u32 = 8;

static TEMP_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone)]
struct RenderedFrame {
    png: Vec<u8>,
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    stride: usize,
}

impl RenderedFrame {
    fn same_pixels(&self, other: &Self) -> bool {
        self.width == other.width
            && self.height == other.height
            && self.stride == other.stride
            && self.pixels == other.pixels
    }
}

enum Phase {
    Waiting {
        deadline: Instant,
        stable: u32,
        last_frame: Option<RenderedFrame>,
        last_issue: String,
        scroll_attempts: u32,
    },
    Awaiting {
        deadline: Instant,
        baseline: RenderedFrame,
        baseline_anchor: Option<Bounds>,
        last_frame: Option<RenderedFrame>,
        stable: u32,
        ticks: u32,
        outcome: Outcome,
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
    },
    Inactive {
        frame: RenderedFrame,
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
                };
                false
            }
            Next::Ready { bounds, frame } => {
                match publish_marker(&self.settings, Some(bounds), &frame.png) {
                    Ok(()) => {
                        self.phase = Phase::Finished;
                        true
                    }
                    Err(error) => self.fail(format!("could not publish CAPTURE_READY: {error}")),
                }
            }
            Next::Inactive { frame } => match publish_marker(&self.settings, None, &frame.png) {
                Ok(()) => {
                    self.phase = Phase::Finished;
                    true
                }
                Err(error) => self.fail(format!("could not publish CAPTURE_READY: {error}")),
            },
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

        match &mut self.phase {
            Phase::Waiting {
                deadline,
                stable,
                last_frame,
                last_issue,
                scroll_attempts,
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
                if *stable < 4 {
                    return Next::Pending;
                }
                if let Some(plan) = plan {
                    let baseline_anchor = anchor_bounds(&content, plan_anchor(plan.outcome));
                    match perform_steps(&content, plan) {
                        Ok(()) => {
                            log::info!("native capture: activated {scenario_name}");
                            Next::Activated {
                                baseline: frame,
                                baseline_anchor,
                                outcome: plan.outcome,
                                deadline: (now + SETTLING_TIMEOUT).min(total_deadline),
                            }
                        }
                        Err(StepError::NeedsScroll(target)) => {
                            if *scroll_attempts >= MAX_SCROLL_STEPS {
                                return Next::Failed(format!(
                                    "scenario {scenario_name} could not execute: control \
                                     {target:?} is not reachable after scrolling"
                                ));
                            }
                            *scroll_attempts += 1;
                            keyboard::page_down(&window);
                            *stable = 0;
                            *last_frame = None;
                            *last_issue = format!("control {target:?} to scroll into view");
                            Next::Pending
                        }
                        Err(StepError::Failed(error)) => {
                            log::warn!("native capture: {scenario_name}: {error}");
                            Next::Failed(format!(
                                "scenario {scenario_name} could not execute: {error}"
                            ))
                        }
                    }
                } else {
                    Next::Inactive { frame }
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
                    Next::Ready { bounds, frame }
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
    /// The target is culled or clipped out of the current scroll viewport;
    /// the driver scrolls the page and retries after the next stable frame.
    NeedsScroll(String),
    Failed(String),
}

fn perform_steps(content: &gtk4::Widget, plan: ScenarioPlan) -> Result<(), StepError> {
    for step in plan.steps {
        match *step {
            Step::Type { target, value } => {
                type_into(content, target, value).map_err(StepError::Failed)?
            }
            Step::Press { target } => press(content, target)?,
        }
    }
    Ok(())
}

fn press(content: &gtk4::Widget, target: &str) -> Result<(), StepError> {
    let Some(widget) = find_widget(content, target) else {
        return Err(StepError::NeedsScroll(target.to_owned()));
    };
    if !(widget.is_visible() && widget.is_mapped()) {
        return Err(StepError::NeedsScroll(target.to_owned()));
    }
    // A widget inside a scrolled window stays GTK-visible even when its
    // allocation lies below the visible viewport, so visibility flags alone
    // would activate a control the operator cannot see. Require the target's
    // rendered bounds to intersect the viewport before pressing, and let the
    // driver scroll until they do.
    let Some(bounds) = bounds_in(content, &widget) else {
        return Err(StepError::NeedsScroll(target.to_owned()));
    };
    if clip_to_viewport(bounds, (content.width(), content.height())).is_none() {
        return Err(StepError::NeedsScroll(target.to_owned()));
    }
    widget
        .activate_action("nsh.activate", None)
        .map_err(|error| {
            StepError::Failed(format!("control {target:?} refused its press: {error}"))
        })?;
    Ok(())
}

fn type_into(content: &gtk4::Widget, target: &str, value: &str) -> Result<(), String> {
    let host = find_widget(content, target)
        .filter(|widget| widget.is_visible() && widget.is_mapped())
        .ok_or_else(|| format!("input {target:?} is not visible"))?;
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
    Err(format!("input {target:?} has no native text editor"))
}

fn capture_window() -> Option<gtk4::Window> {
    gtk4::Window::list_toplevels()
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk4::Window>().ok())
        .find(|window| window.is_visible() && window.child().is_some())
}

fn ready_widget_id(route: Route) -> &'static str {
    match route {
        Route::Overview => "overview-cards-band",
        Route::Proxies => "proxies-viewport",
        Route::Profiles => "profiles-catalog-summary",
        Route::Rules => "rules-search",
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

fn descendants(root: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut found = vec![root.clone()];
    let mut child = root.first_child();
    while let Some(widget) = child {
        found.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    found
}

fn find_widget(root: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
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

fn bounds_in(content: &gtk4::Widget, widget: &gtk4::Widget) -> Option<Bounds> {
    let rect = widget.compute_bounds(content)?;
    let bounds = Bounds {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    };
    (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
}

/// Render the window's child widget tree through the same GSK renderer the
/// compositor frame comes from. This is the native renderer readback that
/// `rendered_frame.py` compares with the compositor screenshot.
fn render_frame(window: &gtk4::Window) -> Result<RenderedFrame, String> {
    let child = window.child().ok_or("the capture window shows nothing")?;
    let scale_factor = window.scale_factor();
    if scale_factor != 1 {
        return Err(format!(
            "capture window scale factor {scale_factor} is unsupported; expected 1"
        ));
    }
    window.allocate(window.width(), window.height(), -1, None);
    let (w, h) = (child.width(), child.height());
    if w <= 0 || h <= 0 {
        return Err(format!("capture content has invalid size {w}x{h}"));
    }
    let snapshot = gtk4::Snapshot::new();
    let origin = child
        .compute_point(window, &graphene::Point::zero())
        .unwrap_or_else(graphene::Point::zero);
    snapshot.translate(&graphene::Point::new(-origin.x(), -origin.y()));
    window.snapshot_child(&child, &snapshot);
    let node = snapshot
        .to_node()
        .ok_or("the capture window rendered an empty scene")?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    let (pw, ph) = (w as f32, h as f32);
    let viewport = graphene::Rect::new(0.0, 0.0, pw, ph);
    let texture = renderer.render_texture(&node, Some(&viewport));
    let texture_width = u32::try_from(texture.width())
        .ok()
        .filter(|width| *width > 0)
        .ok_or_else(|| format!("rendered texture has invalid width {}", texture.width()))?;
    let texture_height = u32::try_from(texture.height())
        .ok()
        .filter(|height| *height > 0)
        .ok_or_else(|| format!("rendered texture has invalid height {}", texture.height()))?;
    if (texture_width, texture_height) != (w as u32, h as u32) {
        return Err(format!(
            "rendered texture is {texture_width}x{texture_height}, expected {}x{}",
            w as u32, h as u32
        ));
    }
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    if downloader.format() != gdk::MemoryFormat::R8g8b8a8 {
        return Err(format!(
            "rendered texture format {:?} is not R8g8b8a8",
            downloader.format()
        ));
    }
    let (pixel_bytes, stride) = downloader.download_bytes();
    let pixel_slice: &[u8] = pixel_bytes.as_ref();
    let row_bytes = (texture_width as usize)
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or("rendered texture row size overflow")?;
    if stride < row_bytes {
        return Err(format!(
            "rendered texture stride {stride} is smaller than row size {row_bytes}"
        ));
    }
    let required = stride
        .checked_mul(texture_height as usize)
        .ok_or("rendered texture pixel size overflow")?;
    if pixel_slice.len() < required {
        return Err(format!(
            "rendered texture pixels {} are shorter than stride*height {required}",
            pixel_slice.len()
        ));
    }
    let png = texture.save_to_png_bytes().to_vec();
    if png_size(&png) != Some((texture_width, texture_height)) {
        return Err(format!(
            "rendered PNG dimensions {:?} do not match {texture_width}x{texture_height}",
            png_size(&png)
        ));
    }
    Ok(RenderedFrame {
        png,
        pixels: pixel_slice.to_vec(),
        width: texture_width,
        height: texture_height,
        stride,
    })
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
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
) -> Result<(), String> {
    write_atomic(&settings.rendered_frame, frame)
        .map_err(|error| format!("write rendered frame: {error}"))?;
    let mut text = format!(
        "CAPTURE_READY page={} skin={}\n",
        settings.page_marker, settings.skin_setting
    );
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
