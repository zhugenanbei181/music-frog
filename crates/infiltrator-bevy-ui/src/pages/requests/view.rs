//! Typed view state for the Requests page.
//!
//! The page owns exactly one selection state: the feed (`Recent`/`Live`/
//! `Closed`) and the five contract-owned facet selections. Records stay in
//! the shared `LatestSurfaceSnapshot` render cache; this module never keeps
//! a second record list or derives rule/app/MITM facts from strings.

use super::{RequestFeed, RequestFeedEvent};
use bevy::ecs::component::Component;
use infiltrator_contract::request_tracker::facets::{
    RequestAppId, RequestFacetOptions, RequestFacetSelection, RequestMitmFacet, RequestRuleKind,
};
use infiltrator_contract::request_tracker::{RequestHistoryFilter, RequestNetwork};

/// The one page-local view state. `feed` and `facets` are the only mutable
/// selections; every record fact is read from the shared render cache.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestsViewStateComponent(pub RequestsViewState);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestsViewState {
    pub feed: RequestFeed,
    pub facets: RequestFacetSelection,
}

impl RequestsViewState {
    pub fn new(feed: RequestFeed) -> Self {
        Self {
            feed,
            facets: RequestFacetSelection::default(),
        }
    }

    /// Build the state from the feed and facet selection the page mounted.
    pub fn from_parts(feed: RequestFeed, facets: RequestFacetSelection) -> Self {
        Self { feed, facets }
    }

    /// The contract filter this view currently asks for.
    pub fn filter(&self) -> RequestHistoryFilter {
        self.feed.filter_with_facets(self.facets.clone())
    }

    /// Apply one typed feed transition.
    pub fn apply_feed(&mut self, event: RequestFeedEvent) {
        self.feed = self.feed.apply(event);
    }

    /// Toggle one facet value: selecting an already selected chip clears it.
    pub fn toggle_facet(&mut self, choice: &RequestFacetChoice) {
        match choice {
            RequestFacetChoice::Network(network) => {
                self.facets.network = toggle_copy(self.facets.network, *network);
            }
            RequestFacetChoice::Rule(rule) => {
                self.facets.rule = toggle_clone(self.facets.rule.as_ref(), rule);
            }
            RequestFacetChoice::Mitm(mitm) => {
                self.facets.mitm = toggle_copy(self.facets.mitm, *mitm);
            }
            RequestFacetChoice::App(app) => {
                self.facets.app = toggle_clone(self.facets.app.as_ref(), app);
            }
            RequestFacetChoice::Outbound(outbound) => {
                self.facets.outbound = toggle_clone(self.facets.outbound.as_ref(), outbound);
            }
        }
    }

    /// Clear one facet kind, restoring its `全部` option.
    pub fn clear_facet(&mut self, kind: RequestFacetKind) {
        match kind {
            RequestFacetKind::Network => self.facets.network = None,
            RequestFacetKind::Rule => self.facets.rule = None,
            RequestFacetKind::Mitm => self.facets.mitm = None,
            RequestFacetKind::App => self.facets.app = None,
            RequestFacetKind::Outbound => self.facets.outbound = None,
        }
    }

    pub fn facet_selected(&self, choice: &RequestFacetChoice) -> bool {
        match choice {
            RequestFacetChoice::Network(network) => self.facets.network == Some(*network),
            RequestFacetChoice::Rule(rule) => self.facets.rule.as_ref() == Some(rule),
            RequestFacetChoice::Mitm(mitm) => self.facets.mitm == Some(*mitm),
            RequestFacetChoice::App(app) => self.facets.app.as_ref() == Some(app),
            RequestFacetChoice::Outbound(outbound) => {
                self.facets.outbound.as_ref() == Some(outbound)
            }
        }
    }

    pub fn facet_is_empty(&self, kind: RequestFacetKind) -> bool {
        match kind {
            RequestFacetKind::Network => self.facets.network.is_none(),
            RequestFacetKind::Rule => self.facets.rule.is_none(),
            RequestFacetKind::Mitm => self.facets.mitm.is_none(),
            RequestFacetKind::App => self.facets.app.is_none(),
            RequestFacetKind::Outbound => self.facets.outbound.is_none(),
        }
    }
}

fn toggle_copy<T: Copy + PartialEq>(current: Option<T>, next: T) -> Option<T> {
    if current == Some(next) {
        None
    } else {
        Some(next)
    }
}

fn toggle_clone<T: Clone + PartialEq>(current: Option<&T>, next: &T) -> Option<T> {
    if current == Some(next) {
        None
    } else {
        Some(next.clone())
    }
}

/// The five facet rows the upstream Requests filter publishes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RequestFacetKind {
    #[default]
    Network,
    Rule,
    Mitm,
    App,
    Outbound,
}

impl RequestFacetKind {
    pub const ALL: [Self; 5] = [
        Self::Network,
        Self::Rule,
        Self::Mitm,
        Self::App,
        Self::Outbound,
    ];

    /// The heading for this facet. `MITM` stays a protocol term, not
    /// translated product copy.
    pub fn label(self) -> FacetLabel {
        match self {
            Self::Network => FacetLabel::Key("network_check"),
            Self::Rule => FacetLabel::Key("connection_column_rule"),
            Self::Mitm => FacetLabel::Plain("MITM".to_owned()),
            Self::App => FacetLabel::Key("connection_column_process"),
            Self::Outbound => FacetLabel::Key("connection_column_proxy_chain"),
        }
    }
}

/// A facet row heading: either a shared-copy key or a protocol term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FacetLabel {
    Key(&'static str),
    Plain(String),
}

/// One typed facet choice. The payloads are the contract's own identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestFacetChoice {
    Network(RequestNetwork),
    Rule(RequestRuleKind),
    Mitm(RequestMitmFacet),
    App(RequestAppId),
    Outbound(String),
}

impl RequestFacetChoice {
    pub fn kind(&self) -> RequestFacetKind {
        match self {
            Self::Network(_) => RequestFacetKind::Network,
            Self::Rule(_) => RequestFacetKind::Rule,
            Self::Mitm(_) => RequestFacetKind::Mitm,
            Self::App(_) => RequestFacetKind::App,
            Self::Outbound(_) => RequestFacetKind::Outbound,
        }
    }

    /// The visible value; technical identities stay in their wire spelling.
    pub fn label(&self) -> String {
        match self {
            Self::Network(network) => network.as_str().to_owned(),
            Self::Rule(rule) => rule.wire_name().to_owned(),
            Self::Mitm(_) => "MITM".to_owned(),
            Self::App(app) => app.as_str().to_owned(),
            Self::Outbound(outbound) => outbound.clone(),
        }
    }
}

/// Every option of one facet, read only from the contract's published table.
pub fn facet_options_for(
    kind: RequestFacetKind,
    options: &RequestFacetOptions,
) -> Vec<RequestFacetChoice> {
    match kind {
        RequestFacetKind::Network => options
            .networks
            .iter()
            .copied()
            .map(RequestFacetChoice::Network)
            .collect(),
        RequestFacetKind::Rule => options
            .rules
            .iter()
            .cloned()
            .map(RequestFacetChoice::Rule)
            .collect(),
        RequestFacetKind::Mitm => options
            .mitm
            .iter()
            .copied()
            .map(RequestFacetChoice::Mitm)
            .collect(),
        RequestFacetKind::App => options
            .apps
            .iter()
            .cloned()
            .map(RequestFacetChoice::App)
            .collect(),
        RequestFacetKind::Outbound => options
            .outbounds
            .iter()
            .cloned()
            .map(RequestFacetChoice::Outbound)
            .collect(),
    }
}

/// One selectable control on the page. Keeping every selection under one
/// typed component lets one observer route all clicks without a second
/// marker vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestSelectionControl {
    Feed(RequestFeed),
    Facet(RequestFacetChoice),
    Clear(RequestFacetKind),
}

impl Default for RequestSelectionControl {
    fn default() -> Self {
        Self::Feed(RequestFeed::default())
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestSelectionVisual(pub RequestSelectionControl);

#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestSelectionLabel(pub RequestSelectionControl);
