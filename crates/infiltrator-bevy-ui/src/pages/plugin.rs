//! Product assembly owns page resources and observers; route entities carry no wiring hooks.
use crate::pages::app_routing::AppRoutingPagePlugin;
use crate::pages::command_outcome::CommandOutcomePlugin;
use crate::pages::connections::ConnectionsPagePlugin;
use crate::pages::dns::DnsPagePlugin;
use crate::pages::doctor::DoctorPagePlugin;
use crate::pages::logs::LogsPagePlugin;
use crate::pages::overview::OverviewPagePlugin;
use crate::pages::profiles::ProfilesPagePlugin;
use crate::pages::proxies::ProxiesPagePlugin;
use crate::pages::requests::RequestsPagePlugin;
use crate::pages::rules::RulesPagePlugin;
use crate::pages::settings::SettingsPagePlugin;
use crate::pages::sync::SyncPagePlugin;
use bevy::app::{App, Plugin};

#[path = "feedback.rs"]
pub mod feedback;

#[path = "chaos_console.rs"]
pub mod chaos_console;

#[path = "widget_sandbox.rs"]
pub mod widget_sandbox;

use super::acceptance_list;

#[derive(Default)]
pub struct PageBindingsPlugin;

impl Plugin for PageBindingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            CommandOutcomePlugin,
            OverviewPagePlugin,
            ProxiesPagePlugin,
            ProfilesPagePlugin,
            RulesPagePlugin,
            RequestsPagePlugin,
            ConnectionsPagePlugin,
            LogsPagePlugin,
            DnsPagePlugin,
            DoctorPagePlugin,
            AppRoutingPagePlugin,
            SyncPagePlugin,
            SettingsPagePlugin,
            feedback::FeedbackPlugin,
            chaos_console::ChaosConsolePlugin,
        ));
        app.add_plugins((
            widget_sandbox::WidgetSandboxPlugin,
            acceptance_list::AcceptanceListPlugin,
        ));
    }
}
