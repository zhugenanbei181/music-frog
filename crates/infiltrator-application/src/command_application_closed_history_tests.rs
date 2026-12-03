//! Headless tests for the typed `ClearClosedConnections` owner command.

use super::*;
use crate::closed_connections_application::ClosedConnectionsApplication;
use infiltrator_contract::command::ClosedConnectionId;
use infiltrator_domain::runtime::{Connection, ConnectionMetadata, ConnectionSnapshot};
use infiltrator_ports::connection::ConnectionObservationSnapshot;
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, EngineId,
};
use lurker_core_contract::outbound::identity::SnapshotRevision;

fn scope() -> CoreScope {
    CoreScope {
        identity: CoreIdentity::new(
            EngineId::new("mihomo").expect("engine ID"),
            CoreInstanceId::new("active").expect("instance ID"),
            None,
        ),
        generation: CoreGeneration::new(7),
        session_token: None,
    }
}

fn observation(connections: Vec<Connection>) -> ConnectionObservationSnapshot {
    ConnectionObservationSnapshot::new(
        scope(),
        SnapshotRevision::new(1),
        ConnectionSnapshot {
            connections,
            ..Default::default()
        },
    )
    .expect("valid connection observation")
}

#[tokio::test]
async fn clearing_closed_connections_resets_the_shared_history_owner() {
    let owner = ClosedConnectionsApplication::new();
    owner.observe(&observation(vec![Connection {
        id: "c-1".to_owned(),
        metadata: ConnectionMetadata {
            host: "example.com".to_owned(),
            ..Default::default()
        },
        start: "2026-11-12T05:00:00+00:00".to_owned(),
        ..Default::default()
    }]));
    owner.observe(&observation(Vec::new()));
    assert_eq!(owner.readback().total_closed, 1);
    let commands = CommandApplication::new().with_closed_connections(owner.clone());

    commands
        .execute(CommandIntent::ClearClosedConnections)
        .await
        .expect("the shared closed-history owner answers the clear command");

    assert_eq!(owner.readback(), Default::default());
}

#[tokio::test]
async fn clearing_closed_connections_without_an_owner_refuses_instead_of_faking_success() {
    let commands = CommandApplication::new();
    let failure = commands
        .execute(CommandIntent::ClearClosedConnections)
        .await
        .expect_err("no composed closed-history owner");
    assert!(
        failure.message.contains("closed-history owner"),
        "{failure:?}"
    );
}

#[tokio::test]
async fn deleting_one_closed_connection_removes_only_that_row_from_the_shared_owner() {
    let owner = ClosedConnectionsApplication::new();
    owner.observe(&observation(vec![
        Connection {
            id: "c-1".to_owned(),
            metadata: ConnectionMetadata {
                host: "example.com".to_owned(),
                ..Default::default()
            },
            start: "2026-11-12T05:00:00+00:00".to_owned(),
            ..Default::default()
        },
        Connection {
            id: "c-2".to_owned(),
            metadata: ConnectionMetadata {
                host: "example.org".to_owned(),
                ..Default::default()
            },
            start: "2026-11-12T05:00:00+00:00".to_owned(),
            ..Default::default()
        },
    ]));
    owner.observe(&observation(Vec::new()));
    assert_eq!(owner.readback().total_closed, 2);
    let commands = CommandApplication::new().with_closed_connections(owner.clone());
    let id = ClosedConnectionId::new("c-1").expect("typed closed-connection ID");

    commands
        .execute(CommandIntent::DeleteClosedConnection { id: id.clone() })
        .await
        .expect("the shared closed-history owner answers the delete command");

    let readback = owner.readback();
    assert_eq!(readback.total_closed, 1);
    assert_eq!(readback.records.len(), 1);
    assert_eq!(readback.records[0].id, "c-2");
}

#[tokio::test]
async fn deleting_an_unknown_closed_connection_refuses_instead_of_faking_success() {
    let owner = ClosedConnectionsApplication::new();
    let commands = CommandApplication::new().with_closed_connections(owner.clone());
    let id = ClosedConnectionId::new("missing").expect("typed closed-connection ID");

    let failure = commands
        .execute(CommandIntent::DeleteClosedConnection { id })
        .await
        .expect_err("the owner never retained that row");

    assert_eq!(failure.code, ErrorCode::InvalidState);
    assert_eq!(owner.readback().records.len(), 0);
}

#[tokio::test]
async fn deleting_a_closed_connection_without_an_owner_refuses_instead_of_faking_success() {
    let commands = CommandApplication::new();
    let id = ClosedConnectionId::new("c-1").expect("typed closed-connection ID");
    let failure = commands
        .execute(CommandIntent::DeleteClosedConnection { id })
        .await
        .expect_err("no composed closed-history owner");
    assert!(
        failure.message.contains("closed-history owner"),
        "{failure:?}"
    );
}
