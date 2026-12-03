//! The Overview page's public-IP probe card: address, location, ISP, provider
//! and the refresh affordance, projected from the shared probe snapshot.

use crate::command::{CommandSinkHandle, UiCommand};
use crate::pages::overview::{AccentContainerFill, SurfaceElevatedFill};
use crate::surface::LatestSurfaceSnapshot;
use bevy::a11y::AccessibilityNode;
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::observer::On;
use bevy::ecs::query::Has;
use bevy::ecs::system::{Query, Res};
use bevy::feathers::theme::ThemeBackgroundColor;
use bevy::feathers::theme::ThemeTextColor;
use bevy::scene::{Scene, bsn};
use bevy::ui::InteractionDisabled;
use bevy::ui::prelude::{
    AlignItems, BorderRadius, FlexDirection, JustifyContent, Node, UiRect, percent,
};
use bevy::ui::widget::Text;
use bevy::ui_widgets::{Activate, Button};
use infiltrator_bevy_widgets::button::ButtonDisabled;
use infiltrator_bevy_widgets::feathers_theme::Token;
use infiltrator_bevy_widgets::icon::{IconId, icon_scene};
use infiltrator_bevy_widgets::localization::{LocalizedLabel, LocalizedText, UiLocale};
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::palette::rem;
use infiltrator_bevy_widgets::surface::surface_scene;
use infiltrator_bevy_widgets::text::TextRole;
use infiltrator_bevy_widgets::theme::space;
use infiltrator_contract::design_resources;
use infiltrator_contract::ip_quality::{IpQualitySnapshot, IpQualityStatus};
use infiltrator_contract::public_ip::{PublicIpProbeSnapshot, PublicIpProbeStatus};

/// Public IP probe card (BEVY-GAP-023 / DUAL-03-11).
#[cfg(any(feature = "capture-tools", test))]
pub fn public_ip_probe_card_scene(palette: &UiPalette) -> impl Scene + use<> {
    public_ip_probe_card_scene_with_snapshots(
        &PublicIpProbeSnapshot::demo_fixture(),
        &IpQualitySnapshot::demo_fixture(),
        palette,
    )
}

/// Public IP probe card with real IP, location, ISP and refresh affordance.
pub fn public_ip_probe_card_scene_with_snapshot(
    snapshot: &PublicIpProbeSnapshot,
    palette: &UiPalette,
) -> impl Scene + use<> {
    public_ip_probe_card_scene_with_snapshots(snapshot, &IpQualitySnapshot::default(), palette)
}

/// Public IP probe card driven solely by the owner's public-IP and IP-quality
/// readbacks. The quality status decides the refresh affordance; the card
/// never keeps a quality cache or probes the network itself.
pub fn public_ip_probe_card_scene_with_snapshots(
    snapshot: &PublicIpProbeSnapshot,
    quality: &IpQualitySnapshot,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let mut a11y = accesskit::Node::new(accesskit::Role::Region);
    a11y.set_label(UiLocale::default().text("overview_public_ip_label"));
    let ip = public_ip_text_value(snapshot, PublicIpTextKind::Ip);
    let location = public_ip_text_value(snapshot, PublicIpTextKind::Location);
    let isp = public_ip_text_value(snapshot, PublicIpTextKind::Isp);
    let provider = public_ip_text_value(snapshot, PublicIpTextKind::Provider);
    let status = public_ip_text_value(snapshot, PublicIpTextKind::Status);
    let quality_status = ip_quality_text_value(quality);
    let quality_refresh = ip_quality_refresh_label(quality);
    let quality_reason = ip_quality_reason_label(quality);
    let quality_button_disabled = ip_quality_refresh_disabled(quality);

    surface_scene(
        vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S8),
                    }
                    AccessibilityNode(a11y) LocalizedLabel::plain("overview_public_ip_label")
                    PublicIpProbeCard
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
                                LocalizedText::plain("overview_public_ip_title") TextRole(design_resources::TextRole::Heading)
                            ]
                            --
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: rem(space::S8),
                            }
                            Children [
                                Node {
                                    padding: UiRect::axes(rem(space::S8), rem(space::S2)),
                                    border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                                }
                                ThemeBackgroundColor({ Token::SurfaceElevated })
                                SurfaceElevatedFill
                                Children [
                                    Text({ provider }) PublicIpText(PublicIpTextKind::Provider) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                                ]
                                --
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: rem(space::S4),
                                }
                                Children [
                                    Button
                                    PublicIpRefreshButton
                                    Node {
                                        padding: UiRect::axes(rem(space::S8), rem(space::S4)),
                                        border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                                        align_items: AlignItems::Center,
                                    }
                                    ThemeBackgroundColor({ Token::SurfaceElevated })
                                    SurfaceElevatedFill
                                    Children [
                                        @{ icon_scene(IconId::Globe, 12.0, palette.ink) }
                                    ]
                                    --
                                    Button
                                    ButtonDisabled({ quality_button_disabled })
                                    PublicIpQualityRefresh
                                    PublicIpQualityRefreshButton
                                    Node {
                                        padding: UiRect::axes(rem(space::S8), rem(space::S4)),
                                        border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                                        align_items: AlignItems::Center,
                                        column_gap: rem(space::S4),
                                    }
                                    ThemeBackgroundColor({ Token::SurfaceElevated })
                                    SurfaceElevatedFill
                                    Children [
                                        @{ icon_scene(IconId::Activity, 12.0, palette.ink) }
                                        --
                                        Text({ quality_refresh }) PublicIpQualityRefreshText(IpQualityRefreshTextKind::Action) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::Ink })
                                    ]
                                ]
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
                                flex_direction: FlexDirection::Column,
                                row_gap: rem(space::S2),
                            }
                            Children [
                                Text({ ip }) PublicIpText(PublicIpTextKind::Ip) TextRole(design_resources::TextRole::BodyStrong) ThemeTextColor({ Token::Ink })
                                --
                                Text({ quality_status }) PublicIpQualityText(IpQualityTextKind::Status) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                                --
                                Text({ quality_reason }) PublicIpQualityText(IpQualityTextKind::Reason) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                                --
                                Node {
                                    align_items: AlignItems::Center,
                                    column_gap: rem(space::S8),
                                }
                                Children [
                                    Text({ location }) PublicIpText(PublicIpTextKind::Location) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                                    --
                                    Text({ "·".to_owned() }) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                                    --
                                    Text({ isp }) PublicIpText(PublicIpTextKind::Isp) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::InkDim })
                                ]
                            ]
                            --
                            Node {
                                padding: UiRect::axes(rem(space::S8), rem(space::S2)),
                                border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                            }
                            ThemeBackgroundColor({ Token::AccentContainer })
                            AccentContainerFill
                            Children [
                                Text({ status }) PublicIpText(PublicIpTextKind::Status) TextRole(design_resources::TextRole::Caption) ThemeTextColor({ Token::Accent })
                            ]
                        ]
                    ]
        })],
        palette,
    )
}

/// Marker on the public IP and privacy probe card.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PublicIpProbeCard;

/// Marker on the public IP probe refresh button.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PublicIpRefreshButton;

/// Marker on the quality refresh action carried by the public IP card.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PublicIpQualityRefresh;

/// Marker on the card's native quality refresh button.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(Button, ButtonDisabled)]
pub struct PublicIpQualityRefreshButton;

/// Marker on the public IP card's mutable facts.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PublicIpText(pub PublicIpTextKind);

/// Marker on the card's mutable owner-authored quality facts.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PublicIpQualityText(pub IpQualityTextKind);

/// Marker on the card's mutable quality refresh copy.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PublicIpQualityRefreshText(pub IpQualityRefreshTextKind);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IpQualityTextKind {
    #[default]
    Status,
    Reason,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IpQualityRefreshTextKind {
    #[default]
    Action,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PublicIpTextKind {
    #[default]
    Ip,
    Location,
    Isp,
    Provider,
    Status,
}

pub(crate) fn public_ip_text_value(
    snapshot: &PublicIpProbeSnapshot,
    kind: PublicIpTextKind,
) -> String {
    match kind {
        PublicIpTextKind::Ip => snapshot.ip.clone().unwrap_or_else(|| "—".to_owned()),
        PublicIpTextKind::Location => {
            let country = snapshot.country_code.as_deref().unwrap_or("—");
            if let Some(city) = snapshot.city.as_deref() {
                format!("{country} · {city}")
            } else {
                country.to_owned()
            }
        }
        PublicIpTextKind::Isp => snapshot.isp.clone().unwrap_or_else(|| "—".to_owned()),
        PublicIpTextKind::Provider => snapshot
            .provider
            .as_deref()
            .unwrap_or("ipapi.is")
            .to_owned(),
        PublicIpTextKind::Status => match snapshot.status {
            PublicIpProbeStatus::Ready => "probe · ready".to_owned(),
            PublicIpProbeStatus::Probing => "probe · probing...".to_owned(),
            PublicIpProbeStatus::Empty => "probe · empty".to_owned(),
            PublicIpProbeStatus::Unknown => "probe · not requested".to_owned(),
            PublicIpProbeStatus::Unsupported => snapshot
                .failure
                .clone()
                .unwrap_or_else(|| "probe · unsupported".to_owned()),
            PublicIpProbeStatus::Failed => snapshot
                .failure
                .clone()
                .unwrap_or_else(|| "probe · failed".to_owned()),
        },
    }
}

pub(crate) fn on_overview_public_ip_refresh_activated(
    activate: On<Activate>,
    buttons: Query<&PublicIpRefreshButton>,
    handle: Option<Res<CommandSinkHandle>>,
) {
    let Some(handle) = handle else {
        return;
    };
    if buttons.get(activate.entity).is_err() {
        return;
    }
    handle.submit(UiCommand::RefreshPublicIpProbe);
}

pub(crate) fn on_ip_quality_refresh_activated(
    activate: On<Activate>,
    buttons: Query<(&PublicIpQualityRefreshButton, Has<InteractionDisabled>)>,
    latest: Res<LatestSurfaceSnapshot>,
    handle: Option<Res<CommandSinkHandle>>,
) {
    let Some(handle) = handle else {
        return;
    };
    let Ok((_, disabled)) = buttons.get(activate.entity) else {
        return;
    };
    if disabled {
        return;
    }
    let ip = if latest.0.public_ip.is_drawable() {
        latest.0.public_ip.ip.clone()
    } else {
        latest
            .0
            .ip_quality
            .record
            .as_ref()
            .filter(|record| !record.ip.trim().is_empty())
            .map(|record| record.ip.clone())
    };
    handle.submit(UiCommand::RefreshIpQuality { ip });
}

pub(crate) fn ip_quality_text_value(snapshot: &IpQualitySnapshot) -> String {
    let base = match &snapshot.status {
        IpQualityStatus::Unknown => "quality · not probed".to_owned(),
        IpQualityStatus::Probing => "quality · probing".to_owned(),
        IpQualityStatus::Ready => match &snapshot.record {
            Some(record) => format!(
                "quality · {} · {}",
                record.usage_type.label_en(),
                record.risk_level.label_en()
            ),
            None => "quality · ready".to_owned(),
        },
        IpQualityStatus::Cooldown => "quality · cooldown".to_owned(),
        IpQualityStatus::RateLimited => "quality · rate limited".to_owned(),
        IpQualityStatus::Failed(reason) => format!("quality · failed: {reason}"),
        IpQualityStatus::Unsupported => "quality · unsupported".to_owned(),
    };
    if !snapshot.is_cached {
        return base;
    }
    match snapshot.cache_age_seconds {
        Some(age) => format!("{base} · cached {age}s"),
        None => format!("{base} · cached"),
    }
}

pub(crate) fn ip_quality_refresh_label(snapshot: &IpQualitySnapshot) -> String {
    match &snapshot.status {
        IpQualityStatus::Probing => "probing...".to_owned(),
        IpQualityStatus::Unsupported => "unsupported".to_owned(),
        _ => "refresh quality".to_owned(),
    }
}

pub(crate) fn ip_quality_refresh_disabled(snapshot: &IpQualitySnapshot) -> bool {
    match &snapshot.status {
        IpQualityStatus::Probing | IpQualityStatus::Unsupported => true,
        IpQualityStatus::Unknown
        | IpQualityStatus::Ready
        | IpQualityStatus::Cooldown
        | IpQualityStatus::RateLimited
        | IpQualityStatus::Failed(_) => false,
    }
}

pub(crate) fn ip_quality_status_color(snapshot: &IpQualitySnapshot, palette: &UiPalette) -> Color {
    match &snapshot.status {
        IpQualityStatus::Ready => palette.success,
        IpQualityStatus::Failed(_) | IpQualityStatus::Unsupported => palette.danger,
        IpQualityStatus::Cooldown | IpQualityStatus::RateLimited => palette.warning,
        IpQualityStatus::Unknown | IpQualityStatus::Probing => palette.ink_dim,
    }
}

pub(crate) fn ip_quality_reason_label(snapshot: &IpQualitySnapshot) -> String {
    let reason = snapshot.failure.as_deref().unwrap_or("");
    if reason.trim().is_empty() {
        return String::new();
    }
    match &snapshot.status {
        IpQualityStatus::Unsupported => format!("unsupported: {reason}"),
        _ => reason.to_owned(),
    }
}
