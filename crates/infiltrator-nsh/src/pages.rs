//! One file per page of the stack.

pub(crate) mod about;
pub(crate) mod app_routing;
pub(crate) mod connections;
pub(crate) mod disclaimer;
pub(crate) mod dns;
pub(crate) mod doctor;
pub(crate) mod editor;
pub(crate) mod licenses;
pub(crate) mod logs;
pub(crate) mod overview;
pub(crate) mod probe_settings;
pub(crate) mod profiles;
pub(crate) mod protocol_studio;
pub(crate) mod proxies;
pub(crate) mod proxies_protocol;
pub(crate) mod rules;
pub(crate) mod runtime;
pub(crate) mod settings;
pub(crate) mod sync;
pub(crate) mod tools;
pub(crate) mod traffic;
mod workspace_status;

use nsh_core::element::NavPage;

use crate::route::Route;

/// The page a route mounts. Every route renders its own page over
/// the host snapshot's facts; an unobserved snapshot renders the
/// honest unobserved wording on each page.
pub(crate) fn page(route: Route) -> NavPage {
    match route {
        Route::Overview => overview::overview(),
        Route::Connections => connections::connections(),
        Route::AppRouting => app_routing::app_routing(),
        Route::Dns => dns::dns(),
        Route::Editor => editor::editor(),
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
    }
}
