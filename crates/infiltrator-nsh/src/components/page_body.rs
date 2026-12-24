//! The page body: the box a page paints in, and the one place its height is
//! published.
//!
//! A list page is a frame, not a column of blocks: one card is the page, its
//! rows scroll inside that card, and the card reaches the bottom of the page
//! body. The frame only works when the card knows how tall the page body is,
//! so this module owns that number too: the shell measures the body it
//! mounted - the desktop layout has already taken its own title bar,
//! navigation strip and dock band off - and publishes the usable height
//! once. A page reads it and never measures the window for itself.
//!
//! The vocabulary is typed, not boolean: a card states its [`CardHeight`]
//! mode, and [`list_body`] is the only owner of a list's in-card scrolling.
//! `scripts/quality/nsh-list-page-guard.py` holds every list page to this
//! one owner.

use infiltrator_contract::responsive_viewport::PAGE_PADDING_PX;
use nsh_base::theme;
use nsh_core::prelude::*;

use crate::components::ui::page_padding;

/// How far two page-body measurements may differ and still be one fact.
///
/// A sub-point relayout is not a new height; publishing it would make every
/// reader re-run for a number nobody can see.
const HEIGHT_EPSILON_PX: f32 = 0.5;

/// How tall a card is.
///
/// One enum, two variants: a page cannot blend the two modes into a third
/// state of its own (no `bool` flag, no `Option`), and the shared card owner
/// reads the same mode for every page that asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardHeight {
    /// The card is exactly as tall as its own content.
    ///
    /// No NSH list page keeps a content frame today; the variant exists so a
    /// page states its height mode instead of passing a bool.
    #[allow(dead_code)]
    Content,
    /// The card is the page's frame: it fills the page body and its list
    /// scrolls inside it.
    PageBody,
}

/// The page body's usable height, in points, as the shell measured it.
///
/// One global per surface, published by [`page_body_frame`]'s layout listener
/// and read by the cards that ask for [`CardHeight::PageBody`]. A page never
/// writes it and never measures the window.
#[derive(Clone, Copy, Default, PartialEq)]
struct PageBodyHeight(f32);

/// The published page-body height.
fn published() -> Signal<PageBodyHeight> {
    global::<PageBodyHeight>()
}

/// The page body's usable height.
///
/// `auto` until the shell has laid the body out once: a page that asked
/// before the first layout gets no ceiling rather than a zero one, and
/// re-reads this after the publication. It never falls back to the window's
/// height, because the shell's chrome is not a page's to guess.
pub(crate) fn page_body_height() -> Length {
    let height = published().with(|height| height.0);
    if height.is_finite() && height > 0.0 {
        px(height).into()
    } else {
        auto()
    }
}

/// Publishes the usable height of one page-body frame.
///
/// The frame is the page body the shell laid out; its own gutter is this
/// module's padding, so the usable height is the frame minus both edges.
/// Only a positive, finite frame publishes: a collapsed or hidden body
/// (0 high) must not erase the height a visible one already stated.
fn publish_page_body_height(bounds: &Bounds<Points>) {
    let frame = bounds.size.height.0;
    if !frame.is_finite() || frame <= 0.0 {
        return;
    }
    let usable = (frame - f32::from(PAGE_PADDING_PX) * 2.0).max(0.0);
    let signal = published();
    if (signal.with_untracked(|height| height.0) - usable).abs() > HEIGHT_EPSILON_PX {
        signal.set(PageBodyHeight(usable));
    }
}

/// The page body: what every page paints in, and the one publisher of its
/// height.
///
/// It owns the page gutter (`PAGE_PADDING_PX`, the contract's one page inset)
/// so a page never repeats it, and it measures its own frame instead of any
/// page re-deriving the shell's chrome arithmetic.
pub(crate) fn page_body_frame() -> View {
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .p(page_padding())
        .on_layout(publish_page_body_height)
}

/// The frame of a list page: one card in the requested height mode.
///
/// In [`CardHeight::PageBody`] the frame grows into the page body's leftover
/// height and never past it: the published height is a ceiling, and the list
/// inside takes the rest. In [`CardHeight::Content`] it is exactly as tall as
/// its children, as every non-list card is.
pub(crate) fn list_card(height: CardHeight) -> View {
    let frame = view()
        .flex_col()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border);
    match height {
        CardHeight::Content => frame,
        CardHeight::PageBody => frame.flex_1().min_h(px(0.0)).max_h(page_body_height),
    }
}

/// The scrolling body of a list page: the one owner of the in-card scroll.
///
/// The rows scroll inside the card's frame instead of pushing the card past
/// the page, and a flex child of a scrolling frame only shrinks when its
/// minimum height is zero - without that it takes its content's height and
/// the card grows past the page body instead of the list scrolling in it.
pub(crate) fn list_body(test_id: &'static str) -> Scroll {
    scroll()
        .test_id(test_id)
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::Runtime;

    #[test]
    fn the_page_body_height_is_auto_until_the_shell_publishes_one() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        assert!(page_body_height() == auto());

        let signal = published();
        signal.set(PageBodyHeight(0.0));
        assert!(page_body_height() == auto(), "zero is no height");
        signal.set(PageBodyHeight(f32::NAN));
        assert!(page_body_height() == auto(), "a non-finite height is none");

        signal.set(PageBodyHeight(653.0));
        assert!(page_body_height() == Length::from(px(653.0)));
    }

    #[test]
    fn a_collapsed_frame_never_erases_a_measured_height() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let frame = |height: f32| -> Bounds<Points> {
            Bounds {
                origin: Point {
                    x: px(0.0),
                    y: px(0.0),
                },
                size: Size {
                    width: px(940.0),
                    height: px(height),
                },
            }
        };
        publish_page_body_height(&frame(685.0));
        let measured = f32::from(PAGE_PADDING_PX) * 2.0;
        let expected = Length::from(px(685.0 - measured));
        assert!(page_body_height() == expected);
        publish_page_body_height(&frame(0.0));
        publish_page_body_height(&frame(f32::NAN));
        assert!(
            page_body_height() == expected,
            "a hidden body must not erase the published one"
        );
    }

    #[test]
    fn a_card_states_its_height_mode_as_a_typed_choice() {
        assert_ne!(CardHeight::Content, CardHeight::PageBody);
        assert_eq!(CardHeight::PageBody, CardHeight::PageBody);
    }
}
