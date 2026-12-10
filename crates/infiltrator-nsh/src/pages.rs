//! One file per page of the stack.

pub(crate) mod about;
pub(crate) mod app_routing;
pub(crate) mod connections;
pub(crate) mod disclaimer;
pub(crate) mod dns;
pub(crate) mod doctor;
pub(crate) mod licenses;
pub(crate) mod logs;
pub(crate) mod overview;
pub(crate) mod profiles;
pub(crate) mod proxies;
pub(crate) mod rules;
pub(crate) mod runtime;
pub(crate) mod settings;
pub(crate) mod sync;
pub(crate) mod tools;
pub(crate) mod traffic;

use nsh_base::{nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::route::Route;
use crate::store;

/// The page a route mounts. Only Overview renders owner facts today;
/// every other route mounts an explicit not-yet-migrated page that says
/// so on screen instead of borrowing another page's facts.
pub(crate) fn page(route: Route) -> NavPage {
    match route {
        Route::Overview => overview::overview(),
        Route::Connections => connections::connections(),
        Route::AppRouting => app_routing::app_routing(),
        Route::Dns => dns::dns(),
        Route::Doctor => doctor::doctor(),
        Route::Logs => logs::logs(),
        Route::Profiles => profiles::profiles(),
        Route::Rules => rules::rules(),
        Route::Runtime => runtime::runtime(),
        Route::Settings => settings::settings(),
        Route::Tools => tools::tools(),
        Route::About => about::about(),
        Route::Disclaimer => disclaimer::disclaimer(),
        Route::Licenses => licenses::licenses(),
        Route::Sync => sync::sync(),
        Route::Traffic => traffic::traffic(),
        Route::Proxies => proxies::proxies(),
        route => not_yet_migrated(route),
    }
}

fn not_yet_migrated(route: Route) -> NavPage {
    let label_key = route.navigation_target().label_key();
    nav_page()
        .title(store::tr(label_key))
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr(label_key))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            view().flex_1().gap_4().p_4().child(
                text(move || store::tr("surface_page_not_yet_migrated"))
                    .text_color(move || theme().muted_foreground),
            ),
        )
}
