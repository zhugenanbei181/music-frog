//! Read native widget layout after rendering. A route or state flag never proves visible controls.
use crate::capture_section::CaptureSection;
use crate::sidebar_chrome::{
    SIDEBAR_DOCK_ID, SIDEBAR_STACK_END_ID, SIDEBAR_TOGGLE_ID, SidebarChromeReceipt,
};
use crate::state::AppState;
use crate::types::app::Route;
use crate::types::message::bus::Message;
use crate::view::app_routing::APP_ROUTING_SCROLL_ID;
use crate::view::doctor::DOCTOR_SCROLL_ID;
use crate::view::editor::EDITOR_SCROLL_ID;
use crate::view::observation_pages::TRAFFIC_PAGE_SCROLL_ID;
use crate::view::overview::OVERVIEW_SCROLL_ID;
use crate::view::profiles::PROFILES_SCROLL_ID;
use crate::view::proxies::node_region_id;
use crate::view::proxies_controls::search_region_id;
use crate::view::rules::rules_list::row_region_id;
use crate::view::rules_tracer::TRACER_SCROLL_ID;
use crate::view::runtime::connection_search::highlight_id;
use crate::view::runtime::connections::CONNECTIONS_PAGE_SCROLL_ID;
use crate::view::settings::SETTINGS_SCROLL_ID;
use crate::view::sync::SYNC_SCROLL_ID;
use crate::view_root::aggregator_modal::AGGREGATOR_SCROLL_ID;
use crate::view_root::interaction_regions::InteractionRegion;
use crate::view_root::modals::dns_query::DNS_QUERY_SCROLL_ID;
use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation, operate};
use iced::widget::scrollable::AbsoluteOffset;
use iced::{Rectangle, Size, Task, Vector};
use infiltrator_contract::parity::FeatureId;
use std::sync::atomic::{AtomicBool, Ordering};

static CLIPPED_REGION_REPORTED: AtomicBool = AtomicBool::new(false);
static INCOMPLETE_REGION_REPORTED: AtomicBool = AtomicBool::new(false);

/// Half a logical pixel of slack where a measured edge lands on a clip edge.
///
/// Layout here is fractional (text heights and `Fill` shares divide the
/// viewport), so a region can end up exactly on its clip boundary and still be
/// reported as cut by float dust - and a scroll region can only ever close that
/// gap to the exact boundary, which is why the doctor page's recovery panel
/// never published: bounds bottom 458.3, clip bottom 456.0, and a scrollable
/// whose whole range was that same 2.3px. At the receipt's 1x resolution half a
/// pixel cannot hide any ink, so the measured region is the region. Anything
/// past this tolerance is still a clipped region and still fails the receipt.
const EDGE_TOLERANCE_PX: f32 = 0.5;

struct RevealScrollable {
    id: Id,
    offset: AbsoluteOffset<Option<f32>>,
}
impl Operation<Option<Rectangle>> for RevealScrollable {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation<Option<Rectangle>>)) {
        visit(self);
    }
    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _: Rectangle,
        _: Rectangle,
        _: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.id) {
            state.scroll_to(self.offset);
        }
    }
    fn finish(&self) -> Outcome<Option<Rectangle>> {
        // Deliver a real UI event after changing native scroll state. The next
        // layout is measured separately; this operation never publishes pixels.
        Outcome::Some(None)
    }
}

/// Page-section capture probe: align the section's top edge with the top of
/// the page scrollable's clip and measure the visible head.
///
/// A workbench section can be taller than the viewport, so full containment
/// is unreachable; the aligned head is the honest receipt that the named
/// section is the content on screen. A section shorter than the clip (the
/// settings about card) is aligned the same way, which keeps the section
/// capture distinct from the plain route-top capture.
struct AlignSection {
    scroll_id: Id,
    section_id: Id,
    viewport: Rectangle,
    scroll_bounds: Option<Rectangle>,
    content_bounds: Option<Rectangle>,
    clip: Option<Rectangle>,
    translation: Option<Vector>,
    section: Option<Rectangle>,
    section_visits: usize,
}
impl Operation<Option<Rectangle>> for AlignSection {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation<Option<Rectangle>>)) {
        visit(self);
    }
    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        _: &mut dyn Scrollable,
    ) {
        if id == Some(&self.scroll_id) {
            self.scroll_bounds = Some(bounds);
            self.content_bounds = Some(content);
            self.clip = self.viewport.intersection(&bounds);
            self.translation = Some(translation);
        }
    }
    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.section_id) {
            self.section_visits += 1;
            let mut visual = bounds;
            if let Some(translation) = self.translation {
                visual.x -= translation.x;
                visual.y -= translation.y;
            }
            self.section = Some(visual);
        }
    }
    fn finish(&self) -> Outcome<Option<Rectangle>> {
        if self.section_visits != 1 {
            return Outcome::Some(None);
        }
        let (Some(section), Some(translation), Some(clip)) =
            (self.section, self.translation, self.clip)
        else {
            return Outcome::Some(None);
        };
        // The scrollable clamps the target offset to its content bounds, so a
        // short section with not enough content below it can never reach the
        // clip top. The capture accepts that clamped rest position: chaining
        // the same clamped offset again would spin forever.
        let max_offset = self
            .scroll_bounds
            .zip(self.content_bounds)
            .map(|(bounds, content)| (content.height - bounds.height).max(0.0))
            .unwrap_or(0.0);
        let target = (translation.y + (section.y - clip.y)).clamp(0.0, max_offset);
        if (target - translation.y).abs() > 0.5 {
            return Outcome::Chain(Box::new(RevealScrollable {
                id: self.scroll_id.clone(),
                offset: AbsoluteOffset {
                    x: None,
                    y: Some(target),
                },
            }));
        }
        match clip.intersection(&section) {
            Some(visible) if visible.height > 0.0 => Outcome::Some(Some(visible)),
            _ => Outcome::Some(None),
        }
    }
}

/// The sidebar's own boxes, measured from the widget tree it just laid out.
///
/// The pane tags three boxes with the ids in `sidebar_chrome`; this operation
/// reports their layout rectangles in window coordinates, which is the
/// language the frame receipt speaks. It measures the layout, not the visible
/// head: the sidebar is not inside a scrollable, so the two are the same box,
/// and a form that mounted no box for one of the three ids simply leaves that
/// field empty - the receipt then refuses to describe the frame rather than
/// inventing a number for it.
struct SidebarChromeBoxes {
    stack_end: Option<Rectangle>,
    toggle: Option<Rectangle>,
    dock: Option<Rectangle>,
}

impl Operation<SidebarChromeReceipt> for SidebarChromeBoxes {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation<SidebarChromeReceipt>)) {
        visit(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        match id {
            Some(id) if id == &Id::new(SIDEBAR_STACK_END_ID) => self.stack_end = Some(bounds),
            Some(id) if id == &Id::new(SIDEBAR_TOGGLE_ID) => self.toggle = Some(bounds),
            Some(id) if id == &Id::new(SIDEBAR_DOCK_ID) => self.dock = Some(bounds),
            _ => {}
        }
    }

    fn finish(&self) -> Outcome<SidebarChromeReceipt> {
        Outcome::Some(SidebarChromeReceipt {
            stack_end: self.stack_end,
            toggle: self.toggle,
            dock: self.dock,
        })
    }
}

struct RequiredRegion {
    id: Id,
    found: Option<Rectangle>,
    contained: bool,
    measured: Option<Rectangle>,
    visits: usize,
}

struct VisibleRegion {
    target: Id,
    clip: Rectangle,
    translation: Vector,
    pending_scroll: Option<(Rectangle, Vector)>,
    found: Option<Rectangle>,
    required: Vec<RequiredRegion>,
    target_visits: usize,
    clipped: Option<(Rectangle, Rectangle)>,
    target_clipped: Option<(Rectangle, Rectangle)>,
    reveal_scroll: Option<Id>,
    reveal_offset: Option<Vector>,
    reveal_clip: Option<Rectangle>,
}
impl VisibleRegion {
    fn new(target: Id, size: Size) -> Self {
        Self {
            target,
            clip: Rectangle::with_size(size),
            translation: Vector::ZERO,
            pending_scroll: None,
            found: None,
            required: Vec::new(),
            target_visits: 0,
            clipped: None,
            target_clipped: None,
            reveal_scroll: None,
            reveal_offset: None,
            reveal_clip: None,
        }
    }
    fn requiring(mut self, id: Id) -> Self {
        self.required.push(RequiredRegion {
            id,
            found: None,
            contained: true,
            measured: None,
            visits: 0,
        });
        self
    }
    fn revealing(mut self, id: Id) -> Self {
        self.reveal_scroll = Some(id);
        self
    }
    fn requiring_peer(mut self, id: Id) -> Self {
        self.required.push(RequiredRegion {
            id,
            found: None,
            contained: false,
            measured: None,
            visits: 0,
        });
        self
    }
    fn visual(&self, mut bounds: Rectangle) -> Rectangle {
        bounds.x -= self.translation.x;
        bounds.y -= self.translation.y;
        bounds
    }
}
impl Operation<Option<Rectangle>> for VisibleRegion {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<Rectangle>>)) {
        let previous = (self.clip, self.translation);
        if let Some((bounds, offset)) = self.pending_scroll.take() {
            self.clip = self
                .clip
                .intersection(&self.visual(bounds))
                .unwrap_or_default();
            self.translation += offset;
        }
        operate(self);
        (self.clip, self.translation) = previous;
    }
    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.target)
            || self
                .required
                .iter()
                .any(|required| id == Some(&required.id))
        {
            if id == Some(&self.target) {
                self.target_visits += 1;
            }
            for required in &mut self.required {
                if id == Some(&required.id) {
                    required.visits += 1;
                }
            }
            let bounds = self.visual(bounds);
            for required in &mut self.required {
                if id == Some(&required.id) {
                    required.measured = Some(bounds);
                }
            }
            if [bounds.x, bounds.y, bounds.width, bounds.height]
                .iter()
                .all(|v| v.is_finite())
                && bounds.width > 0.0
                && bounds.height > 0.0
                && bounds.x >= self.clip.x - EDGE_TOLERANCE_PX
                && bounds.x + bounds.width <= self.clip.x + self.clip.width + EDGE_TOLERANCE_PX
            {
                // Fully visible reports keep their measured size; a report
                // taller than the clip is proven by its top-aligned head, so
                // only the visible part is the measured region.
                let fits_height = bounds.y >= self.clip.y - EDGE_TOLERANCE_PX
                    && bounds.y + bounds.height
                        <= self.clip.y + self.clip.height + EDGE_TOLERANCE_PX;
                let head_only = !fits_height
                    && bounds.height > self.clip.height
                    && bounds.y + 1.0 >= self.clip.y
                    && bounds.y <= self.clip.y + 1.0;
                if !(fits_height || head_only) {
                    self.clipped = Some((bounds, self.clip));
                    if id == Some(&self.target) {
                        self.target_clipped = self.clipped;
                    }
                    return;
                }
                let measured = if head_only {
                    // The head overlaps the clip by construction.
                    bounds
                        .intersection(&self.clip)
                        .expect("the top-aligned head overlaps the clip")
                } else {
                    bounds
                };
                if id == Some(&self.target) {
                    self.found = Some(measured);
                } else {
                    for required in &mut self.required {
                        if id == Some(&required.id) {
                            required.found = Some(measured);
                        }
                    }
                }
            } else if bounds.width > 0.0 && bounds.height > 0.0 {
                self.clipped = Some((bounds, self.clip));
                if id == Some(&self.target) {
                    self.target_clipped = self.clipped;
                }
            }
        }
    }
    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.pending_scroll = Some((bounds, translation));
        if self.reveal_scroll.as_ref() == id && id.is_some() {
            self.reveal_offset = Some(translation);
            self.reveal_clip = self.clip.intersection(&self.visual(bounds));
        }
    }
    fn finish(&self) -> Outcome<Option<Rectangle>> {
        if let Some((bounds, clip)) = self.target_clipped.or(self.clipped)
            && let (Some(id), Some(offset)) = (&self.reveal_scroll, self.reveal_offset)
            && let clip = self.reveal_clip.unwrap_or(clip)
            // A target wider than the viewport can never fit, so no scroll
            // would make the receipt provable.
            && bounds.width <= clip.width
        {
            // Centre targets smaller than the clip; top-align targets taller
            // than the clip so the head is visible in the viewport.
            let delta = if bounds.height <= clip.height {
                bounds.y - (clip.y + (clip.height - bounds.height) / 2.0)
            } else {
                bounds.y - clip.y
            };
            if delta != 0.0 {
                if !CLIPPED_REGION_REPORTED.swap(true, Ordering::Relaxed) {
                    eprintln!(
                        "native capture reveal {:?}: bounds={bounds:?} clip={clip:?} offset={offset:?} delta={delta}",
                        self.target
                    );
                }
                return Outcome::Chain(Box::new(RevealScrollable {
                    id: id.clone(),
                    offset: AbsoluteOffset {
                        x: None,
                        y: Some((offset.y + delta).max(0.0)),
                    },
                }));
            }
        }
        if let Some((bounds, clip)) = self.clipped
            && !CLIPPED_REGION_REPORTED.swap(true, Ordering::Relaxed)
        {
            eprintln!(
                "native capture region {:?} is clipped: bounds={bounds:?} clip={clip:?}",
                self.target
            );
        }
        let found = self.found.filter(|parent| {
            self.target_visits == 1
                && self.clipped.is_none()
                && self.required.iter().all(|required| {
                    required.visits == 1
                        && required.found.is_some_and(|child| {
                            !required.contained
                                || (child.x >= parent.x - EDGE_TOLERANCE_PX
                                    && child.y >= parent.y - EDGE_TOLERANCE_PX
                                    && child.x + child.width
                                        <= parent.x + parent.width + EDGE_TOLERANCE_PX
                                    && child.y + child.height
                                        <= parent.y + parent.height + EDGE_TOLERANCE_PX)
                        })
                })
        });
        if found.is_none() && !INCOMPLETE_REGION_REPORTED.swap(true, Ordering::Relaxed) {
            eprintln!(
                "native capture incomplete region {:?}: visits={} found={:?} required={:?}",
                self.target,
                self.target_visits,
                self.found,
                self.required
                    .iter()
                    .map(|region| (&region.id, region.visits, region.found, region.measured))
                    .collect::<Vec<_>>()
            );
        }
        Outcome::Some(found)
    }
}

impl AppState {
    pub(crate) fn capture_geometry_pending(&self) -> bool {
        self.shell.demo
            && self.shell.capture_marker.is_some()
            && !self.shell.capture_marker_written.load(Ordering::SeqCst)
    }

    pub(crate) fn capture_geometry_task(&self) -> Task<Message> {
        if !self.shell.demo || self.shell.capture_marker_written.load(Ordering::SeqCst) {
            return Task::none();
        }
        let Some(feature) = self.shell.capture_scenario else {
            return self.capture_section_geometry_task();
        };
        let target = match feature {
            FeatureId::ProxiesGroupExpanded | FeatureId::ProxiesSearchHighlight => {
                let Some((group, members)) = self.runtime.filtered_groups.first() else {
                    return Task::none();
                };
                let Some(node) = members.first() else {
                    return Task::none();
                };
                node_region_id(group, node)
            }
            FeatureId::ConnectionsCloseAllConfirm => InteractionRegion::Confirmation.id(),
            FeatureId::RulesOverrideEditor => InteractionRegion::Confirmation.id(),
            FeatureId::ConnectionsDetailsDrawer => InteractionRegion::Connection.id(),
            FeatureId::ConnectionsGrouping => InteractionRegion::ConnectionGroups.id(),
            FeatureId::LogsRedactedExport => InteractionRegion::LogExportDialog.id(),
            FeatureId::RuntimeTelemetryObservation => InteractionRegion::TrafficObservation.id(),
            FeatureId::ConnectionsSearchHighlight => highlight_id("group-0"),
            FeatureId::LogsSearchHighlight | FeatureId::LogsScrollLock => {
                Id::from("log-row-1".to_string())
            }
            FeatureId::ProxiesNodeDetailDrawer => InteractionRegion::ProxyInspection.id(),
            FeatureId::ProxiesProbeSettings => InteractionRegion::ProxyProbeSettings.id(),
            FeatureId::ProxiesGroupReorder => InteractionRegion::ProxyGroupOrder.id(),
            FeatureId::DnsLeakAlert => InteractionRegion::DnsLeakCard.id(),
            FeatureId::DnsHostsEditor => InteractionRegion::HostsEditor.id(),
            FeatureId::DnsQueryDetails => InteractionRegion::DnsQueryDialog.id(),
            FeatureId::RulesTracerDrawer => InteractionRegion::RuleTraceReport.id(),
            FeatureId::RulesStatisticsInspector => InteractionRegion::StatisticsReview.id(),
            FeatureId::RulesListEditor => InteractionRegion::RuleListEditor.id(),
            FeatureId::ProfilesFilterEditor => InteractionRegion::FilterTransaction.id(),
            FeatureId::DnsFakeIpFlushConfirm => InteractionRegion::CacheDialog.id(),
            FeatureId::DoctorFailureRecovery => InteractionRegion::DoctorReport.id(),
            FeatureId::DoctorRepairProgress => InteractionRegion::DoctorProgress.id(),
            FeatureId::SettingsLanguageChoice => InteractionRegion::LanguageChoices.id(),
            FeatureId::ProfilesSnapshotRestoreConfirm => InteractionRegion::RestoreReview.id(),
            FeatureId::ShellRoutingIntentControl | FeatureId::ShellRoutingIntentAuthentication => {
                InteractionRegion::RoutingIntentFailure.id()
            }
            FeatureId::ProxiesCustomNodeModal | FeatureId::ProxiesUriImportPreview => {
                InteractionRegion::Protocol.id()
            }
            FeatureId::SpeedtestDetailsModal => InteractionRegion::Speedtest.id(),
            FeatureId::ShellCommandPalette => InteractionRegion::Palette.id(),
            FeatureId::SettingsTunPermission => InteractionRegion::SettingsTunPermission.id(),
            FeatureId::SettingsLanSecurity => InteractionRegion::SettingsLanSecurity.id(),
            FeatureId::SettingsPortConflictRepair => InteractionRegion::SettingsPortConflict.id(),
            FeatureId::SettingsPermissionPanel => InteractionRegion::SettingsPermissionPanel.id(),
            // The core rollback is armed behind the shared confirmation
            // surface, so the business control the capture measures is the
            // confirmation itself.
            FeatureId::CoreVersionRollbackConfirm => InteractionRegion::Confirmation.id(),
            FeatureId::OverviewTopologyDrilldown => InteractionRegion::RulesSearchInput.id(),
            FeatureId::SpeedtestProgressCancel => InteractionRegion::SpeedtestProgressCancel.id(),
            FeatureId::SpeedtestHistoryComparison => InteractionRegion::SpeedtestHistory.id(),
            FeatureId::ShellKeyboardFocus => InteractionRegion::ShellKeyboardFocus.id(),
            FeatureId::OverviewReconnectMask => InteractionRegion::OverviewReconnectMask.id(),
            FeatureId::LifecycleRecoveryPanel => InteractionRegion::LifecycleRecovery.id(),
            FeatureId::ProfilesImportModal => InteractionRegion::ProfilesImportForm.id(),
            FeatureId::AppRoutingPolicyEditor => InteractionRegion::AppRoutingPolicy.id(),
            FeatureId::ProfilesSubscriptionError => InteractionRegion::OperationError.id(),
            FeatureId::RulesProviderRefreshError => InteractionRegion::OperationError.id(),
            FeatureId::ProfilesAggregatorPreview => InteractionRegion::AggregatorPreview.id(),
            FeatureId::ProfilesScriptSandbox => InteractionRegion::ScriptSandbox.id(),
            FeatureId::ProfilesScriptExportReview => InteractionRegion::ScriptExportReview.id(),
            FeatureId::ProfilesDiffViewer => InteractionRegion::SnapshotDiff.id(),
            FeatureId::EditorYamlErrorNavigation => InteractionRegion::YamlSyntaxAlert.id(),
            FeatureId::EditorLargeDocumentWindow | FeatureId::EditorSnippetInsertion => {
                // The document slot is the business surface, but the native
                // readback of this renderer never reproduces the text
                // widget's glyphs: the readback re-renders the queued
                // batches offscreen and the editor's text is queued through
                // a weak editor reference, so the readback shows an empty
                // document pane. The line-number gutter of the same slot is
                // drawn as plain text, so the measured region is the gutter:
                // the window's own line numbers, inside the document slot
                // the capture requires next to it.
                InteractionRegion::EditorGutter.id()
            }
            FeatureId::SyncConflictResolver => InteractionRegion::SyncConflictMerge.id(),
            _ => Id::new("page-content"),
        };
        let mut probe = VisibleRegion::new(
            target.clone(),
            Size::new(self.shell.viewport.width_px, self.shell.viewport.height_px),
        );
        if feature == FeatureId::RulesTracerDrawer {
            probe = probe.revealing(Id::new(TRACER_SCROLL_ID));
        }
        if feature == FeatureId::RuntimeTelemetryObservation {
            probe = probe
                .revealing(Id::new("runtime-scroll"))
                .requiring(InteractionRegion::TrafficRates.id())
                .requiring(InteractionRegion::TrafficFailure.id());
        }
        if matches!(
            feature,
            FeatureId::ConnectionsGrouping | FeatureId::ConnectionsSearchHighlight
        ) {
            let standalone = self.shell.current_route == Route::Connections;
            probe = probe
                .revealing(if standalone {
                    Id::new(CONNECTIONS_PAGE_SCROLL_ID)
                } else {
                    Id::new("runtime-scroll")
                })
                .requiring_peer(InteractionRegion::ConnectionGroupingControls.id())
                .requiring_peer(InteractionRegion::ConnectionSearch.id());
        }
        if feature == FeatureId::LogsScrollLock {
            probe = probe.requiring_peer(InteractionRegion::LogFollow.id());
        }
        if feature == FeatureId::LogsRedactedExport {
            probe = probe
                .requiring(InteractionRegion::LogExportStatus.id())
                .requiring(InteractionRegion::LogExportDetails.id())
                .requiring(InteractionRegion::LogExportRetry.id())
                .requiring(InteractionRegion::LogExportCancel.id());
        }
        if feature == FeatureId::LogsSearchHighlight {
            probe = probe.requiring_peer(InteractionRegion::LogsSearch.id());
        }
        if feature == FeatureId::ProfilesFilterEditor {
            // The narrow tier scrolls the editor page itself, so the filter
            // form is reached through the page's scroll; the wide tier keeps
            // the form's own scrollable.
            let filter_scroll = if self.shell.viewport.tier.is_narrow() {
                Id::new(EDITOR_SCROLL_ID)
            } else {
                Id::new("filter-scroll")
            };
            probe = probe
                .revealing(filter_scroll)
                .requiring(InteractionRegion::FilterAdvanced.id())
                .requiring(InteractionRegion::FilterStatus.id())
                .requiring(InteractionRegion::FilterDiscard.id())
                .requiring(InteractionRegion::FilterSave.id());
        }
        if feature == FeatureId::RulesListEditor {
            let Some(row_id) = self.editor.rule_list.row_id(0) else {
                return Task::none();
            };
            probe = probe
                .requiring(InteractionRegion::RuleListStatus.id())
                .requiring(InteractionRegion::RuleListPreview.id())
                .requiring(InteractionRegion::RuleListSave.id())
                .requiring(InteractionRegion::RuleListDiscard.id())
                .requiring_peer(row_region_id(row_id));
        }
        if feature == FeatureId::RulesStatisticsInspector {
            probe = probe
                .requiring(InteractionRegion::ConfirmationAccept.id())
                .requiring(InteractionRegion::ConfirmationCancel.id());
        }
        if feature == FeatureId::RulesOverrideEditor {
            probe = probe
                .requiring(InteractionRegion::ConfirmationDetails.id())
                .requiring(InteractionRegion::ConfirmationAccept.id())
                .requiring(InteractionRegion::ConfirmationCancel.id());
        }
        if feature == FeatureId::ProxiesSearchHighlight {
            probe = probe.requiring_peer(search_region_id());
        }
        if feature == FeatureId::DnsFakeIpFlushConfirm {
            probe = probe
                .requiring(InteractionRegion::CacheConfirm.id())
                .requiring(InteractionRegion::CacheCancel.id());
        }
        if feature == FeatureId::DnsQueryDetails {
            probe = probe
                .revealing(Id::new(DNS_QUERY_SCROLL_ID))
                .requiring(InteractionRegion::DnsQueryTabs.id())
                .requiring(InteractionRegion::DnsQueryName.id())
                .requiring(InteractionRegion::DnsQueryRecords.id())
                .requiring(InteractionRegion::DnsQueryRun.id())
                .requiring(InteractionRegion::DnsQueryCancel.id());
        }
        if feature == FeatureId::DnsHostsEditor {
            probe = probe
                .requiring(InteractionRegion::HostsAddress.id())
                .requiring(InteractionRegion::HostsDomain.id())
                .requiring(InteractionRegion::HostsRows.id())
                .requiring(InteractionRegion::HostsApply.id());
        }
        if feature == FeatureId::DnsLeakAlert {
            probe = probe.requiring(InteractionRegion::DnsLeakRun.id());
        }
        if feature == FeatureId::DoctorFailureRecovery {
            probe = probe.requiring(InteractionRegion::DoctorRetry.id());
        }
        if feature == FeatureId::ProfilesSnapshotRestoreConfirm {
            probe = probe
                .requiring(InteractionRegion::RestoreDetails.id())
                .requiring(InteractionRegion::RestoreConfirm.id())
                .requiring(InteractionRegion::RestoreCancel.id());
        }
        if feature == FeatureId::SettingsLanguageChoice {
            // The language card is the business control: the capture scrolls
            // the settings page until the card itself is the measured region.
            probe = probe.revealing(Id::new(SETTINGS_SCROLL_ID));
        }
        if matches!(
            feature,
            FeatureId::SettingsTunPermission
                | FeatureId::SettingsLanSecurity
                | FeatureId::SettingsPortConflictRepair
                | FeatureId::SettingsPermissionPanel
        ) {
            probe = probe.revealing(Id::new(SETTINGS_SCROLL_ID));
        }
        if feature == FeatureId::LifecycleRecoveryPanel {
            probe = probe.revealing(Id::new(DOCTOR_SCROLL_ID));
        }
        if feature == FeatureId::ProfilesImportModal {
            probe = probe.revealing(Id::new(PROFILES_SCROLL_ID));
        }
        if feature == FeatureId::AppRoutingPolicyEditor {
            // The compact tier stacks the sidebar under the content, so the
            // per-application policy grid is only reachable by scrolling.
            probe = probe.revealing(Id::new(APP_ROUTING_SCROLL_ID));
        }
        if feature == FeatureId::SyncConflictResolver {
            probe = probe.revealing(Id::new(SYNC_SCROLL_ID));
        }
        if matches!(
            feature,
            FeatureId::EditorLargeDocumentWindow | FeatureId::EditorSnippetInsertion
        ) {
            // The narrow tier scrolls the editor page, so the document slot
            // has to be brought into view before it can be measured. The
            // document slot the gutter belongs to has to be on screen too.
            probe = probe
                .revealing(Id::new(EDITOR_SCROLL_ID))
                .requiring_peer(InteractionRegion::EditorDocument.id());
        }
        if feature == FeatureId::EditorYamlErrorNavigation {
            // The narrow tier scrolls the editor page, so the syntax alert
            // can sit below the fold: the page's own scroll brings it back.
            probe = probe.revealing(Id::new(EDITOR_SCROLL_ID));
        }
        if feature == FeatureId::ProfilesAggregatorPreview {
            probe = probe.revealing(Id::new(AGGREGATOR_SCROLL_ID));
        }
        if matches!(
            feature,
            FeatureId::OverviewReconnectMask | FeatureId::SpeedtestProgressCancel
        ) {
            probe = probe.revealing(Id::new(OVERVIEW_SCROLL_ID));
        }
        if matches!(
            feature,
            FeatureId::ShellRoutingIntentControl | FeatureId::ShellRoutingIntentAuthentication
        ) {
            probe = probe
                .requiring(InteractionRegion::RoutingIntentRetry.id())
                .requiring(InteractionRegion::RoutingIntentDismiss.id());
        }
        if feature == FeatureId::ShellRoutingIntentAuthentication {
            probe = probe.requiring(InteractionRegion::RoutingIntentSettings.id());
        }
        if feature == FeatureId::ProxiesGroupReorder {
            probe = probe.requiring(InteractionRegion::ProxyGroupOrderList.id());
        }
        if feature == FeatureId::ProxiesProbeSettings {
            probe = probe.requiring(InteractionRegion::ProxyProbeTimeout.id());
        }
        operate(probe).map(move |bounds| {
            let bounds = bounds.map(|rect| {
                if target == Id::new("page-content") {
                    Rectangle {
                        x: rect.x,
                        y: rect.y,
                        width: rect.width.min(480.0),
                        height: rect.height.min(260.0),
                    }
                } else {
                    rect
                }
            });
            Message::CaptureRegionMeasured(bounds)
        })
    }
}

impl AppState {
    /// The sidebar's own chrome boxes, measured before a frame is published.
    ///
    /// A frame's receipt is only honest while its numbers come from the layout
    /// that painted the frame, and the sidebar is the one part of the shell
    /// whose extent depends on the registry, the tier and the user's expansion
    /// preference at once. The probe walks the live tree on every capture tick,
    /// so a relayout - a resize, a collapse - can never leave the frame
    /// describing the sidebar that was there before it.
    pub(crate) fn capture_sidebar_chrome_task(&self) -> Task<Message> {
        if !self.capture_geometry_pending() {
            return Task::none();
        }
        operate(SidebarChromeBoxes {
            stack_end: None,
            toggle: None,
            dock: None,
        })
        .map(Message::CaptureSidebarMeasured)
    }

    /// Page-variant captures align their named section with the top of the
    /// page's clip before the marker is written; the route default keeps the
    /// page top.
    fn capture_section_geometry_task(&self) -> Task<Message> {
        let (target, page_scroll) = match self.shell.capture_section {
            CaptureSection::RouteTop => return Task::none(),
            CaptureSection::TrafficAudit => {
                let page_scroll = if self.shell.current_route == Route::Traffic {
                    Id::new(TRAFFIC_PAGE_SCROLL_ID)
                } else {
                    Id::new("runtime-scroll")
                };
                (InteractionRegion::TrafficAudit.id(), page_scroll)
            }
            CaptureSection::SettingsAbout => (
                InteractionRegion::SettingsAbout.id(),
                Id::new(SETTINGS_SCROLL_ID),
            ),
            CaptureSection::ProfilesGrid => (
                InteractionRegion::ProfilesGrid.id(),
                Id::new(PROFILES_SCROLL_ID),
            ),
        };
        let probe = AlignSection {
            scroll_id: page_scroll,
            section_id: target,
            viewport: Rectangle::with_size(Size::new(
                self.shell.viewport.width_px,
                self.shell.viewport.height_px,
            )),
            scroll_bounds: None,
            content_bounds: None,
            clip: None,
            translation: None,
            section: None,
            section_visits: 0,
        };
        operate(probe).map(Message::CaptureRegionMeasured)
    }
}

#[cfg(test)]
#[path = "../tests/gui/capture_geometry_tests.rs"]
mod tests;
