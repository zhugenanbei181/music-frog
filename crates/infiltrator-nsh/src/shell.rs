//! The page stack stays mounted when the window crosses a breakpoint.
//! Only the chrome changes; drafts and the native back stack survive.
use infiltrator_contract::responsive_viewport::{SidebarForm, ViewportTier};
use infiltrator_contract::shared_copy::SharedCopyKey;
use infiltrator_contract::shell_sidebar_preference::{
    SidebarExpansionCapability, SidebarExpansionPreference, resolve_sidebar_expansion,
};
use infiltrator_contract::theme_palette::ResolvedThemePalette;
use nsh_base::{Theme, button, nav_stack, theme};
use nsh_core::prelude::*;

use crate::components::sidebar::{dock, sidebar};
use crate::pages::overview::overview;
use crate::{nav, pages, store};

#[path = "shell_navigation_bar.rs"]
mod navigation_bar;
#[path = "shell_navigation_preview.rs"]
mod navigation_preview;

pub(crate) fn shell() -> impl IntoElement {
    let palette = computed(|| store::read(|s| s.map(|s| s.theme_readback.clone())));
    effect(move || {
        if let Some(resolved) = palette.get() {
            set_tokens(tokens_for(&resolved));
            set_color_scheme(if resolved.skin.is_dark() {
                Appearance::Dark
            } else {
                Appearance::Light
            });
        }
    });
    let form = computed(navigation_form);
    let toggle_available = computed(sidebar_toggle_available);
    let workspace = element_ref();
    let preview = signal(false);
    let search_opener = element_ref();
    navigation_preview::bind_shortcut(preview);
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        on_key("alt+left", move |_| nav::go_back(workspace));
    }
    view()
        .flex_col()
        .flex_1()
        .child(when(|| store::notice_line().is_some(), notice).otherwise(view))
        .child(
            when(is_desktop, move || {
                navigation_bar::desktop_title_bar(form, preview, search_opener)
            })
            .otherwise(view),
        )
        .child(
            view()
                .flex_row()
                .flex_1()
                .child(dynamic(move || sidebar(form.get(), toggle_available.get())))
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .focusable(true)
                        .element_ref(&workspace)
                        .label(|| store::tr(nav::current().page_label_key()))
                        .test_id("shell-workspace")
                        .child(navigation_bar::bar(form, workspace, preview, search_opener))
                        .child(nav_stack().flex_1().child(overview()).child(each(
                            nav::screens,
                            |screen: &nav::Screen| screen.id,
                            move |screen, _| {
                                let screen = screen.get_untracked();
                                pages::page(screen.route)
                                    .key(screen.id.to_string())
                                    .on_dismiss(move || nav::dismiss_native(screen.id, workspace))
                            },
                        ))),
                ),
        )
        .child(when(move || !form.get().has_column(), dock).otherwise(view))
        .child(
            when(
                move || preview.get(),
                move || navigation_preview::preview(preview, search_opener),
            )
            .otherwise(view),
        )
}

fn notice() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .bg(|| theme().card)
        .child(
            text(|| store::notice_line().unwrap_or_default())
                .flex_1()
                .text_color(|| theme().destructive),
        )
        .child(button().on_press(store::clear_notice).px_3().py_2().child(
            text(|| store::tr(SharedCopyKey::CommonClose.key())).text_color(|| theme().foreground),
        ))
}

pub(crate) fn navigation_form() -> SidebarForm {
    let preference = store::read(|s| s?.pages.settings.data.as_ref().map(|d| d.sidebar_expansion))
        .unwrap_or_default();
    form_for(
        window().width.0,
        cfg!(any(target_os = "android", target_os = "ios")),
        preference,
    )
}

/// Whether the shell offers its collapse/expand affordance at this width.
///
/// The exported variant table decides: a viewport whose capability form
/// labels its rows can expand or collapse, one that does not cannot. The
/// sidebar asks this instead of guessing from the form it happens to paint,
/// because a collapsed preference paints a rail while the capability is
/// still a labelled column.
pub(crate) fn sidebar_toggle_available() -> bool {
    let touch = cfg!(any(target_os = "android", target_os = "ios"));
    SidebarExpansionCapability::from_form(
        ViewportTier::from_width(window().width.0).shell_navigation(touch),
    )
    .can_expand()
}

/// The navigation form a width, a touch surface and the owner's preference
/// resolve to.
///
/// The capture host asks the same question the shell asks, so the geometry a
/// captured frame publishes is the geometry the shell mounted rather than a
/// second resolution of the same rule.
pub(crate) fn form_for(
    width: f32,
    touch: bool,
    preference: SidebarExpansionPreference,
) -> SidebarForm {
    let capability = SidebarExpansionCapability::from_form(
        ViewportTier::from_width(width).shell_navigation(touch),
    );
    resolve_sidebar_expansion(preference, capability).form()
}

fn tokens_for(resolved: &ResolvedThemePalette) -> Tokens {
    let mut tokens = Theme::default().into_tokens();
    let c = resolved.palette.core;
    for (key, value) in [
        ("background", c.canvas),
        ("foreground", c.ink),
        ("card", c.card),
        ("card-foreground", c.ink),
        ("popover", c.card),
        ("popover-foreground", c.ink),
        ("muted", c.control_bg),
        ("muted-foreground", c.ink_dim),
        ("primary", c.accent),
        ("primary-foreground", c.on_accent),
        ("secondary", c.control_bg),
        ("secondary-foreground", c.ink),
        ("accent", c.control_bg),
        ("accent-foreground", c.ink),
        ("border", c.card_border),
        ("input", c.card_border),
        ("sidebar", c.sidebar),
        ("sidebar-foreground", c.ink),
        ("sidebar-primary", c.accent),
        ("sidebar-primary-foreground", c.on_accent),
        ("sidebar-accent", c.control_bg),
        ("sidebar-accent-foreground", c.ink),
        ("sidebar-border", c.card_border),
        ("sidebar-ring", resolved.palette.interaction.focus_ring),
        ("chart-1", c.accent),
        ("chart-2", c.success),
        ("chart-3", c.warning),
        ("chart-4", c.danger),
        ("chart-5", c.ink_dim),
        ("ring", resolved.palette.interaction.focus_ring),
        ("destructive", c.danger),
    ] {
        tokens.set_color(
            key,
            Rgba {
                r: value.r,
                g: value.g,
                b: value.b,
                a: value.a,
            }
            .into(),
        );
    }
    tokens.set_number("radius", 10.0);
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_follows_width_touch_and_owner_preference() {
        use SidebarExpansionPreference::{Collapsed, Expanded};
        assert_eq!(form_for(390., true, Expanded), SidebarForm::BottomNav);
        assert_eq!(form_for(740., false, Expanded), SidebarForm::Rail);
        assert!(form_for(1024., false, Expanded).shows_labels());
        assert_eq!(form_for(1420., false, Collapsed), SidebarForm::Rail);
    }
}
