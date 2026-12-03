//! Preferred-member writes for automatic Mihomo groups.

use super::*;

fn automatic_proxy_payload(fixed: Option<&str>) -> String {
    let selected = fixed.unwrap_or("proxy-a");
    serde_json::json!({
        "proxies": {
            "auto": {
                "type": "URLTest",
                "name": "auto",
                "now": selected,
                "fixed": fixed.unwrap_or(""),
                "hidden": true,
                "all": ["proxy-a", "proxy-b"],
                "history": []
            },
            "proxy-a": {"type": "Direct", "name": "proxy-a"},
            "proxy-b": {"type": "Direct", "name": "proxy-b"}
        }
    })
    .to_string()
}

#[tokio::test]
async fn preferred_pin_and_clear_use_the_fixed_readback() {
    let mut server = Server::new_async().await;
    let auto_before = server
        .mock("GET", "/proxies")
        .expect(2)
        .with_status(200)
        .with_body(automatic_proxy_payload(None))
        .create_async()
        .await;
    let auto_after = server
        .mock("GET", "/proxies")
        .expect(1)
        .with_status(200)
        .with_body(automatic_proxy_payload(Some("proxy-b")))
        .create_async()
        .await;
    let put = server
        .mock("PUT", "/proxies/auto")
        .expect(1)
        .match_body(Matcher::JsonString(r#"{"name":"proxy-b"}"#.to_owned()))
        .with_status(204)
        .create_async()
        .await;
    let active_scope = scope("mihomo", 13);
    let adapter = adapter(&server.url(), active_scope.clone());
    let observed = OutboundPort::inventory(&adapter, active_scope.clone())
        .await
        .expect("inventory");
    let pinned = OutboundPort::pin_preferred(
        &adapter,
        active_scope.clone(),
        observed.revision(),
        outbound_id("auto"),
        outbound_id("proxy-b"),
    )
    .await
    .expect("preferred pin confirms from the controller fixed member");
    let OutboundInventoryState::Ready { collections, .. } = pinned.inventory() else {
        panic!("preferred readback is ready");
    };
    assert_eq!(
        collections[0].preferred,
        OutboundPreferredSelectionState::Pinned {
            selected: outbound_id("proxy-b")
        }
    );
    auto_before.assert_async().await;
    auto_after.assert_async().await;
    put.assert_async().await;

    let automatic = server
        .mock("GET", "/proxies")
        .expect(1)
        .with_status(200)
        .with_body(automatic_proxy_payload(Some("proxy-b")))
        .create_async()
        .await;
    let clear_after = server
        .mock("GET", "/proxies")
        .expect(1)
        .with_status(200)
        .with_body(automatic_proxy_payload(None))
        .create_async()
        .await;
    let delete = server
        .mock("DELETE", "/proxies/auto")
        .expect(1)
        .with_status(204)
        .create_async()
        .await;
    let cleared = OutboundPort::clear_preferred(
        &adapter,
        active_scope,
        pinned.revision(),
        outbound_id("auto"),
    )
    .await
    .expect("clear restores automatic selection");
    let OutboundInventoryState::Ready { collections, .. } = cleared.inventory() else {
        panic!("clear readback is ready");
    };
    assert_eq!(
        collections[0].preferred,
        OutboundPreferredSelectionState::Automatic
    );
    automatic.assert_async().await;
    clear_after.assert_async().await;
    delete.assert_async().await;
}

#[tokio::test]
async fn preferred_pin_rejects_a_selector_before_any_write() {
    let mut server = Server::new_async().await;
    let inventory = server
        .mock("GET", "/proxies")
        .expect(2)
        .with_status(200)
        .with_body(proxy_payload("proxy-a"))
        .create_async()
        .await;
    let put = server
        .mock("PUT", "/proxies/selector")
        .expect(0)
        .with_status(204)
        .create_async()
        .await;
    let active_scope = scope("mihomo", 14);
    let adapter = adapter(&server.url(), active_scope.clone());
    let observed = OutboundPort::inventory(&adapter, active_scope.clone())
        .await
        .expect("inventory");
    let error = OutboundPort::pin_preferred(
        &adapter,
        active_scope,
        observed.revision(),
        outbound_id("selector"),
        outbound_id("proxy-b"),
    )
    .await
    .expect_err("a Selector is not an automatic preferred-member group");
    assert!(matches!(
        error,
        PortError::Rejected(failure) if failure.code == ErrorCode::Unsupported
    ));
    inventory.assert_async().await;
    put.assert_async().await;
}
