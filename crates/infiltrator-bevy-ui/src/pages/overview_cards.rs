//! Telemetry and topology cards for the Overview page.
//!
//! Subtree scenes composing the topology chain, subscription quota,
//! active exit node card (BEVY-GAP-019), and system proxy / TUN master cards (BEVY-GAP-021).

use crate::a11y::{semantic_node, switch_node};
use crate::pages::overview::{AccentContainerFill, AccentFill, BorderFill, SurfaceElevatedFill};
use crate::pages::overview_restamp::{
    ActiveExitText, ActiveExitTextKind, OverviewMasterSwitchButton, OverviewMasterSwitchText,
    OverviewMasterSwitchTextKind, SubscriptionQuotaCard, SubscriptionQuotaProgress,
    SubscriptionQuotaText, SubscriptionQuotaTextKind, active_exit_text_value,
    master_switch_status_color, master_switch_text_value, subscription_quota_text_value,
};
use bevy::a11y::AccessibilityNode;
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::feathers::theme::ThemeBackgroundColor;
use bevy::feathers::theme::ThemeTextColor;
use bevy::scene::{Scene, bsn};
use bevy::text::TextColor;
use bevy::text::TextLayout;
use bevy::ui::prelude::{
    AlignItems, BackgroundColor, BorderRadius, Display, FlexDirection, FlexWrap, JustifyContent,
    Node, Overflow, RepeatedGridTrack, UiRect, percent,
};
use bevy::ui::widget::Text;
use bevy::ui_widgets::Button;
use infiltrator_bevy_widgets::button::{ButtonDisabled, ControlVisual};
use infiltrator_bevy_widgets::feathers_theme::Token;
use infiltrator_bevy_widgets::icon::{IconId, icon_scene};
use infiltrator_bevy_widgets::localization::{LocalizedLabel, LocalizedText, UiLocale};
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::palette::rem;
use infiltrator_bevy_widgets::surface::surface_scene;
use infiltrator_bevy_widgets::text::TextRole;
use infiltrator_bevy_widgets::theme::{radius, space};
use infiltrator_contract::a11y::ShellA11yNode;
use infiltrator_contract::active_exit::ActiveExitSnapshot;
use infiltrator_contract::design_resources;
use infiltrator_contract::subscription_quota::SubscriptionQuotaSnapshot;
use infiltrator_contract::surface_snapshot::ProfileSnapshot;
use infiltrator_contract::system_toggle::{SystemToggle, SystemToggleSnapshot};
use infiltrator_presentation::profile_metadata_projection;
use infiltrator_presentation::routing_intent_projection::routing_intent_copy_key;
use infiltrator_presentation::subscription_quota_projection::{QuotaGrade, project_quota};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::routing_intent::{RoutingIntent, RoutingIntentSnapshot};

/// One-off layout value (not a ladder rung): the preferred width of a master
/// switch card before the row wraps. The shared `metrics` carry no card width.
const MASTER_CARD_BASIS_PX: f32 = 280.0;

/// Marker on active exit node card (BEVY-GAP-019).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveExitNodeCard;

/// Marker on system proxy master switch card (BEVY-GAP-021).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemProxyMasterCard;

/// Marker on TUN master switch card (BEVY-GAP-021).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TunMasterCard;

/// Marker on the owner-backed subscription table inside the quota card.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct OverviewSubscriptionTable {
    pub revision: u64,
    pub locale: String,
}

/// Marker on one subscription table body owned by its table.
///
/// The body carries the owning table so a rebuild retires only that table's
/// previous body, never rows of a second mounted consumer.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverviewSubscriptionTableBody {
    pub table: Entity,
}

impl Default for OverviewSubscriptionTableBody {
    fn default() -> Self {
        Self {
            table: Entity::PLACEHOLDER,
        }
    }
}

/// Explicit fixture adapter retained for deterministic demo/screenshot hosts.
#[cfg(any(feature = "capture-tools", test))]
pub fn subscription_quota_scene(palette: &UiPalette) -> impl Scene + use<> {
    subscription_quota_scene_with_snapshot(
        &SubscriptionQuotaSnapshot::demo_fixture(),
        &[],
        UiLocale::default().code(),
        palette,
    )
}

/// Subscription quota dashboard projected from the active profile snapshot.
pub fn subscription_quota_scene_with_snapshot(
    snapshot: &SubscriptionQuotaSnapshot,
    profiles: &[ProfileSnapshot],
    language: &str,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let mut quota_a11y = accesskit::Node::new(accesskit::Role::Region);
    quota_a11y.set_label(UiLocale::default().text("overview_subscription_quota"));
    let quota = project_quota(snapshot, &Lang(language));
    let profile = subscription_quota_text_value(&quota, SubscriptionQuotaTextKind::Profile);
    let expiry = subscription_quota_text_value(&quota, SubscriptionQuotaTextKind::Expiry);
    let metrics = subscription_quota_text_value(&quota, SubscriptionQuotaTextKind::Metrics);
    let reset = subscription_quota_text_value(&quota, SubscriptionQuotaTextKind::Reset);
    let status = subscription_quota_text_value(&quota, SubscriptionQuotaTextKind::Status);
    let status_color = quota_status_color(quota.grade, palette);
    let progress_percent = quota.fraction.unwrap_or(0.0) * 100.0;

    surface_scene(
        vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S8),
                    }
                    AccessibilityNode(quota_a11y) LocalizedLabel::plain("overview_subscription_quota")
                    SubscriptionQuotaCard
                    Children [
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                            column_gap: rem(space::S8),
                        }
                        Children [
                            @{ icon_scene(IconId::FileText, 16.0, palette.accent) }
                            --
                            LocalizedText::plain("overview_subscription_quota") TextRole(design_resources::TextRole::Caption)
                        ]
                        --
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            flex_wrap: FlexWrap::Wrap,
                            row_gap: rem(space::S4),
                        }
                        Children [
                            Text({ profile }) SubscriptionQuotaText(SubscriptionQuotaTextKind::Profile) TextRole(design_resources::TextRole::Heading)
                            --
                            Node {
                                padding: UiRect::axes(rem(space::S8), rem(space::S2)),
                                border_radius: BorderRadius::all(rem(radius::XS)),
                            }
                            ThemeBackgroundColor({ Token::AccentContainer })
                            AccentContainerFill
                            Children [
                                Text({ expiry }) SubscriptionQuotaText(SubscriptionQuotaTextKind::Expiry) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::Accent })
                            ]
                        ]
                        --
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                        }
                        Children [
                            Text({ metrics }) SubscriptionQuotaText(SubscriptionQuotaTextKind::Metrics) TextRole(design_resources::TextRole::Caption)
                        ]
                        --
                        Node {
                            width: percent(100),
                            height: rem(space::S8),
                            border_radius: BorderRadius::all(rem(radius::XS)),
                            overflow: Overflow::clip(),
                        }
                        ThemeBackgroundColor({ Token::Border })
                        BorderFill
                        Children [
                            Node {
                                width: percent(progress_percent),
                                height: percent(100),
                                border_radius: BorderRadius::all(rem(radius::XS)),
                            }
                            ThemeBackgroundColor({ quota_progress_color_token(quota.grade) })
                            AccentFill
                            SubscriptionQuotaProgress
                        ]
                        --
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                        }
                        Children [
                            Text({ reset }) SubscriptionQuotaText(SubscriptionQuotaTextKind::Reset) TextRole(design_resources::TextRole::Caption)
                            --
                            Text({ status }) SubscriptionQuotaText(SubscriptionQuotaTextKind::Status) TextRole(design_resources::TextRole::Caption) TextColor({ status_color })
                        ]
                        --
                        @{ subscription_profile_table_scene(
                            profiles,
                            snapshot.revision,
                            language,
                        ) }
                    ]
        })],
        palette,
    )
}

fn subscription_profile_table_scene(
    profiles: &[ProfileSnapshot],
    revision: u64,
    language: &str,
) -> Box<dyn Scene> {
    Box::new(bsn! {
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: rem(space::S8),
        }
        OverviewSubscriptionTable {
            revision,
            locale: { language.to_owned() },
        }
        Children [
            @{ subscription_profile_table_contents_scene(profiles, language, Entity::PLACEHOLDER) }
        ]
    })
}

pub(crate) fn subscription_profile_table_contents_scene(
    profiles: &[ProfileSnapshot],
    language: &str,
    table: Entity,
) -> Box<dyn Scene> {
    let mut rows = Vec::with_capacity(profiles.len().max(1));
    for profile in profiles {
        rows.push(subscription_profile_row_scene(profile, language));
    }
    if rows.is_empty() {
        rows.push(Box::new(
            bsn! { LocalizedText::plain("profile_no_active") TextRole(design_resources::TextRole::Caption) },
        ));
    }
    Box::new(bsn! {
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: rem(space::S8),
        }
        OverviewSubscriptionTableBody { table }
        Children [
            LocalizedText::plain("nav_profiles") TextRole(design_resources::TextRole::Heading)
            --
            Node {
                width: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: rem(space::S4),
            }
            Children [
                { rows }
            ]
        ]
    })
}

fn subscription_profile_row_scene(profile: &ProfileSnapshot, language: &str) -> Box<dyn Scene> {
    let traffic = profile_metadata_projection::traffic(
        profile.upload_bytes,
        profile.download_bytes,
        profile.total_bytes,
    );
    let traffic_copy = profile_metadata_projection::traffic_caption(&traffic, &Lang(language));
    let status = profile_metadata_projection::active_status(profile.is_active, &Lang(language));
    let updated = profile_metadata_projection::updated(&profile.updated_at, &Lang(language));
    Box::new(bsn! {
        Node {
            width: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            flex_wrap: FlexWrap::Wrap,
            row_gap: rem(space::S4),
            padding: UiRect::vertical(rem(space::S4)),
        }
        Children [
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: rem(space::S2),
            }
            Children [
                Text({ profile.name.clone() }) TextRole(design_resources::TextRole::BodyStrong)
                --
                Text({ updated }) TextRole(design_resources::TextRole::Caption)
            ]
            --
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: rem(space::S2),
            }
            Children [
                Text({ traffic_copy }) TextRole(design_resources::TextRole::Caption)
                --
                Text({ status }) TextRole(design_resources::TextRole::Caption)
            ]
        ]
    })
}

pub(crate) fn quota_progress_color_token(grade: QuotaGrade) -> Token {
    match grade {
        QuotaGrade::Danger => Token::Danger,
        QuotaGrade::Warning => Token::Warning,
        _ => Token::Accent,
    }
}

pub(crate) fn quota_status_color(grade: QuotaGrade, palette: &UiPalette) -> Color {
    match grade {
        QuotaGrade::Danger => palette.danger,
        QuotaGrade::Warning => palette.warning,
        QuotaGrade::Observed => palette.accent,
        QuotaGrade::Unknown => palette.ink_dim,
    }
}

/// Explicit fixture adapter retained for deterministic demo/screenshot hosts.
#[cfg(any(feature = "capture-tools", test))]
pub fn active_exit_node_scene(palette: &UiPalette) -> impl Scene + use<> {
    active_exit_node_scene_with_snapshot(&ActiveExitSnapshot::demo_fixture(), palette)
}

/// Active exit node card with flag, protocol, latency and selected group.
/// Production callers pass the application-owned snapshot.
pub fn active_exit_node_scene_with_snapshot(
    snapshot: &ActiveExitSnapshot,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let mut a11y = accesskit::Node::new(accesskit::Role::Region);
    a11y.set_label(UiLocale::default().text("overview_active_exit_label"));
    let delay_color = if snapshot.delay_ms.is_some() {
        palette.success
    } else {
        palette.ink_dim
    };
    let flag = active_exit_text_value(snapshot, ActiveExitTextKind::Flag);
    let name = active_exit_text_value(snapshot, ActiveExitTextKind::Name);
    let protocol = active_exit_text_value(snapshot, ActiveExitTextKind::Protocol);
    let delay = active_exit_text_value(snapshot, ActiveExitTextKind::Delay);
    let group = active_exit_text_value(snapshot, ActiveExitTextKind::Group);
    let status = active_exit_text_value(snapshot, ActiveExitTextKind::Status);

    surface_scene(
        vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S8),
                    }
                    AccessibilityNode(a11y) LocalizedLabel::plain("overview_active_exit_label")
                    ActiveExitNodeCard
                    Children [
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                        }
                        Children [
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: rem(space::S8),
                            }
                            Children [
                                @{ icon_scene(IconId::Globe, 16.0, palette.accent) }
                                --
                                LocalizedText::plain("overview_active_exit_title") TextRole(design_resources::TextRole::Heading)
                            ]
                            --
                            Node {
                                padding: UiRect::axes(rem(space::S8), rem(space::S2)),
                                border_radius: BorderRadius::all(rem(radius::XS)),
                            }
                            ThemeBackgroundColor({ Token::AccentContainer })
                            AccentContainerFill
                            Children [
                                Text({ delay }) ActiveExitText(ActiveExitTextKind::Delay) TextRole(design_resources::TextRole::Caption) TextColor({ delay_color })
                            ]
                        ]
                        --
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            padding: UiRect::all(rem(space::S8)),
                            border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                        }
                        ThemeBackgroundColor({ Token::SurfaceElevated })
                        SurfaceElevatedFill
                        Children [
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: rem(space::S8),
                            }
                            Children [
                                Text({ flag }) ActiveExitText(ActiveExitTextKind::Flag) TextRole(design_resources::TextRole::BodyStrong)
                                --
                                Text({ name }) ActiveExitText(ActiveExitTextKind::Name) TextRole(design_resources::TextRole::BodyStrong)
                            ]
                            --
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: rem(space::S6),
                            }
                            Children [
                                Text({ protocol }) ActiveExitText(ActiveExitTextKind::Protocol) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                                --
                                Text({ group }) ActiveExitText(ActiveExitTextKind::Group) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                            ]
                        ]
                        --
                        Node {
                            width: percent(100),
                        }
                        Children [
                            Text({ status }) ActiveExitText(ActiveExitTextKind::Status) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                        ]
                    ]
        })],
        palette,
    )
}

/// Explicit fixture adapter retained for deterministic demo/screenshot hosts.
pub fn master_switches_scene(palette: &UiPalette) -> impl Scene + use<> {
    master_switches_scene_with_snapshot(
        &SystemToggleSnapshot::from_legacy(true, Some(false), 1),
        palette,
    )
}

/// Dual system proxy and TUN master switch cards projected from the shared
/// toggle snapshot. Their action buttons are wired by the Overview observer.
pub fn master_switches_scene_with_snapshot(
    snapshot: &SystemToggleSnapshot,
    palette: &UiPalette,
) -> impl Scene + use<> {
    bsn! {
            Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                column_gap: rem(space::S12),
                flex_wrap: FlexWrap::Wrap,
                row_gap: rem(space::S8),
            }
            Children [
                @{ single_master_card_scene("overview_system_proxy_label", "overview_system_proxy_description", IconId::Settings, SystemToggle::SystemProxy, snapshot, palette) }
                SystemProxyMasterCard
                --
                @{ single_master_card_scene("overview_tun_label", "overview_tun_description", IconId::Network, SystemToggle::Tun, snapshot, palette) }
                TunMasterCard
            ]
    }
}

fn single_master_card_scene(
    title: &'static str,
    desc: &'static str,
    icon: IconId,
    toggle: SystemToggle,
    snapshot: &SystemToggleSnapshot,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let state = snapshot.state(toggle);
    let enabled = state.is_enabled();
    let can_toggle = state.can_toggle();
    let status_text = master_switch_text_value(
        snapshot,
        toggle,
        OverviewMasterSwitchTextKind::Status,
        UiLocale::default().code(),
    );
    let action_text = master_switch_text_value(
        snapshot,
        toggle,
        OverviewMasterSwitchTextKind::Action,
        UiLocale::default().code(),
    );
    let status_color = master_switch_status_color(snapshot, toggle, palette);
    let dot_color = if enabled {
        palette.success
    } else {
        palette.border
    };

    surface_scene(
        vec![Box::new(bsn! {
                    Node {
                        flex_grow: 1.0,
                        flex_basis: rem(MASTER_CARD_BASIS_PX),
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S8),
                    }
                    Children [
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                        }
                        Children [
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: rem(space::S8),
                            }
                            Children [
                                @{ icon_scene(icon, 16.0, palette.accent) }
                                --
                                LocalizedText::plain(title) TextRole(design_resources::TextRole::BodyStrong)
                            ]
                            --
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: rem(space::S4),
                            }
                            Children [
                                Node {
                                    width: rem(space::S6),
                                    height: rem(space::S6),
                                    // A micro status dot: the XS rung is the
                                    // micro scale, and bevy clamps a corner
                                    // radius to half the box, so the 6px dot
                                    // stays a circle.
                                    border_radius: BorderRadius::all(rem(radius::XS)),
                                }
                                BackgroundColor({ dot_color })
                                --
                                Text({ status_text }) OverviewMasterSwitchText { toggle, kind: OverviewMasterSwitchTextKind::Status } TextRole(design_resources::TextRole::Caption) TextColor({ status_color })
                            ]
                        ]
                        --
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                        }
                        Children [
                            LocalizedText::plain(desc) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                            --
                            Node {
                                padding: UiRect::axes(rem(space::S8), rem(space::S2)),
                                border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                            }
                            OverviewMasterSwitchButton { toggle, enabled, can_toggle }
                            // An unobserved or pending control is visibly
                            // non-actionable: the shared button sync turns this
                            // into the SDK's `InteractionDisabled` and the
                            // accessibility row's disabled flag, so the card,
                            // the pointer and the screen reader state one truth.
                            ButtonDisabled({ !can_toggle })
                            // The shared switch grammar row rides the one
                            // actionable control: the sidebar used to mount a
                            // second pair of these switches (and own these two
                            // rows), so the dashboard's single mount is now the
                            // surface that publishes them.
                            AccessibilityNode({
                                switch_node(
                                    match toggle {
                                        SystemToggle::SystemProxy => {
                                            ShellA11yNode::SystemProxySwitch
                                        }
                                        SystemToggle::Tun => ShellA11yNode::TunSwitch,
                                    },
                                    enabled,
                                )
                                .0
                            })
                            Button
                            ThemeBackgroundColor({ Token::AccentContainer })
                            Children [
                                Text({ action_text }) OverviewMasterSwitchText { toggle, kind: OverviewMasterSwitchTextKind::Action } TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::Accent })
                            ]
                        ]
                    ]
        })],
        palette,
    )
}

/// Marker on the routing intent segmented controller card (BEVY-GAP-022).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoutingIntentSegmentCard;

/// Marker on shared intent segment pills in the Overview card.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct OverviewRoutingIntentSegmentPill(pub RoutingIntent);

impl Default for OverviewRoutingIntentSegmentPill {
    fn default() -> Self {
        Self(RoutingIntent::FollowRules)
    }
}

/// Marker on shared intent segment text in the Overview card.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct OverviewRoutingIntentText(pub RoutingIntent);

impl Default for OverviewRoutingIntentText {
    fn default() -> Self {
        Self(RoutingIntent::FollowRules)
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct OverviewRoutingIntentCaption;

/// Explicit fixture adapter retained for deterministic demo/screenshot hosts.
#[cfg(any(feature = "capture-tools", test))]
pub fn routing_intent_segmented_controller_scene(palette: &UiPalette) -> impl Scene + use<> {
    routing_intent_segmented_controller_scene_with_snapshot(
        &RoutingIntentSnapshot::demo_fixture(),
        palette,
    )
}

/// The shared routing intent controller card (DUAL-03-08).
pub fn routing_intent_segmented_controller_scene_with_snapshot(
    snapshot: &RoutingIntentSnapshot,
    palette: &UiPalette,
) -> impl Scene + use<> {
    // The card is the shell's only routing selector now that the sidebar
    // mounts navigation alone, so it publishes the shared grammar row instead
    // of an ad-hoc region labelled with a raw copy key.
    let header_a11y = semantic_node(ShellA11yNode::RoutingIntentSegment).0;

    surface_scene(
        vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S12),
                    }
                    AccessibilityNode(header_a11y)
                    RoutingIntentSegmentCard
                    LocalizedLabel::plain(ShellA11yNode::RoutingIntentSegment.label_key())
                    Children [
                        Node {
                            width: percent(100),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                        }
                        Children [
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: rem(space::S8),
                            }
                            Children [
                                @{ icon_scene(IconId::Settings, 16.0, palette.accent) }
                                --
                                LocalizedText::plain("routing_intent_title") TextRole(design_resources::TextRole::Heading)
                            ]
                            --
                            Node {
                                padding: UiRect::axes(rem(space::S8), rem(space::S2)),
                                border_radius: BorderRadius::all(rem(radius::XS)),
                            }
                            ThemeBackgroundColor({ Token::AccentContainer })
                            AccentContainerFill
                            Children [
                                Text({ String::new() }) OverviewRoutingIntentCaption TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::Accent })
                            ]
                        ]
                        --
                        Node {
                            width: percent(100),
                            display: Display::Grid,
                            grid_template_columns: vec![
                                RepeatedGridTrack::flex(1, 1.0),
                                RepeatedGridTrack::flex(1, 1.0),
                                RepeatedGridTrack::flex(1, 1.0),
                            ],
                            grid_template_rows: vec![RepeatedGridTrack::auto(1)],
                            column_gap: rem(space::S8),
                            row_gap: rem(space::S4),
                        }
                        Children [
                            @{ single_routing_intent_pill_scene(RoutingIntent::FollowRules, snapshot, palette) }
                            --
                            @{ single_routing_intent_pill_scene(RoutingIntent::RouteAllThroughProxy, snapshot, palette) }
                            --
                            @{ single_routing_intent_pill_scene(RoutingIntent::BypassProxy, snapshot, palette) }
                        ]
                    ]
        })],
        palette,
    )
}

fn single_routing_intent_pill_scene(
    intent: RoutingIntent,
    snapshot: &RoutingIntentSnapshot,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let is_current = snapshot.current.as_ref() == Some(&intent);
    let selectable = snapshot.is_intent_selectable(&intent);
    let bg = if is_current {
        palette.accent
    } else if selectable {
        palette.accent_container
    } else {
        palette.surface_elevated
    };
    let ink = if is_current {
        palette.on_accent
    } else if selectable {
        palette.accent
    } else {
        palette.ink_dim
    };
    let semantic = accesskit::Node::new(accesskit::Role::Button);
    let label_key = routing_intent_copy_key(&intent);

    bsn! {
            Node {
                width: percent(100),
                min_width: percent(0.0),
                overflow: Overflow::clip(),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(rem(space::S12), rem(space::S6)),
                border_radius: BorderRadius::all(rem(palette.control_radius_px)),
            }
            OverviewRoutingIntentSegmentPill({ intent.clone() }) LocalizedLabel::plain(label_key) AccessibilityNode(semantic)
            ButtonDisabled({ !selectable }) ControlVisual(is_current)
            Button
            BackgroundColor({ bg })
            Children [
                LocalizedText::plain(label_key) OverviewRoutingIntentText(intent) TextRole(design_resources::TextRole::Caption)
                TextLayout::no_wrap() TextColor({ ink })
            ]
    }
}
