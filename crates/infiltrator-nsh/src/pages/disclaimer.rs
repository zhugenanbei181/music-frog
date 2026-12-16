//! The Disclaimer page: the shared product disclaimer text in the
//! snapshot's language, from the one shared assets owner.

use infiltrator_shared::assets::disclaimer_text;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::nav;
use crate::route::Route;
use crate::store;

pub(crate) fn disclaimer() -> NavPage {
    let heading = store::tr("nav_disclaimer");
    let opener = element_ref();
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
                    text(move || store::tr("nav_disclaimer"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            scroll().test_id("disclaimer-viewport").flex_1().child(
                view()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .child(
                        text(move || disclaimer_text(&store::locale()))
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        button()
                            .test_id("disclaimer-open-about")
                            .element_ref(&opener)
                            .on_press(move || {
                                nav::push_from(Route::About, opener);
                            })
                            .px_3()
                            .py_1()
                            .rounded(move || theme().radius)
                            .bg(move || theme().sidebar_accent)
                            .child(
                                text(store::tr("nav_about")).text_color(move || theme().foreground),
                            ),
                    ),
            ),
        )
}
