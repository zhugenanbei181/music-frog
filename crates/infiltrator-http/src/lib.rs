use log::warn;
use std::time::Duration;

pub use reqwest;
pub type HttpClient = reqwest::Client;

pub fn build_http_client() -> HttpClient {
    HttpClient::builder()
        .user_agent("MusicFrog-Infiltrator")
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|err| {
            warn!("failed to build http client: {err}");
            HttpClient::new()
        })
}

pub fn build_raw_http_client(default_client: &HttpClient) -> HttpClient {
    HttpClient::builder()
        .user_agent("MusicFrog-Infiltrator")
        .timeout(Duration::from_secs(30))
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .build()
        .unwrap_or_else(|err| {
            warn!("failed to build raw http client: {err}");
            default_client.clone()
        })
}

/// Build an HTTP client that sends every request through one explicit proxy.
pub fn build_http_client_with_proxy(proxy_url: &str) -> Result<HttpClient, String> {
    let proxy = reqwest::Proxy::all(proxy_url)
        .map_err(|error| format!("invalid HTTP proxy {proxy_url}: {error}"))?;
    HttpClient::builder()
        .user_agent("MusicFrog-Infiltrator")
        .timeout(Duration::from_secs(30))
        .proxy(proxy)
        .build()
        .map_err(|error| format!("failed to build proxied http client: {error}"))
}

/// Build the raw variant of a proxied HTTP client.
pub fn build_raw_http_client_with_proxy(proxy_url: &str) -> Result<HttpClient, String> {
    let proxy = reqwest::Proxy::all(proxy_url)
        .map_err(|error| format!("invalid HTTP proxy {proxy_url}: {error}"))?;
    HttpClient::builder()
        .user_agent("MusicFrog-Infiltrator")
        .timeout(Duration::from_secs(30))
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .proxy(proxy)
        .build()
        .map_err(|error| format!("failed to build raw proxied http client: {error}"))
}

/// Build a client that skips TLS certificate verification for one profile's
/// subscription. This is an explicit, per-request opt-in used only when the
/// user has enabled "insecure skip verify" for that subscription; it is never
/// the default. The raw variant disables content negotiation like
/// [`build_raw_http_client`].
pub fn build_insecure_http_client(raw: bool) -> HttpClient {
    let builder = HttpClient::builder()
        .user_agent("MusicFrog-Infiltrator")
        .timeout(Duration::from_secs(30))
        .danger_accept_invalid_certs(true);
    let builder = if raw {
        builder.no_gzip().no_brotli().no_deflate().no_zstd()
    } else {
        builder
    };
    builder.build().unwrap_or_else(|err| {
        warn!("failed to build insecure http client: {err}");
        HttpClient::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_http_client_send() {
        // 测试安全策略：绝不访问外网。mockito 只绑定 127.0.0.1 回环地址，
        // 客户端“能否发送请求”的行为完全在 loopback 上验证。
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/ping")
            .with_status(200)
            .with_body("pong")
            .create_async()
            .await;

        let client = build_http_client();
        let url = format!("{}/ping", server.url());
        let resp = client
            .get(&url)
            .send()
            .await
            .expect("request to loopback mock server should succeed");

        assert_eq!(resp.status(), 200);
        assert_eq!(resp.text().await.unwrap(), "pong");
        mock.assert_async().await;
    }

    #[test]
    fn a_proxy_client_rejects_an_invalid_endpoint() {
        assert!(build_http_client_with_proxy("not a proxy").is_err());
        assert!(build_raw_http_client_with_proxy("not a proxy").is_err());
    }
}
