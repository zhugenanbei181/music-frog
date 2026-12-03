//! Sync-conflict key-level merge panel on the Sync page: shows the computed
//! local-vs-remote top-level diff and lets the user adopt remote / keep local
//! per key, then commit the merged document through the apply transaction.

use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::types::options::{SyncDiffKeyKind, SyncDiffState};
use crate::view::component_card::card;
use crate::view::component_forms::{style_accent, style_ghost};
use crate::view::components::{BadgeKind, badge, segmented_control};
use crate::view::scrollbar::auto_hide_scrollable;
use crate::view::theme;
use crate::view::theme::tokens;
use crate::view_root::interaction_regions::InteractionRegion;
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_presentation::profiles_page_model::ProfilesOperation;
use infiltrator_shared::locales::{Lang, Localizer};

fn kind_badge(lang: &Lang<'_>, kind: SyncDiffKeyKind) -> Element<'static, Message> {
    let badge_kind = match kind {
        SyncDiffKeyKind::Added => BadgeKind::Success,
        SyncDiffKeyKind::Removed => BadgeKind::Danger,
        SyncDiffKeyKind::Modified => BadgeKind::Warning,
    };
    badge(lang.tr(kind.label_key()).into_owned(), badge_kind)
}

fn mono_value<'a>(label: String, value: &'a str) -> Element<'a, Message> {
    column![
        theme::role_body_text(label).style(|t: &Theme| text::Style {
            color: Some(tokens(t).text_tertiary),
        }),
        theme::role_body_text(value.to_string()).style(|t: &Theme| text::Style {
            color: Some(tokens(t).text_secondary),
        }),
    ]
    .spacing(1)
    .into()
}

fn key_row<'a>(
    lang: &Lang<'a>,
    diff: &'a SyncDiffState,
    key: String,
    kind: SyncDiffKeyKind,
    measured: bool,
) -> Element<'a, Message> {
    let take_remote = diff.picks.get(&key).copied().unwrap_or(false);
    let labels = vec![
        lang.tr("sync_diff_keep_local").to_string(),
        lang.tr("sync_diff_take_remote").to_string(),
    ];
    let key_for_closure = key.clone();
    let picker = segmented_control(&labels, if take_remote { 1 } else { 0 }, move |index| {
        Message::PickSyncDiffKey(key_for_closure.clone(), index == 1)
    });

    let mut body = column![
        row![
            theme::role_body_text(key.clone()),
            Space::new().width(theme::SP_SM),
            kind_badge(lang, kind),
        ]
        .align_y(Alignment::Center)
    ]
    .spacing(theme::SP_XS);

    if kind == SyncDiffKeyKind::Modified
        && let Some((_, local, remote)) = diff
            .bundle
            .modified
            .iter()
            .find(|(name, _, _)| name == &key)
    {
        body = body.push(row![
            mono_value(lang.tr("sync_diff_local").to_string(), local),
            Space::new().width(theme::SP_MD),
            mono_value(lang.tr("sync_diff_remote").to_string(), remote),
        ]);
    }
    let row = column![body, picker].spacing(theme::SP_SM);
    // The first conflict key is the control the merge session resolves, so the
    // capture measures that row and not the whole panel.
    if measured {
        container(row)
            .id(InteractionRegion::SyncConflictMerge.id())
            .into()
    } else {
        row.into()
    }
}

/// The active merge session panel, rendered in place of the simple
/// adopt/keep conflict rows while `profile.sync_diff` is set.
pub fn diff_panel(state: &AppState) -> Option<Element<'_, Message>> {
    let diff = state.profile.sync_diff.as_ref()?;
    let lang = Lang(&state.shell.lang);
    let total = diff.bundle.all_keys().len();
    let adopted = diff.picks.values().filter(|pick| **pick).count();

    let mut rows = column![].spacing(theme::SP_MD);
    for (index, (key, kind)) in diff.bundle.key_entries().into_iter().enumerate() {
        rows = rows.push(key_row(&lang, diff, key, kind, index == 0));
    }

    let mut actions = row![
        button(theme::role_body_text(format!(
            "{}（{adopted}/{total} {}）",
            lang.tr("sync_diff_save"),
            lang.tr("sync_diff_keys_remote")
        )),)
        .padding([7, 14])
        .style(style_accent)
        .on_press_maybe(
            (!state
                .profile
                .operation_running(ProfilesOperation::ApplySyncDiff))
            .then_some(Message::ApplySyncDiffMerge),
        ),
        Space::new().width(theme::SP_SM),
        button(theme::role_body_text(
            lang.tr("sync_diff_all_local").to_string()
        ))
        .padding([7, 10])
        .style(style_ghost)
        .on_press(Message::SetSyncDiffPicks(false)),
        Space::new().width(theme::SP_SM),
        button(theme::role_body_text(
            lang.tr("sync_diff_all_remote").to_string()
        ))
        .padding([7, 10])
        .style(style_ghost)
        .on_press(Message::SetSyncDiffPicks(true)),
        Space::new().width(Length::Fill),
        button(theme::role_body_text(
            lang.tr("sync_diff_close").to_string()
        ))
        .padding([7, 10])
        .style(style_ghost)
        .on_press(Message::CloseSyncDiff),
    ]
    .align_y(Alignment::Center);

    if state
        .profile
        .operation_running(ProfilesOperation::LoadSyncDiff)
    {
        actions = row![theme::role_body_text(
            lang.tr("sync_diff_computing").to_string()
        )];
    }

    Some(
        container(card(
            Some(format!(
                "{}：{}",
                lang.tr("sync_diff_title"),
                diff.bundle.profile
            )),
            column![
                theme::role_body_text(lang.tr("sync_diff_desc").to_string()).style(|t: &Theme| {
                    text::Style {
                        color: Some(tokens(t).text_secondary),
                    }
                }),
                auto_hide_scrollable(rows)
                    .height(Length::Shrink)
                    .width(Length::Fill),
                actions,
            ]
            .spacing(theme::SP_MD),
        ))
        .width(Length::Fill)
        .into(),
    )
}
