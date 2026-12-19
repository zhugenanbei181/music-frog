//! Host-only synthetic acceptance. Compile these exact two product modules
//! without loading a UI, owning a VPN, invoking JNI, or starting any Core.
//! cargo run --locked --offline -p infiltrator-android --example nsh_host_command_receipts
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../../infiltrator-nsh/src/store/host_reply.rs"]
mod host_reply;
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../src/owner_command.rs"]
mod owner_command;

#[cfg(not(test))]
fn main() {
    use host_reply::received_owner_result;
    use infiltrator_contract::android_control::AndroidProductCommandOutcome;
    use infiltrator_contract::command::{CommandResult, RequestId};
    use infiltrator_contract::command_output::CommandOutput;
    use infiltrator_contract::core_identity::CoreCommandOutcome;
    use lurker_core_contract::error::{ErrorCode, Failure};
    use lurker_core_ports::error::PortError;
    use std::sync::mpsc::channel;

    let envelope = |result| CoreCommandOutcome {
        scope: None,
        result,
    };
    let desktop = |result| {
        let (sender, receiver) = channel();
        sender.send(envelope(result)).unwrap();
        received_owner_result(receiver.recv())
    };
    let android = |reply: &str| received_owner_result(owner_command::decode_owner_result(reply));
    let android_terminal = |result| {
        let wire = AndroidProductCommandOutcome::Terminal(Box::new(envelope(result)));
        android(&serde_json::to_string(&wire).unwrap())
    };
    let unknown = |r| {
        assert!(
            matches!(r, Err(PortError::Failed(_))),
            "expected an unconfirmed result: {r:?}"
        );
    };

    let (sender, receiver) = channel::<CoreCommandOutcome>();
    drop(sender);
    unknown(received_owner_result(receiver.recv()));
    println!("1. Closed desktop receiver: no owner refusal.");

    unknown(android("{"));
    println!("2. Incomplete Android envelope: no owner refusal.");

    let no_terminal = AndroidProductCommandOutcome::Unavailable {
        scope: None,
        failure: Failure::new(ErrorCode::NotReady, "synthetic IPC timeout", true),
    };
    unknown(android(&serde_json::to_string(&no_terminal).unwrap()));
    println!("3. Android Unavailable, even with retryable=true: no owner refusal.");

    let refusal = CommandResult::Rejected {
        request_id: RequestId(86),
        failure: Failure::new(ErrorCode::Permission, "synthetic owner refusal", true),
    };
    assert_eq!(desktop(refusal.clone()), Ok(refusal.clone()));
    println!("4. Confirmed desktop refusal: exact request and retry policy preserved.");
    assert_eq!(android_terminal(refusal.clone()), Ok(refusal));
    println!("5. Confirmed Android refusal: exact request and retry policy preserved.");

    let receipt = CommandResult::Produced {
        request_id: RequestId(86),
        output: Box::new(CommandOutput::Unit),
    };
    assert_eq!(desktop(receipt.clone()), Ok(receipt.clone()));
    assert_eq!(android_terminal(receipt.clone()), Ok(receipt));
    println!("6. Typed owner output: both transports preserve request and value (6/6).");
}

#[cfg(test)]
fn main() {}
