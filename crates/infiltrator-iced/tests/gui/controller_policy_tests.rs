//! `controller_policy` unit tests (mounted from `src/state/controller_policy.rs`):
//! the transient Iced edit state over the shared controller policy owner —
//! owner-following port text, binding-port validation and the one typed
//! write phase.

use super::*;

#[test]
fn editor_follows_the_owner_until_the_user_types() {
    let mut editor = ControllerEndpointEditor::default();
    assert_eq!(editor.port_text(Some(9090)), "9090");
    assert_eq!(editor.port_text(None), "");

    editor.edit_port("9091".to_owned());
    assert_eq!(editor.port_text(Some(9090)), "9091");
    assert_eq!(editor.binding_port(Some(9090)), Ok(9091));
}

#[test]
fn editor_rejects_zero_and_non_numeric_ports_before_dispatch() {
    let mut editor = ControllerEndpointEditor::default();
    editor.edit_port("0".to_owned());
    assert!(editor.binding_port(None).is_err());
    editor.edit_port("controller".to_owned());
    assert!(editor.binding_port(None).is_err());
    editor.edit_port("65535".to_owned());
    assert_eq!(editor.binding_port(None), Ok(65535));
}

#[test]
fn one_typed_phase_serializes_writes() {
    let mut editor = ControllerEndpointEditor::default();
    assert!(editor.begin_apply().is_ok());
    assert!(editor.begin_apply().is_err());
    assert!(editor.is_applying());

    editor.settle_failed("profile changed");
    assert!(!editor.is_applying());
    assert!(matches!(
        editor.phase(),
        ControllerEndpointWritePhase::Failed(message) if message == "profile changed"
    ));

    assert!(editor.begin_apply().is_ok());
    editor.settle_applied();
    assert_eq!(editor.phase(), &ControllerEndpointWritePhase::Idle);
    assert_eq!(editor.port_text(Some(9092)), "9092");
    assert_eq!(editor.secret(), ControllerSecretIntent::Preserve);
}
