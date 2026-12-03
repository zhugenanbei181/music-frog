//! Systems synchronizing navigation items, rail morphology, hover fill and
//! tooltips for the shell.

use crate::app::{
    BottomNavActive, BottomNavBar, BottomNavIconPill, BottomNavItem, RailNavTooltip,
    ShellLayoutState, SidebarExpandedOnly, SidebarExpansionToggle,
    SidebarExpansionToggleCollapsedGlyph, SidebarExpansionToggleExpandedGlyph, SidebarNavItem,
    SidebarNavStack,
};
use crate::host_capabilities::{HostPreferences, MotionPreference};
use crate::route::{ActiveRoute, Route};
use crate::shell_scene::nav::{
    NAV_CONTENT_LEADING_PX, NAV_ROW_GAP_PX, NAV_ROW_ICON_PX, NAV_TRAILING_PADDING_PX, NavHoverFill,
    NavIndicator,
};
use crate::surface::NavigationCapabilityMirror;
use bevy::color::Alpha;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::{With, Without};
use bevy::ecs::system::{Commands, Query, Res, SystemParam};
use bevy::feathers::theme::ThemeBackgroundColor;
use bevy::feathers::theme::{SurfaceLevel, UiTheme};
use bevy::picking::hover::PickingInteraction;
use bevy::time::Time;
use bevy::ui::prelude::{BackgroundColor, BorderColor, Display, JustifyContent, Node, UiRect, px};
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::{PrimaryWindow, Window};
use infiltrator_bevy_widgets::feathers_theme::Token;
use infiltrator_bevy_widgets::icon::{IconPlate, IconTint};

type NavItemsQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, &'static Children),
    (
        With<SidebarNavItem>,
        Without<SidebarExpandedOnly>,
        Without<IconPlate>,
    ),
>;
type GlyphsQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<IconPlate>,
        Without<SidebarNavItem>,
        Without<SidebarExpandedOnly>,
        Without<SidebarNavStack>,
    ),
>;
type StacksQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<SidebarNavStack>,
        Without<SidebarNavItem>,
        Without<IconPlate>,
        Without<SidebarExpandedOnly>,
    ),
>;
type ExpandedOnlyQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<SidebarExpandedOnly>,
        Without<SidebarNavItem>,
        Without<IconPlate>,
        Without<SidebarNavStack>,
    ),
>;
type ToggleQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<SidebarExpansionToggle>,
        Without<SidebarExpansionToggleExpandedGlyph>,
        Without<SidebarExpansionToggleCollapsedGlyph>,
    ),
>;
type ExpandedGlyphQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<SidebarExpansionToggleExpandedGlyph>,
        Without<SidebarExpansionToggle>,
        Without<SidebarExpansionToggleCollapsedGlyph>,
    ),
>;
type CollapsedGlyphQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<SidebarExpansionToggleCollapsedGlyph>,
        Without<SidebarExpansionToggle>,
        Without<SidebarExpansionToggleExpandedGlyph>,
    ),
>;
use infiltrator_bevy_widgets::motion::lerp_color;
use infiltrator_bevy_widgets::nav::NavActive;
use infiltrator_bevy_widgets::palette::{UiPalette, rem};
use infiltrator_bevy_widgets::popover::Rect;
use infiltrator_bevy_widgets::text::TextRole;
use infiltrator_bevy_widgets::theme::space;
use infiltrator_bevy_widgets::tooltip::{TooltipPosition, compute_tooltip_rect};
use infiltrator_contract::design_resources;
use infiltrator_contract::navigation_capability::NavigationMode;
use infiltrator_contract::responsive_viewport::SidebarForm;
use infiltrator_contract::shell_navigation::SURFACE_LOCAL_REQUESTS;
use infiltrator_contract::shell_sidebar_preference::SidebarExpansionPreference;
use infiltrator_presentation::navigation_density::{
    labelled_navigation_row_height, rail_navigation_density,
};

/// The gap between a route row and the tooltip that names it.
const TOOLTIP_GAP_PX: f32 = space::S8;

/// Flip the sidebar row markers from the active route.
///
/// Only the bits are set here. The row's fill, ink and label weight are the
/// widget layer's [`infiltrator_bevy_widgets::nav::sync_nav_visuals`], which
/// reads the same [`NavActive`] bit: this system used to paint them too, and
/// two writers of one selected row is exactly how the rail kept repainting a
/// solid accent capsule over the reference's quiet wash.
///
/// The comparison is on the *destination*, not the raw route: the registry
/// folds DNS, Doctor, App Routing, Sync, Tools, About, Disclaimer and
/// Licenses under Settings, so those pages must still light the Settings row.
/// A surface that compared routes would leave the rail silent on a folded
/// page and would need its own fold table to avoid that.
pub fn sync_sidebar_nav_active(
    active_route: Option<Res<ActiveRoute>>,
    capability: Option<Res<NavigationCapabilityMirror>>,
    mut items: Query<(&SidebarNavItem, &mut NavActive)>,
) {
    let current = active_route
        .as_ref()
        .and_then(|r| r.0)
        .unwrap_or(Route::Overview);
    let fallback_target = navigation_target_id(current);
    let active_target = capability
        .as_ref()
        .and_then(|mirror| mirror.active_destination())
        .unwrap_or(fallback_target);
    for (item, mut active_marker) in &mut items {
        let is_active = navigation_target_id(item.0) == active_target;
        if active_marker.0 != is_active {
            active_marker.0 = is_active;
        }
    }
}

/// Hide capability-gated desktop rows using the owner readback.
pub fn sync_sidebar_nav_visibility(
    capability: Option<Res<NavigationCapabilityMirror>>,
    mut items: Query<(&SidebarNavItem, &mut Node)>,
) {
    for (item, mut node) in &mut items {
        let visible = capability
            .as_ref()
            .map(|mirror| mirror.allows(NavigationMode::Desktop, navigation_target_id(item.0)))
            .unwrap_or(true);
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// Show the current row's indicator bar and hide every other row's.
///
/// Every row mounts one indicator so the stack's geometry is identical
/// whichever destination is active; only its display follows the same
/// [`NavActive`] bit the fill and ink are read from.
pub fn sync_nav_indicator(
    items: Query<(&NavActive, &Children), With<SidebarNavItem>>,
    mut indicators: Query<&mut Node, With<NavIndicator>>,
) {
    for (active, children) in &items {
        let display = if active.0 {
            Display::Flex
        } else {
            Display::None
        };
        for child in children.iter() {
            if let Ok(mut node) = indicators.get_mut(*child)
                && node.display != display
            {
                node.display = display;
            }
        }
    }
}

/// The queries `sync_bottom_nav_visuals` walks: the bar's items, each
/// item's icon seat, the icons inside the seats and the labels beside them.
/// Bundled so the system keeps a small typed parameter list (BEVY-ECS-009).
#[derive(SystemParam)]
pub struct BottomNavVisualParams<'w, 's> {
    items: Query<
        'w,
        's,
        (
            &'static BottomNavItem,
            &'static mut BottomNavActive,
            &'static mut Node,
            &'static Children,
        ),
    >,
    icon_seats: Query<
        'w,
        's,
        (&'static Children, Option<&'static ThemeBackgroundColor>),
        With<BottomNavIconPill>,
    >,
    icons: Query<'w, 's, &'static mut IconTint>,
    labels: Query<'w, 's, Option<&'static mut TextRole>>,
}

/// Repaint bottom navigation bar and sync active states with ActiveRoute.
pub fn sync_bottom_nav_visuals(
    palette: Res<UiPalette>,
    theme: Res<UiTheme>,
    active_route: Option<Res<ActiveRoute>>,
    capability: Option<Res<NavigationCapabilityMirror>>,
    mut commands: Commands,
    mut bars: Query<(Entity, &mut BorderColor, Option<&ThemeBackgroundColor>), With<BottomNavBar>>,
    nav: BottomNavVisualParams,
) {
    let BottomNavVisualParams {
        mut items,
        icon_seats,
        mut icons,
        mut labels,
    } = nav;
    let edge = palette.border;
    for (entity, mut border, fill) in &mut bars {
        if fill
            .map(|b| b.0 != Token::Sidebar.theme_token())
            .unwrap_or(true)
        {
            commands
                .entity(entity)
                .insert(ThemeBackgroundColor(Token::Sidebar.theme_token()));
        }
        if border.top != edge {
            border.top = edge;
        }
    }

    let current = active_route
        .as_ref()
        .and_then(|r| r.0)
        .unwrap_or(Route::Overview);
    let fallback_target = navigation_target_id(current);
    let active_target = capability
        .as_ref()
        .and_then(|mirror| mirror.active_destination())
        .unwrap_or(fallback_target);
    for (item, mut active_marker, mut node, children) in &mut items {
        let visible = capability
            .as_ref()
            .map(|mirror| mirror.allows(NavigationMode::Mobile, navigation_target_id(item.0)))
            .unwrap_or(true);
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        // One rule for both nav surfaces: the dock's four destinations are
        // already unfolded, so this reads the same and states the same fact.
        let is_active = navigation_target_id(item.0) == active_target;
        if active_marker.0 != is_active {
            active_marker.0 = is_active;
        }
        for child in children.iter() {
            // The icon lives inside its seat: the seat wears the shared
            // selection wash while the route is active and stays bare
            // otherwise, so the bar reads like the reference's M3 nav.
            if let Ok((seat_children, seat_fill)) = icon_seats.get(*child) {
                if is_active {
                    let fill = Token::SelectionFill.theme_token();
                    let needs_fill = seat_fill.map(|bg| bg.0 != fill).unwrap_or(true);
                    if needs_fill {
                        commands.entity(*child).insert(ThemeBackgroundColor(fill));
                    }
                } else if seat_fill.is_some() {
                    commands.entity(*child).remove::<ThemeBackgroundColor>();
                }
                for grandchild in seat_children.iter() {
                    if let Ok(mut tint) = icons.get_mut(*grandchild) {
                        let target_token = if is_active {
                            Token::Accent
                        } else {
                            Token::InkDim
                        };
                        let target_ink =
                            theme.context_color(&target_token.theme_token(), SurfaceLevel::Base);
                        if tint.0 != target_ink {
                            tint.0 = target_ink;
                        }
                    }
                }
            } else if let Some(mut role) = labels.get_mut(*child).ok().flatten() {
                // The label follows the same verdict: the active route's
                // label reads strong, the rest stay caption-weight.
                let target_role = if is_active {
                    design_resources::TextRole::BodyStrong
                } else {
                    design_resources::TextRole::Caption
                };
                if role.0 != target_role {
                    role.0 = target_role;
                }
            }
        }
    }
}

fn navigation_target_id(route: Route) -> &'static str {
    match route {
        Route::Requests => SURFACE_LOCAL_REQUESTS,
        _ => route.destination_page().id(),
    }
}

/// Synchronize internal sidebar element morphology between 64px Rail and Standard/Wide modes.
pub fn sync_sidebar_rail_morphology(
    layout: Res<ShellLayoutState>,
    mut nav_items: NavItemsQuery,
    mut glyphs: GlyphsQuery,
    mut stacks: StacksQuery,
    mut expanded_only: ExpandedOnlyQuery,
) {
    let is_rail = layout.navigation.form() == SidebarForm::Rail;
    let visible_rows = nav_items
        .iter()
        .filter(|(node, _)| node.display != Display::None)
        .count();
    let density = rail_navigation_density(visible_rows);
    let row_height = if is_rail {
        density.row_height_px
    } else {
        labelled_navigation_row_height(visible_rows)
    };
    let row_gap = if is_rail {
        density.row_gap_px
    } else {
        NAV_ROW_GAP_PX
    };
    let icon = if is_rail {
        density.icon_px
    } else {
        NAV_ROW_ICON_PX
    };

    let nav_justify = if is_rail {
        JustifyContent::Center
    } else {
        JustifyContent::FlexStart
    };
    // An icon-only rail centres its glyph in the column and gives away no
    // leading; a labelled column indents its content by the reference's
    // leading and pads the trailing side by one item padding.
    let nav_padding = if is_rail {
        UiRect::ZERO
    } else {
        UiRect::new(
            rem(NAV_CONTENT_LEADING_PX),
            rem(NAV_TRAILING_PADDING_PX),
            px(0.0),
            px(0.0),
        )
    };
    for (mut node, children) in &mut nav_items {
        if node.justify_content != nav_justify {
            node.justify_content = nav_justify;
        }
        if node.padding != nav_padding {
            node.padding = nav_padding;
        }
        let target_height = rem(row_height);
        if node.min_height != target_height {
            node.min_height = target_height;
        }
        for child in children.iter() {
            if let Ok(mut glyph) = glyphs.get_mut(*child) {
                let target_icon = rem(icon);
                if glyph.width != target_icon {
                    glyph.width = target_icon;
                }
                if glyph.height != target_icon {
                    glyph.height = target_icon;
                }
            }
        }
    }
    if let Ok(mut stack) = stacks.single_mut() {
        let target_gap = rem(row_gap);
        if stack.row_gap != target_gap {
            stack.row_gap = target_gap;
        }
    }

    let card_display = if is_rail {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut expanded_only {
        if node.display != card_display {
            node.display = card_display;
        }
    }
}

/// Show the toggle only where the contract's variant offers it, and paint the
/// chevron that names the next transition of the user-owned preference.
pub fn sync_sidebar_expansion_toggle(
    layout: Res<ShellLayoutState>,
    mut toggles: ToggleQuery,
    mut expanded: ExpandedGlyphQuery,
    mut collapsed: CollapsedGlyphQuery,
) {
    let toggle_display = if layout.toggle_available() {
        Display::Flex
    } else {
        Display::None
    };
    let is_rail = layout.navigation.form() == SidebarForm::Rail;
    let toggle_padding = if is_rail {
        UiRect::ZERO
    } else {
        UiRect::new(
            rem(NAV_CONTENT_LEADING_PX),
            rem(NAV_TRAILING_PADDING_PX),
            px(0.0),
            px(0.0),
        )
    };
    let toggle_justify = if is_rail {
        JustifyContent::Center
    } else {
        JustifyContent::FlexStart
    };
    let (expanded_display, collapsed_display) = match layout.sidebar_expansion {
        SidebarExpansionPreference::Expanded => (Display::Flex, Display::None),
        SidebarExpansionPreference::Collapsed => (Display::None, Display::Flex),
    };
    for mut node in &mut toggles {
        if node.display != toggle_display {
            node.display = toggle_display;
        }
        if node.padding != toggle_padding {
            node.padding = toggle_padding;
        }
        if node.justify_content != toggle_justify {
            node.justify_content = toggle_justify;
        }
    }
    for mut node in &mut expanded {
        if node.display != expanded_display {
            node.display = expanded_display;
        }
    }
    for mut node in &mut collapsed {
        if node.display != collapsed_display {
            node.display = collapsed_display;
        }
    }
}

/// Ease the hover fill of the idle route rows in and out.
///
/// The pointer's position is the official binary fact; the spring is the
/// eased value that follows it. The host's reduce-motion preference turns the
/// ease into an instant state change — the fill still appears, it simply does
/// not travel.
pub fn sync_nav_hover_fill(
    time: Res<Time>,
    preferences: Res<HostPreferences>,
    palette: Res<UiPalette>,
    items: Query<(Option<&PickingInteraction>, &NavActive, &Children), With<SidebarNavItem>>,
    mut fills: Query<(&mut NavHoverFill, &mut BackgroundColor), With<NavHoverFill>>,
) {
    let reduced = preferences.effective_motion() == MotionPreference::Reduced;
    let delta = time.delta_secs();
    let rest = palette.hover_bg.with_alpha(0.0);
    for (interaction, active, children) in &items {
        let hovered = !active.0 && matches!(interaction, Some(PickingInteraction::Hovered));
        let target = if hovered { 1.0 } else { 0.0 };
        for child in children.iter() {
            if let Ok((mut fill, mut background)) = fills.get_mut(*child) {
                if reduced {
                    fill.0.value = target;
                    fill.0.velocity = 0.0;
                } else {
                    fill.0.target = target;
                }
                let progress = fill.0.step(delta).clamp(0.0, 1.0);
                if fill.0.is_settled(0.01) {
                    fill.0.value = target;
                    fill.0.velocity = 0.0;
                }
                let color = lerp_color(rest, palette.hover_bg, progress);
                if background.0 != color {
                    background.0 = color;
                }
            }
        }
    }
}

/// Display the floating tooltip bubble next to a rail icon when hovered.
///
/// The bubble's placement is the shared tooltip owner's: the row's measured
/// box is the anchor, the owner clamps the bubble to the viewport, and the
/// shell only expresses the owner's answer in the row's own coordinates.
pub fn sync_rail_nav_tooltips(
    layout: Res<ShellLayoutState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    items: Query<
        (
            Option<&PickingInteraction>,
            &ComputedNode,
            &UiGlobalTransform,
            &Children,
        ),
        With<SidebarNavItem>,
    >,
    mut tooltips: Query<(&RailNavTooltip, &mut Node, Option<&ComputedNode>), With<RailNavTooltip>>,
) {
    let is_rail = layout.navigation.form() == SidebarForm::Rail;
    let viewport = windows.iter().next().map(|window| Rect {
        x: 0.0,
        y: 0.0,
        w: window.width(),
        h: window.height(),
    });
    for (interaction, computed, transform, children) in &items {
        let hovered = is_rail && matches!(interaction, Some(PickingInteraction::Hovered));
        let size = computed.size();
        let origin = transform.affine().translation - size / 2.0;
        let target = Rect {
            x: origin.x,
            y: origin.y,
            w: size.x,
            h: size.y,
        };
        for child in children.iter() {
            if let Ok((_marker, mut node, bubble)) = tooltips.get_mut(*child) {
                let display = if hovered {
                    Display::Flex
                } else {
                    Display::None
                };
                if node.display != display {
                    node.display = display;
                }
                if !hovered {
                    continue;
                }
                let (Some(viewport), Some(bubble)) = (viewport, bubble) else {
                    continue;
                };
                let bubble_size = bubble.size();
                let placed = compute_tooltip_rect(
                    target,
                    (bubble_size.x, bubble_size.y),
                    viewport,
                    TooltipPosition::Right,
                    TOOLTIP_GAP_PX,
                );
                let left = rem(placed.x - origin.x);
                let top = rem(placed.y - origin.y);
                if node.left != left {
                    node.left = left;
                }
                if node.top != top {
                    node.top = top;
                }
            }
        }
    }
}
