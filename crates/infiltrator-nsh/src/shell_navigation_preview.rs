//! Search the desktop shell's local page destinations. The shared catalogue
//! supplies names and matching, but no owner command handler enters this view.

use crate::components::ui;
use crate::route::Route;
use crate::{nav, store};
use infiltrator_contract::command_catalogue::{CommandCatalogue, CommandTarget, ShellPage};
use infiltrator_contract::shared_copy::SharedCopyKey;
use infiltrator_contract::shortcuts::ShortcutAction;
use infiltrator_presentation::command_palette_projection::filtered_indices;
use infiltrator_shared::fuzzy_search::pinyin_fuzzy_match;
use infiltrator_shared::locales::{Lang, Localizer};
use nsh_base::{button, dialog, input, theme};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

pub(super) fn bind_shortcut(open: Signal<bool>) {
    if !is_desktop() {
        return;
    }
    let shortcut = ShortcutAction::OpenCommandPalette.default_binding();
    // The shared Ctrl slot is Command on Apple platforms. NSH's mod
    // notation selects that primary modifier without taking Alt/Shift.
    let keystroke = shortcut
        .chord
        .display_string(false)
        .replacen("Ctrl+", "mod+", 1);
    on_key_with(
        &keystroke,
        KeyOptions {
            // Auto would allow Ctrl+K while an input edits, since it is
            // not in NSH's editing-command list. Leave all text and IME
            // keys to that control instead.
            when: When::NotEditing,
            ..Default::default()
        },
        move |_| open.set(true),
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PageRow {
    id: String,
    page: ShellPage,
}

fn pages(catalogue: &CommandCatalogue, query: &str, locale: &str) -> Vec<PageRow> {
    let catalog = Lang(locale);
    filtered_indices(
        catalogue,
        query,
        &|key| catalog.tr(key).into_owned(),
        &pinyin_fuzzy_match,
    )
    .into_iter()
    .filter_map(|index| {
        let entry = catalogue.entry(index)?;
        // Routing, profile changes, maintenance, and settings mutations
        // are not destinations. Never list or dispatch them from here.
        let CommandTarget::Navigate(page) = &entry.target else {
            return None;
        };
        Some(PageRow {
            id: entry.id.clone(),
            page: *page,
        })
    })
    .collect()
}

pub(super) fn preview(open: Signal<bool>, opener: ElementRef) -> impl IntoElement {
    let query = signal(String::new());
    let catalogue = CommandCatalogue::new();
    let rows = computed(move || query.with(|query| pages(&catalogue, query, &store::locale())));
    let close = move || open.set(false);

    dialog()
        .test_id("shell-navigation-preview")
        .label(|| store::tr("nav_preview_title"))
        .animation(ModalAnimation::None)
        .close_on_escape(true)
        .close_on_backdrop_press(false)
        .close_on_swipe(false)
        .on_cancel(close)
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .p_4()
                .bg(move || ui::modal_scrim())
                .child(
                    view()
                        .w_full()
                        .max_w(px(500.0))
                        .h(|| px((window().height.0 - 32.0).clamp(1.0, 396.0)))
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded(|| theme().radius)
                        .bg(|| theme().card)
                        .child(
                            text(|| store::tr("nav_preview_title"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(|| theme().card_foreground),
                        )
                        .child(
                            input()
                                .test_id("shell-navigation-query")
                                .auto_focus(true)
                                .label(|| store::tr("nav_preview_search"))
                                .placeholder(|| store::tr("nav_preview_search"))
                                .value(move || query.get())
                                .on_change(move |text: &str| query.set(text.to_owned()))
                                .submit_behavior(SubmitBehavior::Submit)
                                .style_with(|style| {
                                    style.placeholder_color(|| theme().card_foreground)
                                })
                                .bg(|| theme().card)
                                .text_color(|| theme().card_foreground)
                                .border_1()
                                .border_color(|| theme().muted_foreground)
                                .rounded(|| theme().radius)
                                .px_3()
                                .py_2()
                                .focus_visible(|style| {
                                    style.ring(px(2.0)).ring_color(|| theme().card_foreground)
                                }),
                        )
                        .child(
                            scroll().flex_1().child(
                                view()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        when(
                                            move || rows.with(Vec::is_empty),
                                            || {
                                                text(|| store::tr("nav_preview_empty"))
                                                    .test_id("shell-navigation-empty")
                                                    .text_color(|| theme().card_foreground)
                                            },
                                        )
                                        .otherwise(view),
                                    )
                                    .child(each(
                                        move || rows.get(),
                                        |row: &PageRow| row.page,
                                        move |row, _| {
                                            result(row.get_untracked(), rows, open, opener)
                                        },
                                    )),
                            ),
                        )
                        .child(
                            view().flex_row().justify_end().child(
                                button()
                                    .test_id("shell-navigation-close")
                                    .on_press(close)
                                    .px_3()
                                    .py_2()
                                    .rounded(|| theme().radius)
                                    .bg(|| theme().sidebar_accent)
                                    .child(
                                        text(|| store::tr(SharedCopyKey::CommonClose.key()))
                                            .text_color(|| theme().foreground),
                                    ),
                            ),
                        ),
                ),
        )
}

/// Only a typed page can reach the shell's existing local Back stack.
/// Confirm the row is still in the results and dismiss this palette before
/// opening its destination, so Back returns to the original page and opener.
fn result(
    row: PageRow,
    rows: Memo<Vec<PageRow>>,
    open: Signal<bool>,
    opener: ElementRef,
) -> impl IntoElement {
    let page = row.page;
    button()
        .test_id(&format!("shell-navigation-result-{}", row.id))
        .on_press(move || {
            if open.get_untracked()
                && rows.with_untracked(|rows| rows.iter().any(|r| r.page == page))
            {
                open.set(false);
                nav::push_from(Route::from_shell_page(page), opener);
            }
        })
        .flex_row()
        .justify_start()
        .px_2()
        .py_1()
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .hover(|style| style.bg(|| theme().sidebar_accent))
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().card_foreground)
        })
        .child(text(move || store::tr(page.title_key())).text_color(|| theme().card_foreground))
}
