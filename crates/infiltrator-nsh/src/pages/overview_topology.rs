//! The Overview topology card: the shared five-stage traffic chain, its
//! flow links and stage drilldowns. Every fact comes from the owner's
//! published topology snapshot; a stage press only moves the local route
//! stack and never submits a business write.

use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::traffic_topology::TrafficTopologyStage;
use infiltrator_presentation::traffic_topology_projection::{page_for_stage, status_label};
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::components::ui::{self, Tone};
use crate::{nav, route::Route, store};

pub(super) fn body() -> impl IntoElement {
    let drawable =
        computed(|| store::read(|s| s.is_some_and(|s| s.traffic_topology.is_drawable())));
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_col()
                .gap(px(2.0))
                .test_id("overview-topology")
                .child(
                    text(|| {
                        let locale = store::locale();
                        store::read(|s| topology_facts(&locale, s).0)
                    })
                    .text_color(|| theme().muted_foreground),
                )
                .child(when(
                    move || {
                        let locale = store::locale();
                        store::read(|s| topology_facts(&locale, s).1.is_some())
                    },
                    move || {
                        text(move || {
                            let locale = store::locale();
                            store::read(|s| topology_facts(&locale, s).1.unwrap_or_default())
                        })
                        .text_size(ui::role_size(TextRole::Micro))
                        .text_color(|| theme().muted_foreground)
                    },
                )),
        )
        .child(when(move || drawable.get(), stage_chain).otherwise(view))
}

fn stage_chain() -> impl IntoElement {
    let mut chain = view()
        .test_id("overview-topology-stages")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2();
    let stages = TrafficTopologyStage::ALL;
    for (index, stage) in stages.into_iter().enumerate() {
        if index > 0 {
            chain = chain.child(flow_link(stages[index - 1], stage));
        }
        chain = chain.child(stage_chip(stage));
    }
    chain
}

fn flow_link(from: TrafficTopologyStage, to: TrafficTopologyStage) -> impl IntoElement {
    let active = computed(move || {
        store::read(|s| {
            s.is_some_and(|s| {
                s.traffic_topology
                    .link(from, to)
                    .is_some_and(|link| link.active)
            })
        })
    });
    text("→")
        .test_id(&format!(
            "overview-topology-link-{}-{}",
            from.as_str(),
            to.as_str()
        ))
        .text_size(ui::role_size(TextRole::Caption))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(move || {
            if active.get() {
                ui::tone_ink(Tone::Accent)
            } else {
                theme().muted_foreground
            }
        })
}

fn stage_chip(stage: TrafficTopologyStage) -> impl IntoElement {
    let opener = element_ref();
    let active = computed(move || {
        store::read(|s| {
            s.is_some_and(|s| {
                s.traffic_topology
                    .node(stage)
                    .is_some_and(|node| node.active)
            })
        })
    });
    let detail = computed(move || {
        store::read(|s| {
            s.and_then(|s| s.traffic_topology.node(stage))
                .map(|node| node.detail.clone())
                .unwrap_or_default()
        })
    });
    button()
        .test_id(&format!("overview-topology-stage-{}", stage.as_str()))
        .element_ref(&opener)
        .on_press(move || {
            if let Some(page) = page_for_stage(stage) {
                nav::push_from(Route::from_shell_page(page.nav_target()), opener);
            }
        })
        .flex_col()
        .items_start()
        .gap(px(2.0))
        .flex_1()
        .min_w(|| ui::clamped_min_w_inset(112.0, 48.0))
        .px_2()
        .py_2()
        .rounded(|| theme().radius)
        .bg(move || {
            if active.get() {
                ui::tint(Tone::Accent)
            } else {
                theme().card
            }
        })
        .border_1()
        .border_color(move || {
            if active.get() {
                ui::tone_border(Tone::Accent)
            } else {
                theme().border
            }
        })
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(ui::status_dot(move || {
                    if active.get() {
                        Tone::Accent
                    } else {
                        Tone::Neutral
                    }
                }))
                .child(
                    text(move || store::tr(stage_title_key(stage)))
                        .text_size(ui::role_size(TextRole::Caption))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(|| theme().foreground),
                ),
        )
        .child(
            when(
                move || !detail.get().is_empty(),
                move || {
                    text(move || detail.get())
                        .text_size(ui::role_size(TextRole::Micro))
                        .text_color(|| theme().muted_foreground)
                },
            )
            .otherwise(view),
        )
}

const fn stage_title_key(stage: TrafficTopologyStage) -> &'static str {
    match stage {
        TrafficTopologyStage::Inbound => "overview_topology_stage_inbound",
        TrafficTopologyStage::Sniffer => "overview_topology_stage_sniffer",
        TrafficTopologyStage::RuleSet => "overview_topology_stage_rule_set",
        TrafficTopologyStage::ProxyGroup => "overview_topology_stage_proxy_group",
        TrafficTopologyStage::Outbound => "overview_topology_stage_outbound",
    }
}

/// The topology card's two facts: the shared status word and the
/// node/link summary. They stay separate so neither is glued to the other
/// and each keeps its own style; `SurfaceSnapshot` owns both.
pub(super) fn topology_facts(
    locale: &str,
    snapshot: Option<&SurfaceSnapshot>,
) -> (String, Option<String>) {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return (lang.text("shell_readout_unknown").into_owned(), None);
    };
    let topology = &snapshot.traffic_topology;
    let status = status_label(topology, &lang);
    let summary = lang.tr("overview_topology_summary_pattern");
    let summary = interpolate(
        &summary,
        &[
            ("nodes", &topology.nodes.len().to_string()),
            ("links", &topology.links.len().to_string()),
        ],
    );
    (status, Some(summary))
}
