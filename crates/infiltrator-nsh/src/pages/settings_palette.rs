//! Palette draft and save/cancel controls over the owner's revision.
use super::dispatch_intent;
use crate::components::field::styled_input;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::palette_preference::{
    PaletteStylePreference, SavePalettePreferenceCommand, SeedColorSource,
    UpdatePalettePreferenceDraftCommand,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::palette_preference_projection::project_palette_preference;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// The draft text of a seed source: empty for follow-theme, the
/// six-digit hex value for a custom seed.
pub(super) fn seed_text(source: SeedColorSource) -> String {
    match source {
        SeedColorSource::FollowTheme => String::new(),
        SeedColorSource::Custom { rgb } => format!("{rgb:06X}"),
    }
}

/// Parse draft seed text: empty is follow-theme, up to six hex
/// digits (optional `#`) is a custom seed. Anything else, or a
/// value the shared validation rejects, builds no source.
pub(super) fn parse_seed(text: &str) -> Option<SeedColorSource> {
    let digits = text.trim().trim_start_matches('#');
    if digits.is_empty() {
        return Some(SeedColorSource::FollowTheme);
    }
    if digits.len() > 6 {
        return None;
    }
    let rgb = u32::from_str_radix(digits, 16).ok()?;
    let source = SeedColorSource::Custom { rgb };
    source.validate().ok().map(|()| source)
}

/// The typed draft-update intent for the current draft fields,
/// fenced to the snapshot's saved revision.
pub(super) fn draft_intent(
    snapshot: &SurfaceSnapshot,
    seed_text: &str,
    style: PaletteStylePreference,
) -> Option<CommandIntent> {
    let seed = parse_seed(seed_text)?;
    Some(CommandIntent::UpdatePalettePreferenceDraft {
        command: UpdatePalettePreferenceDraftCommand {
            revision: snapshot.palette_preference.revision,
            seed,
            style,
        },
    })
}

/// The typed save intent, only while the owner publishes an
/// unsaved draft to persist.
pub(super) fn save_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    if !snapshot.palette_preference.has_unsaved_draft {
        return None;
    }
    Some(CommandIntent::SavePalettePreference {
        command: SavePalettePreferenceCommand {
            revision: snapshot.palette_preference.revision,
        },
    })
}

/// The palette editor: the saved seed readback, the style choices
/// from the shared projection, the seed draft field, and save /
/// cancel for the owner's draft. Style and seed edits write the
/// whole draft back revision-fenced, like the other surfaces.
pub(super) fn palette_editor(
    draft_style: Signal<PaletteStylePreference>,
    draft_seed: Signal<String>,
) -> impl IntoElement {
    let mut styles = view().flex_row().flex_wrap().gap_2();
    for option in PaletteStylePreference::ALL {
        let label = option.label_zh().to_owned();
        styles = styles.child(
            button()
                .selected(move || draft_style.get() == option)
                .on_press(move || {
                    draft_style.set(option);
                    let snapshot = store::snapshot();
                    let Some(intent) = snapshot
                        .as_ref()
                        .and_then(|s| draft_intent(s, &draft_seed.get(), option))
                    else {
                        return;
                    };
                    dispatch_intent(intent);
                })
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(label).text_color(move || theme().foreground)),
        );
    }
    view()
        .flex_col()
        .gap_2()
        .child(
            text(move || {
                store::snapshot().map_or_else(String::new, |snapshot| {
                    project_palette_preference(&snapshot.palette_preference).seed_label
                })
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(styles)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    styled_input()
                        .value(move || draft_seed.get())
                        .on_change(move |text: &str| draft_seed.set(text.to_owned()))
                        .placeholder(move || {
                            store::snapshot().map_or_else(String::new, |snapshot| {
                                project_palette_preference(&snapshot.palette_preference).seed_label
                            })
                        })
                        .px_3()
                        .py_2(),
                )
                .child(
                    button()
                        .on_press(move || {
                            let snapshot = store::snapshot();
                            let Some(intent) = snapshot.as_ref().and_then(|s| {
                                draft_intent(s, &draft_seed.get(), draft_style.get())
                            }) else {
                                return;
                            };
                            dispatch_intent(intent);
                        })
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("palette_seed_apply"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(
            when(
                move || store::snapshot().is_some_and(|s| s.palette_preference.has_unsaved_draft),
                move || {
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            button()
                                .on_press(move || {
                                    let snapshot = store::snapshot();
                                    let Some(intent) = snapshot.as_ref().and_then(save_intent)
                                    else {
                                        return;
                                    };
                                    dispatch_intent(intent);
                                })
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text(move || store::tr("palette_save_action"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            button()
                                .on_press(move || {
                                    dispatch_intent(CommandIntent::CancelPalettePreferenceDraft);
                                    if let Some(snapshot) = store::snapshot() {
                                        let saved = snapshot.palette_preference;
                                        draft_style.set(saved.style);
                                        draft_seed.set(seed_text(saved.seed));
                                    }
                                })
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .child(
                                    text(move || store::tr("palette_cancel_action"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                },
            )
            .otherwise(view),
        )
}
