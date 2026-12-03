//! Profile-card refresh and catalog-order intents.
//! test-intent: behavior

use super::reordered_profile_ids;
use crate::state::AppState;
use crate::state::profiles::{ProfileCardRefreshPhase, ProfileShareDialogState};
use crate::test_mounts::command_harness::{
    RecordingHandler, attach_product_application_with_accepted_owner_snapshot,
    recording_application,
};
use crate::types::message::bus::Message;
use crate::types::message::profile_page_intent::{ProfileMoveDirection, ProfilePageIntent};
use futures_util::StreamExt;
use iced::Task;
use iced_runtime::Action;
use iced_runtime::task::into_stream;
use infiltrator_contract::command::CommandIntent;
use infiltrator_domain::profiles::ProfileInfo;
use lurker_core_contract::error::{ErrorCode, Failure};
use std::sync::Arc;
use tokio::runtime::Builder;

fn profile(name: &str, active: bool, subscription: bool) -> ProfileInfo {
    ProfileInfo {
        name: name.to_string(),
        active,
        path: format!("/profiles/{name}.yaml"),
        subscription_url: subscription.then(|| format!("https://example.com/{name}")),
        ..Default::default()
    }
}

fn product_state() -> (AppState, Arc<RecordingHandler>) {
    let (application, handler) = recording_application();
    let (mut state, _) = AppState::new();
    attach_product_application_with_accepted_owner_snapshot(&mut state, application);
    (state, handler)
}

fn terminal(task: Task<Message>) -> Message {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime")
        .block_on(async {
            let mut stream = into_stream(task).expect("profile page intent task");
            let Some(Action::Output(message)) = stream.next().await else {
                panic!("profile page intent must deliver one terminal message");
            };
            assert!(stream.next().await.is_none());
            message
        })
}

#[test]
fn share_qr_close_is_a_typed_transition_back_to_closed() {
    let (mut state, _) = product_state();
    state.profile.share_qr =
        ProfileShareDialogState::Failed(Failure::unsupported("the profile has no source"));

    assert_eq!(
        state
            .update(Message::ProfilePage(ProfilePageIntent::CloseShareQr))
            .units(),
        0
    );
    assert_eq!(state.profile.share_qr, ProfileShareDialogState::Closed);
}

#[test]
fn share_qr_open_without_a_published_profile_stays_an_honest_failure() {
    let (mut state, _) = product_state();

    let _ = state.update(Message::ProfilePage(ProfilePageIntent::OpenShareQr {
        profile_name: "missing".to_owned(),
    }));

    let ProfileShareDialogState::Failed(failure) = &state.profile.share_qr else {
        panic!("an unpublished profile must not produce a QR overlay");
    };
    assert_eq!(failure.code, ErrorCode::Unsupported);
}

#[test]
fn subscription_card_refresh_targets_the_card_not_the_editor_selection() {
    let (mut state, handler) = product_state();
    state.profile.profiles = vec![
        profile("Selected", true, true),
        profile("Card", false, true),
    ];
    state.profile.subscription_profile_name = "Selected".to_string();

    let task = state.update(Message::ProfilePage(
        ProfilePageIntent::RefreshSubscriptionCard {
            profile_name: "Card".to_string(),
        },
    ));
    assert_eq!(task.units(), 1);
    assert_eq!(
        state.profile.subscription_card_refreshes.phase("Card"),
        ProfileCardRefreshPhase::Running
    );
    let duplicate = state.update(Message::ProfilePage(
        ProfilePageIntent::RefreshSubscriptionCard {
            profile_name: "Card".to_string(),
        },
    ));
    assert_eq!(duplicate.units(), 0, "one card refresh stays single-flight");
    assert_eq!(
        state.profile.subscription_card_refreshes.phase("Selected"),
        ProfileCardRefreshPhase::Idle
    );
    assert_eq!(state.profile.subscription_profile_name, "Selected");

    let completion = terminal(task);
    assert_eq!(
        handler.0.lock().unwrap().as_slice(),
        &[CommandIntent::UpdateProfile {
            profile_id: "Card".to_string(),
        }]
    );
    let units = state.update(completion).units();
    assert_eq!(units, 1, "success rereads the owner-published profile list");
    assert_eq!(
        state.profile.subscription_card_refreshes.phase("Card"),
        ProfileCardRefreshPhase::Idle
    );
}

#[test]
fn subscription_card_failure_stays_on_its_row_and_never_fakes_success() {
    let (mut state, _) = product_state();
    state.profile.profiles = vec![
        profile("Selected", true, true),
        profile("Card", false, true),
    ];
    state.profile.subscription_profile_name = "Selected".to_string();

    let task = state.update(Message::ProfilePage(
        ProfilePageIntent::RefreshSubscriptionCard {
            profile_name: "Card".to_string(),
        },
    ));
    assert_eq!(task.units(), 1);
    let units = state
        .update(Message::ProfilePage(
            ProfilePageIntent::SubscriptionCardRefreshed {
                profile_name: "Card".to_string(),
                result: Err(Failure::new(
                    ErrorCode::InvalidInput,
                    "refresh rejected",
                    false,
                )),
            },
        ))
        .units();
    assert_eq!(units, 0, "failure must not reload or announce success");
    assert_eq!(
        state.profile.subscription_card_refreshes.phase("Card"),
        ProfileCardRefreshPhase::Failed("refresh rejected".to_string())
    );
    assert_eq!(
        state.profile.subscription_card_refreshes.phase("Selected"),
        ProfileCardRefreshPhase::Idle
    );
    assert!(
        state.shell.error_msg.is_none(),
        "the failure belongs to the card, not to a global toast substitute"
    );
}

#[test]
fn profile_order_uses_owner_readback_and_sends_the_exact_permutation() {
    let (mut state, handler) = product_state();
    state.profile.profiles = vec![
        profile("A", true, false),
        profile("B", false, false),
        profile("C", false, false),
    ];

    let before = state
        .profile
        .profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect::<Vec<_>>();
    let task = state.update(Message::ProfilePage(ProfilePageIntent::MoveProfile {
        profile_name: "B".to_string(),
        direction: ProfileMoveDirection::Up,
    }));
    assert_eq!(task.units(), 1);
    assert_eq!(
        state
            .profile
            .profiles
            .iter()
            .map(|profile| profile.name.as_str())
            .collect::<Vec<_>>(),
        before.iter().map(String::as_str).collect::<Vec<_>>(),
        "the surface never keeps a second optimistic order"
    );

    let completion = terminal(task);
    assert_eq!(
        handler.0.lock().unwrap().as_slice(),
        &[CommandIntent::ReorderProfiles {
            order: vec!["B".to_string(), "A".to_string(), "C".to_string()],
        }]
    );
    assert_eq!(
        state.update(completion).units(),
        1,
        "success rereads the owner-published order"
    );
    let _ = state.update(Message::ProfilesLoaded(Ok(vec![
        profile("B", false, false),
        profile("A", true, false),
        profile("C", false, false),
    ])));
    assert_eq!(
        state
            .profile
            .profiles
            .iter()
            .map(|profile| profile.name.as_str())
            .collect::<Vec<_>>(),
        vec!["B", "A", "C"],
        "the rendered order is the owner's next readback"
    );
}

#[test]
fn profile_order_failure_preserves_the_last_owner_readback() {
    let (mut state, _) = product_state();
    state.profile.profiles = vec![
        profile("A", true, false),
        profile("B", false, false),
        profile("C", false, false),
    ];

    let task = state.update(Message::ProfilePage(ProfilePageIntent::MoveProfile {
        profile_name: "C".to_string(),
        direction: ProfileMoveDirection::ToTop,
    }));
    assert_eq!(task.units(), 1);
    let units = state
        .update(Message::ProfilePage(
            ProfilePageIntent::ProfileOrderFinished(Err(Failure::new(
                ErrorCode::NotReady,
                "Profile catalog order was stale",
                true,
            ))),
        ))
        .units();
    assert_eq!(units, 0, "failure must not announce a reloaded order");
    assert_eq!(
        state
            .profile
            .profiles
            .iter()
            .map(|profile| profile.name.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "B", "C"]
    );
    assert!(
        state
            .shell
            .error_msg
            .as_deref()
            .is_some_and(|message| message.contains("stale"))
    );
}

#[test]
fn profile_order_boundaries_and_top_move_are_typed_and_exact() {
    let profiles = vec![
        profile("A", true, false),
        profile("B", false, false),
        profile("C", false, false),
    ];
    assert_eq!(
        reordered_profile_ids(&profiles, "A", ProfileMoveDirection::Up),
        None
    );
    assert_eq!(
        reordered_profile_ids(&profiles, "B", ProfileMoveDirection::Down),
        Some(vec!["A".to_string(), "C".to_string(), "B".to_string()])
    );
    assert_eq!(
        reordered_profile_ids(&profiles, "A", ProfileMoveDirection::ToTop),
        None
    );
    assert_eq!(
        reordered_profile_ids(&profiles, "C", ProfileMoveDirection::Down),
        None
    );
    assert_eq!(
        reordered_profile_ids(&profiles, "C", ProfileMoveDirection::ToTop),
        Some(vec!["C".to_string(), "A".to_string(), "B".to_string()])
    );
}
