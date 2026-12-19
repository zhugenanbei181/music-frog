//! The Licenses page: the third-party notices and the font license,
//! verbatim from the shared assets owner every surface embeds.

use infiltrator_contract::design_resources::TextRole;
use infiltrator_shared::assets::{harmonyos_font_license_text, third_party_notices_text};
use nsh_base::{nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::components::ui;
use crate::store;

pub(crate) fn licenses() -> NavPage {
    let heading = store::tr("nav_licenses");
    nav_page().title(heading.clone()).child(
        scroll().test_id("licenses-viewport").flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p_4()
                .child(
                    ui::surface_card()
                        .child(
                            text(move || store::tr("settings_font_attribution_title"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            text(harmonyos_font_license_text())
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(
                    ui::surface_card()
                        .child(
                            text(move || store::tr("about_third_party_title"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            text(third_party_notices_text())
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(move || theme().muted_foreground),
                        ),
                ),
        ),
    )
}
