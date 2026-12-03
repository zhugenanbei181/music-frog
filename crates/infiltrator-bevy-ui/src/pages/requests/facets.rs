//! The five contracted facet filter rows for the Requests page.
//!
//! Every option chip is built from `RequestTrackerSnapshot::facet_options()`
//! and carries the contract's typed identity. Clicking a chip only toggles a
//! `RequestFacetSelection`; matching stays in `RequestHistoryFilter`.

use super::actions::on_selection_activate;
use super::view::{
    FacetLabel, RequestFacetChoice, RequestFacetKind, RequestSelectionControl,
    RequestSelectionLabel, RequestSelectionVisual, RequestsViewState, facet_options_for,
};
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::Children;
use bevy::feathers::theme::{ThemeBackgroundColor, ThemeTextColor};
use bevy::scene::{Scene, bsn, on};
use bevy::ui::prelude::{
    AlignItems, BorderRadius, FlexDirection, FlexWrap, JustifyContent, Node, UiRect, percent,
};
use bevy::ui::widget::Text;
use bevy::ui_widgets::Button;
use infiltrator_bevy_widgets::feathers_theme::Token;
use infiltrator_bevy_widgets::localization::LocalizedText;
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::palette::rem;
use infiltrator_bevy_widgets::text::TextRole;
use infiltrator_bevy_widgets::theme::space;
use infiltrator_contract::design_resources;
use infiltrator_contract::request_tracker::RequestTrackerSnapshot;

/// Marker on the option-chip container of one facet row.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestFacetChips(pub RequestFacetKind);

/// The full facet bar: one row per upstream facet, each offering its
/// contract-published options plus the `全部` clear chip.
pub fn facet_filter_bar(
    snapshot: &RequestTrackerSnapshot,
    view: &RequestsViewState,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let options = snapshot.facet_options();
    let rows: Vec<Box<dyn Scene>> = RequestFacetKind::ALL
        .into_iter()
        .map(|kind| {
            Box::new(facet_row_scene(
                kind,
                &facet_options_for(kind, &options),
                view,
                palette,
            )) as Box<dyn Scene>
        })
        .collect();

    bsn! {
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: rem(space::S4),
            padding: UiRect::all(rem(space::S8)),
            border_radius: BorderRadius::all(rem(palette.control_radius_px)),
        }
        ThemeBackgroundColor({ Token::SurfaceElevated })
        Children [
            { rows }
        ]
    }
}

fn facet_row_scene(
    kind: RequestFacetKind,
    options: &[RequestFacetChoice],
    view: &RequestsViewState,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let mut chips = vec![facet_chip_scene(
        RequestSelectionControl::Clear(kind),
        FacetLabel::Key("logs_level_all"),
        view.facet_is_empty(kind),
        palette,
    )];
    chips.extend(options.iter().map(|choice| {
        let selected = view.facet_selected(choice);
        Box::new(facet_chip_scene(
            RequestSelectionControl::Facet(choice.clone()),
            FacetLabel::Plain(choice.label()),
            selected,
            palette,
        )) as Box<dyn Scene>
    }));

    bsn! {
        Node {
            width: percent(100),
            align_items: AlignItems::Center,
            column_gap: rem(space::S8),
            row_gap: rem(space::S4),
            flex_wrap: FlexWrap::Wrap,
        }
        Children [
            @{ facet_kind_label_scene(kind) }
            --
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                flex_wrap: FlexWrap::Wrap,
                column_gap: rem(space::S4),
                row_gap: rem(space::S4),
            }
            RequestFacetChips(kind)
            Children [
                { chips }
            ]
        ]
    }
}

fn facet_kind_label_scene(kind: RequestFacetKind) -> Box<dyn Scene> {
    match kind.label() {
        FacetLabel::Key(key) => Box::new(bsn! {
            LocalizedText::plain(key)
            TextRole(design_resources::TextRole::Caption)
            ThemeTextColor({ Token::InkDim })
        }),
        FacetLabel::Plain(text) => Box::new(bsn! {
            Text({ text })
            TextRole(design_resources::TextRole::Caption)
            ThemeTextColor({ Token::InkDim })
        }),
    }
}

fn facet_chip_scene(
    control: RequestSelectionControl,
    label: FacetLabel,
    selected: bool,
    palette: &UiPalette,
) -> Box<dyn Scene> {
    let fill = if selected {
        Token::AccentContainer
    } else {
        Token::SurfaceElevated
    };
    let ink = if selected {
        Token::Accent
    } else {
        Token::InkDim
    };
    let label_scene: Box<dyn Scene> = match label {
        FacetLabel::Key(key) => Box::new(bsn! {
            LocalizedText::plain(key)
            TextRole(design_resources::TextRole::Caption)
            ThemeTextColor({ ink })
            RequestSelectionLabel({ control.clone() })
        }),
        FacetLabel::Plain(text) => Box::new(bsn! {
            Text({ text })
            TextRole(design_resources::TextRole::Caption)
            ThemeTextColor({ ink })
            RequestSelectionLabel({ control.clone() })
        }),
    };

    Box::new(bsn! {
        Node {
            min_height: rem(palette.control_height_px * 0.8),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding: UiRect::horizontal(rem(space::S12)),
            border_radius: BorderRadius::MAX,
        }
        ThemeBackgroundColor({ fill })
        Button
        RequestSelectionVisual({ control })
        on(on_selection_activate)
        Children [
            @{ label_scene }
        ]
    })
}
