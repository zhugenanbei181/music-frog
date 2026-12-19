//! The About page: product identity and version from the build, plus
//! links into the Disclaimer, Licenses and Tools folded pages.

use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::nav;
use crate::route::Route;
use crate::store;

pub(crate) fn about() -> NavPage {
    let heading = store::tr("nav_about");
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_about"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            scroll().test_id("about-viewport").flex_1().child(
                view().flex_col().gap_3().p_4().child(
                    view()
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded(move || theme().radius)
                        .bg(move || theme().card)
                        .border_1()
                        .border_color(move || theme().border)
                        .child(
                            text(version_line(&store::locale()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            text(move || store::tr("app_description"))
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(
                            text(move || store::tr("about_brand_note"))
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(link_button("nav_disclaimer", Route::Disclaimer))
                                .child(link_button("nav_licenses", Route::Licenses))
                                .child(link_button("nav_tools", Route::Tools)),
                        ),
                ),
            ),
        )
}

fn link_button(label_key: &'static str, route: Route) -> impl IntoElement {
    let opener = element_ref();
    button()
        .test_id(&format!("about-link-{label_key}"))
        .element_ref(&opener)
        .on_press(move || {
            nav::push_from(route, opener);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(store::tr(label_key)).text_color(move || theme().foreground))
}

/// The product version label plus the workspace version — the single
/// version source every surface reads.
fn version_line(locale: &str) -> String {
    format!(
        "{} v{}",
        Lang(locale).text("about_version_label"),
        env!("CARGO_PKG_VERSION")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_line_names_the_workspace_version() {
        let line = version_line("en-US");
        assert!(line.contains(env!("CARGO_PKG_VERSION")), "{line}");
        assert!(line.contains(" v"), "{line}");
        let _ = Route::Disclaimer;
    }
}
