//! About, Disclaimer, Licenses and Tools hub page scenes for Bevy UI.

use crate::localized_widgets::localized_button_scene;
use crate::route::{PageRoot, Route, RouteChanged};
use bevy::a11y::AccessibilityNode;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::message::Message;
use bevy::ecs::observer::On;
use bevy::ecs::system::{Commands, Query};
use bevy::scene::{Scene, SceneList, bsn, bsn_list};
use bevy::ui::prelude::{
    AlignItems, FlexDirection, JustifyContent, Node, Overflow, UiRect, percent, px,
};
use bevy::ui::widget::Text;
use bevy::ui_widgets::{Activate, ScrollArea};
use infiltrator_bevy_widgets::button::ButtonVariant;
use infiltrator_bevy_widgets::icon::IconId;
use infiltrator_bevy_widgets::icon_tile::icon_tile_scene;
use infiltrator_bevy_widgets::localization::{LocalizedLabel, LocalizedText, UiLocale};
use infiltrator_bevy_widgets::palette::{UiPalette, rem};
use infiltrator_bevy_widgets::surface::surface_scene;
use infiltrator_bevy_widgets::text::TextRole;
use infiltrator_bevy_widgets::theme::space;
use infiltrator_contract::design_resources;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_presentation::tools_page_projection::{
    ToolsPageAvailability, ToolsPageModel, ToolsPageRow, ToolsPageTarget, ToolsSection,
    ToolsSectionKind,
};
use infiltrator_shared::assets::{
    disclaimer_text_zh, harmonyos_font_license_text, third_party_notices_text,
};

/// Max height for scrollable license text containers.
const LICENSE_BOX_MAX_HEIGHT_PX: f32 = 180.0;
/// Large header icon tile dimension in logical baseline pixels.
const PAGE_HEADER_ICON_TILE_PX: f32 = 36.0;
/// Tool item icon tile dimension in logical baseline pixels.
const TOOL_ITEM_ICON_TILE_PX: f32 = 24.0;

/// Root marker on the About page scene.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AboutPageRoot;

/// Root marker on the Disclaimer page scene.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisclaimerPageRoot;

/// Root marker on the Licenses page scene.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LicensesPageRoot;

/// Root marker on the Tools hub page scene.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolsPageRoot;

/// Test and scenario anchor for the typed section order.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolsSectionMarker(pub ToolsSectionKind);

/// The route intent emitted by an available Tools row.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolsRouteIntent(pub Route);

/// Typed target carried by one available Tools row.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolEntryButton(pub Route);

/// Marker for typed unavailable rows; a scene never mounts a control here.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolsUnavailableRow;

/// The About page: product version, architecture and license overview.
pub fn about_page(palette: &UiPalette) -> impl Scene + use<> {
    let mut header_a11y = accesskit::Node::new(accesskit::Role::Header);
    let label = LocalizedLabel::plain("nav_about");
    header_a11y.set_label(label.0.render(&UiLocale::default()));

    bsn! {
        Node {
            width: percent(100),
            min_width: px(0.0),
            max_width: percent(100),
            height: percent(100),
            min_height: px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: rem(space::S16),
            overflow: Overflow::scroll_y(),
            padding: UiRect::all(rem(space::S16)),
        }
        PageRoot(Route::About)
        AboutPageRoot
        ScrollArea
        Children [
            @{ about_header_scene(palette) }
            --
            @{ about_info_card_scene(palette) }
        ]
    }
}

fn about_header_scene(palette: &UiPalette) -> impl Scene + use<> {
    let mut header_a11y = accesskit::Node::new(accesskit::Role::Header);
    let label = LocalizedLabel::plain("nav_about");
    header_a11y.set_label(label.0.render(&UiLocale::default()));

    surface_scene(
        vec![Box::new(bsn! {
            Node {
                width: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: rem(space::S16),
            }
            AccessibilityNode(header_a11y) label
            Children [
                Node {
                    align_items: AlignItems::Center,
                    column_gap: rem(space::S12),
                }
                Children [
                    @{ icon_tile_scene(IconId::FileText, PAGE_HEADER_ICON_TILE_PX, palette) }
                    --
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S4),
                    }
                    Children [
                        LocalizedText::plain("nav_about") TextRole(design_resources::TextRole::Heading)
                        --
                        Text({ format!("{} v{}", SurfaceKind::BevyDesktop.product_name(), env!("CARGO_PKG_VERSION")) })
                            TextRole(design_resources::TextRole::Caption)
                    ]
                ]
            ]
        })],
        palette,
    )
}

fn about_info_card_scene(palette: &UiPalette) -> impl Scene + use<> {
    surface_scene(
        vec![Box::new(bsn! {
            Node {
                width: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: rem(space::S12),
            }
            Children [
                LocalizedText::plain("about_app_info") TextRole(design_resources::TextRole::Heading)
                --
                LocalizedText::plain("app_description") TextRole(design_resources::TextRole::Body)
                --
                LocalizedText::plain("about_brand_note") TextRole(design_resources::TextRole::Caption)
                --
                LocalizedText::plain("about_rem_architecture_notice") TextRole(design_resources::TextRole::Caption)
            ]
        })],
        palette,
    )
}

/// The Disclaimer page: legal terms and compliance requirements.
pub fn disclaimer_page(palette: &UiPalette) -> impl Scene + use<> {
    let mut header_a11y = accesskit::Node::new(accesskit::Role::Header);
    let label = LocalizedLabel::plain("nav_disclaimer");
    header_a11y.set_label(label.0.render(&UiLocale::default()));

    bsn! {
        Node {
            width: percent(100),
            min_width: px(0.0),
            max_width: percent(100),
            height: percent(100),
            min_height: px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: rem(space::S16),
            overflow: Overflow::scroll_y(),
            padding: UiRect::all(rem(space::S16)),
        }
        PageRoot(Route::Disclaimer)
        DisclaimerPageRoot
        ScrollArea
        Children [
            @{ surface_scene(
                vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        align_items: AlignItems::Center,
                        column_gap: rem(space::S12),
                    }
                    AccessibilityNode(header_a11y) label
                    Children [
                        @{ icon_tile_scene(IconId::Shield, PAGE_HEADER_ICON_TILE_PX, palette) }
                        --
                        LocalizedText::plain("nav_disclaimer") TextRole(design_resources::TextRole::Heading)
                    ]
                })],
                palette,
            ) }
            --
            @{ surface_scene(
                vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S12),
                    }
                    Children [
                        Text({ disclaimer_text_zh().to_owned() }) TextRole(design_resources::TextRole::Body)
                    ]
                })],
                palette,
            ) }
        ]
    }
}

/// The Licenses page: font attribution and third-party dependency notices.
pub fn licenses_page(palette: &UiPalette) -> impl Scene + use<> {
    let mut header_a11y = accesskit::Node::new(accesskit::Role::Header);
    let label = LocalizedLabel::plain("nav_licenses");
    header_a11y.set_label(label.0.render(&UiLocale::default()));

    bsn! {
        Node {
            width: percent(100),
            min_width: px(0.0),
            max_width: percent(100),
            height: percent(100),
            min_height: px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: rem(space::S16),
            overflow: Overflow::scroll_y(),
            padding: UiRect::all(rem(space::S16)),
        }
        PageRoot(Route::Licenses)
        LicensesPageRoot
        ScrollArea
        Children [
            @{ surface_scene(
                vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        align_items: AlignItems::Center,
                        column_gap: rem(space::S12),
                    }
                    AccessibilityNode(header_a11y) label
                    Children [
                        @{ icon_tile_scene(IconId::FileText, PAGE_HEADER_ICON_TILE_PX, palette) }
                        --
                        LocalizedText::plain("nav_licenses") TextRole(design_resources::TextRole::Heading)
                    ]
                })],
                palette,
            ) }
            --
            @{ surface_scene(
                vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S12),
                    }
                    Children [
                        LocalizedText::plain("settings_font_attribution_title") TextRole(design_resources::TextRole::Heading)
                        --
                        Node {
                            width: percent(100),
                            max_height: rem(LICENSE_BOX_MAX_HEIGHT_PX),
                            overflow: Overflow::scroll_y(),
                        }
                        Children [
                            Text({ harmonyos_font_license_text().to_owned() }) TextRole(design_resources::TextRole::Mono)
                        ]
                    ]
                })],
                palette,
            ) }
            --
            @{ surface_scene(
                vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: rem(space::S12),
                    }
                    Children [
                        LocalizedText::plain("about_third_party_title") TextRole(design_resources::TextRole::Heading)
                        --
                        Node {
                            width: percent(100),
                            max_height: rem(LICENSE_BOX_MAX_HEIGHT_PX),
                            overflow: Overflow::scroll_y(),
                        }
                        Children [
                            Text({ third_party_notices_text().to_owned() }) TextRole(design_resources::TextRole::Mono)
                        ]
                    ]
                })],
                palette,
            ) }
        ]
    }
}

pub(crate) fn tools_page_from_model(
    palette: &UiPalette,
    model: &ToolsPageModel,
) -> impl Scene + use<> {
    let mut header_a11y = accesskit::Node::new(accesskit::Role::Header);
    let label = LocalizedLabel::plain("nav_tools");
    header_a11y.set_label(label.0.render(&UiLocale::default()));
    bsn! {
        Node {
            width: percent(100),
            min_width: px(0.0),
            max_width: percent(100),
            height: percent(100),
            min_height: px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: rem(space::S16),
            overflow: Overflow::scroll_y(),
            padding: UiRect::all(rem(space::S16)),
        }
        PageRoot(Route::Tools)
        ToolsPageRoot
        ScrollArea
        Children [
            @{ surface_scene(
                vec![Box::new(bsn! {
                    Node {
                        width: percent(100),
                        align_items: AlignItems::Center,
                        column_gap: rem(space::S12),
                    }
                    AccessibilityNode(header_a11y) label
                    Children [
                        @{ icon_tile_scene(IconId::Settings, PAGE_HEADER_ICON_TILE_PX, palette) }
                        --
                        LocalizedText::plain("nav_tools") TextRole(design_resources::TextRole::Heading)
                    ]
                })],
                palette,
            ) }
            --
            { section_scenes(model, palette) }
        ]
    }
}

fn section_scenes(model: &ToolsPageModel, palette: &UiPalette) -> impl SceneList + use<> {
    let sections: Vec<Box<dyn Scene>> = model
        .sections()
        .iter()
        .map(|section| section_scene(section, palette))
        .collect();
    bsn_list! { { sections } }
}

fn section_scene(section: &ToolsSection, palette: &UiPalette) -> Box<dyn Scene> {
    let title_key = section.kind.title_key();
    let rows: Vec<Box<dyn Scene>> = section
        .rows
        .iter()
        .map(|row| tool_row_scene(row, palette))
        .collect();
    Box::new((
        surface_scene(
            vec![Box::new(bsn! {
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: rem(space::S8),
                }
                Children [
                    Text({ LocalizedText::plain(title_key).render(&UiLocale::default()) })
                        TextRole(design_resources::TextRole::Heading)
                    --
                    { rows }
                ]
            })],
            palette,
        ),
        bsn! { ToolsSectionMarker({ section.kind }) },
    ))
}

fn tool_row_scene(row: &ToolsPageRow, palette: &UiPalette) -> Box<dyn Scene> {
    match row.availability() {
        Some(ToolsPageAvailability::Available(target)) => {
            tool_item_scene(tool_route(target), row, palette)
        }
        Some(ToolsPageAvailability::Unavailable(reason_key)) => {
            unavailable_tool_scene(row.label_key(), reason_key)
        }
        None => Box::new(bsn! {}),
    }
}

fn tool_item_scene(route: Route, row: &ToolsPageRow, palette: &UiPalette) -> Box<dyn Scene> {
    let title_button: Box<dyn Scene> = Box::new((
        localized_button_scene(
            LocalizedText::plain(route.label_key()),
            ButtonVariant::Ghost,
            palette,
        ),
        bsn! { ToolEntryButton(route) },
    ));
    let mut details = vec![title_button];
    if let Some(key) = row.description_key() {
        details.push(Box::new(
            bsn! { LocalizedText::plain(key) TextRole(design_resources::TextRole::Caption) },
        ));
    }
    Box::new(bsn! {
        Node {
            width: percent(100),
            align_items: AlignItems::Center,
            column_gap: rem(space::S12),
            padding: UiRect::all(rem(space::S8)),
        }
        Children [
            @{ icon_tile_scene(route.icon(), TOOL_ITEM_ICON_TILE_PX, palette) }
            --
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: rem(space::S4),
            }
            Children [
                { details }
            ]
        ]
    })
}

fn unavailable_tool_scene(label_key: &'static str, reason_key: &'static str) -> Box<dyn Scene> {
    Box::new(bsn! {
        Node {
            width: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: rem(space::S12),
            padding: UiRect::all(rem(space::S8)),
        }
        ToolsUnavailableRow
        Children [
            LocalizedText::plain(label_key)
                TextRole(design_resources::TextRole::Body)
            --
            LocalizedText::plain(reason_key)
                TextRole(design_resources::TextRole::Caption)
        ]
    })
}

pub const fn tool_route(target: ToolsPageTarget) -> Route {
    match target {
        ToolsPageTarget::Connections => Route::Connections,
        ToolsPageTarget::Logs => Route::Logs,
        ToolsPageTarget::Dns => Route::Dns,
        ToolsPageTarget::Doctor => Route::Doctor,
        ToolsPageTarget::AppRouting => Route::AppRouting,
        ToolsPageTarget::Sync => Route::Sync,
        ToolsPageTarget::Settings => Route::Settings,
        ToolsPageTarget::About => Route::About,
        ToolsPageTarget::Disclaimer => Route::Disclaimer,
        ToolsPageTarget::Licenses => Route::Licenses,
    }
}

/// Route one capability-published Tools entry through the normal typed router.
pub fn on_tool_entry_activated(
    activate: On<Activate>,
    buttons: Query<&ToolEntryButton>,
    mut commands: Commands,
) {
    if let Ok(button) = buttons.get(activate.entity) {
        commands.write_message(ToolsRouteIntent(button.0));
        commands.trigger(RouteChanged(button.0));
    }
}
