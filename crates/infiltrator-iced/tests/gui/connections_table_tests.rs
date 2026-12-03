use super::*;
use infiltrator_contract::connection_view_preference::{
    CONNECTION_COLUMN_WIDTH_STEP_PX, ConnectionColumn, ConnectionColumnSet,
    ConnectionColumnWidthDelta, ConnectionColumnWidths, ConnectionViewIntent, ConnectionViewMode,
    ConnectionViewPreference,
};
use infiltrator_contract::design_resources::TextRole;
use infiltrator_domain::connection_observation::ConnectionObservationInstant;
use infiltrator_domain::connection_rate::ConnectionRate;
use infiltrator_domain::connection_view::RatedConnection;
use infiltrator_domain::runtime::Connection;
use infiltrator_presentation::connection_view_projection::project_connection_view;
use infiltrator_presentation::connection_view_table_projection::{
    ConnectionColumnWidth, ConnectionTableStatus, ConnectionTableTone, connection_column_tone,
    connection_column_width, project_connection_view_table,
};

#[test]
fn representative_columns_keep_their_semantic_width_classes() {
    assert_eq!(
        connection_column_width(ConnectionColumn::Status),
        ConnectionColumnWidth::Narrow
    );
    assert_eq!(
        connection_column_width(ConnectionColumn::EstablishTime),
        ConnectionColumnWidth::Regular
    );
    assert_eq!(
        connection_column_width(ConnectionColumn::Host),
        ConnectionColumnWidth::Wide
    );
}

#[test]
fn every_column_of_the_registry_has_a_width_and_a_tone() {
    for column in ConnectionColumn::ALL {
        let width = connection_column_width(column);
        assert!(matches!(
            width,
            ConnectionColumnWidth::Narrow
                | ConnectionColumnWidth::Regular
                | ConnectionColumnWidth::Wide
        ));
        assert!(matches!(
            connection_column_tone(column),
            ConnectionTableTone::Plain
                | ConnectionTableTone::Accent
                | ConnectionTableTone::Muted
                | ConnectionTableTone::Numeric
        ));
    }
}

#[test]
fn a_cell_budget_never_hides_the_text_entirely() {
    for role in [TextRole::Label, TextRole::Caption, TextRole::Mono] {
        for width in [
            f32::from(ConnectionColumn::Status.default_width_px()),
            f32::from(ConnectionColumn::EstablishTime.default_width_px()),
            f32::from(ConnectionColumn::Host.default_width_px()),
        ] {
            assert!(text_budget_em(width, role) >= 1.0);
        }
    }
}

#[test]
fn the_table_reads_the_users_own_columns() {
    let preference = ConnectionViewPreference {
        mode: ConnectionViewMode::Table,
        visible_columns: ConnectionColumnSet::new(vec![
            ConnectionColumn::Status,
            ConnectionColumn::Host,
            ConnectionColumn::ProxyChain,
        ])
        .expect("column set"),
    };
    let projection = project_connection_view(&ConnectionColumnSet::all(), &preference);
    assert_eq!(projection.mode, ConnectionViewMode::Table);
    assert_eq!(projection.columns.len(), 3);
    assert_eq!(projection.columns[0].column, ConnectionColumn::Status);
    assert_eq!(projection.columns[2].column, ConnectionColumn::ProxyChain);
}

#[test]
fn a_header_carries_the_persisted_bounded_width() {
    let widths = ConnectionColumnWidths::default()
        .adjusted(ConnectionColumn::Host, ConnectionColumnWidthDelta::Wider);
    let preference = ConnectionViewPreference {
        mode: ConnectionViewMode::Table,
        visible_columns: ConnectionColumnSet::new(vec![ConnectionColumn::Host])
            .unwrap()
            .with_widths(widths),
    };
    let columns = project_connection_view(&ConnectionColumnSet::all(), &preference).columns;
    let connection = Connection {
        id: "host-1".to_owned(),
        ..Connection::default()
    };
    let rows = vec![RatedConnection::new(&connection, ConnectionRate::default())];
    let table = project_connection_view_table(
        &columns,
        &rows,
        ConnectionTableStatus::Active,
        ConnectionObservationInstant::unobserved(),
        None,
    );

    assert_eq!(
        table.headers[0].width_px,
        ConnectionColumn::Host.default_width_px() + CONNECTION_COLUMN_WIDTH_STEP_PX
    );
}

#[test]
fn width_controls_emit_only_a_typed_resize_request() {
    let Message::ApplyConnectionViewPreference { intent } =
        width_step_message(ConnectionColumn::Host, ConnectionColumnWidthDelta::Wider)
    else {
        panic!("width controls must use the typed Connections preference owner");
    };
    assert_eq!(
        intent,
        ConnectionViewIntent::ResizeColumn {
            column: ConnectionColumn::Host,
            delta: ConnectionColumnWidthDelta::Wider,
        }
    );
}

/// A retained closed row is deleted through the shared owner, so the row
/// affordance asks for a typed confirmation that names the owner's own row
/// identity instead of dropping the row locally.
#[test]
fn a_closed_row_asks_the_owner_for_a_typed_confirmation() {
    let Some(Message::RequestConfirmation(ConfirmAction::DeleteClosedConnection(id))) =
        closed_row_delete_request("closed-1")
    else {
        panic!("a retained row must be deleted through the shared owner");
    };
    assert_eq!(id.as_str(), "closed-1");
}

/// An identity the contract rejects cannot be deleted at all, so there is
/// no request to make and the affordance stays disabled.
#[test]
fn an_unusable_row_identity_never_becomes_a_request() {
    assert!(closed_row_delete_request("  ").is_none());
    assert!(closed_row_delete_request(&"x".repeat(513)).is_none());
}
