//! HTTP adapter for subscription downloads.
//!
//! The subscription value objects, parsers, decoders, quota calculations and
//! security audit live in [`infiltrator_domain::subscription`]. This module is
//! deliberately limited to the transport concerns that require the injected
//! HTTP client: response-body limits, retries, header extraction and request
//! construction.

use crate::error::CoreError;
use crate::profile_options_io::apply_saved_options_for;
use infiltrator_contract::profile_import::ProfileImportNetworkPolicy;
use infiltrator_domain::subscription;
use infiltrator_domain::subscription::{
    CheckedSubscriptionUrl, SubscriptionFetchOptions, SubscriptionUserInfo, UserAgentCatalog,
    WafDiagnostic, WafResponseMetadata, decode_subscription_bytes, parse_subscription_userinfo,
    strip_utf8_bom,
};
use infiltrator_http::HttpClient;
use infiltrator_http::reqwest::Response;
use infiltrator_http::reqwest::header::HeaderMap;
use infiltrator_ports::subscription_source::{
    ConditionalDocumentResult, ConditionalFetchHeaders, SubscriptionDocument, SubscriptionSource,
};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_ports::error::PortError;

/// 订阅本质上是配置文件；上限只为拦截把下载接口当无限代理用的滥用。
const MAX_SUBSCRIPTION_BYTES: usize = 32 * 1024 * 1024;

/// HTTP-backed subscription source used by application profile use-cases.
/// The source owns transport and profile-option preparation; the application
/// decides when and how the resulting document is committed.
pub struct HttpSubscriptionSource {
    client: HttpClient,
    raw_client: HttpClient,
}

impl HttpSubscriptionSource {
    pub fn new(client: &HttpClient, raw_client: &HttpClient) -> Self {
        Self {
            client: client.clone(),
            raw_client: raw_client.clone(),
        }
    }

    pub fn with_default_clients() -> Self {
        let client = infiltrator_http::build_http_client();
        let raw_client = infiltrator_http::build_raw_http_client(&client);
        Self { client, raw_client }
    }

    async fn fetch_with_clients(
        &self,
        profile: &str,
        url: &CheckedSubscriptionUrl,
        client: &HttpClient,
        raw_client: &HttpClient,
    ) -> Result<SubscriptionDocument, PortError> {
        let (content, userinfo) = fetch_subscription_with_info(client, raw_client, url)
            .await
            .map_err(|error| PortError::Network(error.to_string()))?;
        let content = strip_utf8_bom(&content);
        let (content, _report) = apply_saved_options_for(profile, content)
            .await
            .map_err(|error| PortError::Io(error.to_string()))?;
        Ok(SubscriptionDocument { content, userinfo })
    }
}

#[async_trait::async_trait]
impl SubscriptionSource for HttpSubscriptionSource {
    async fn fetch(
        &self,
        profile: &str,
        url: &CheckedSubscriptionUrl,
    ) -> Result<SubscriptionDocument, PortError> {
        self.fetch_with_clients(profile, url, &self.client, &self.raw_client)
            .await
    }

    async fn fetch_with_network_policy(
        &self,
        profile: &str,
        url: &CheckedSubscriptionUrl,
        policy: &ProfileImportNetworkPolicy,
    ) -> Result<SubscriptionDocument, PortError> {
        policy.validate().map_err(|error| {
            PortError::Rejected(Failure::new(
                ErrorCode::InvalidInput,
                error.to_string(),
                false,
            ))
        })?;
        match policy {
            ProfileImportNetworkPolicy::Direct => self.fetch(profile, url).await,
            ProfileImportNetworkPolicy::RuntimeProxy { endpoint } => {
                let client = infiltrator_http::build_http_client_with_proxy(endpoint)
                    .map_err(PortError::Io)?;
                let raw_client = infiltrator_http::build_raw_http_client_with_proxy(endpoint)
                    .map_err(PortError::Io)?;
                self.fetch_with_clients(profile, url, &client, &raw_client)
                    .await
            }
        }
    }

    async fn fetch_conditional(
        &self,
        profile: &str,
        url: &CheckedSubscriptionUrl,
        headers: &ConditionalFetchHeaders,
    ) -> Result<ConditionalDocumentResult, PortError> {
        // Per-profile opt-in: when the profile requests insecure TLS, build a
        // dedicated client that skips certificate verification for this
        // request only. The default client is never used for insecure fetches.
        let (client, raw_client) = if headers.insecure_skip_verify {
            (
                infiltrator_http::build_insecure_http_client(false),
                infiltrator_http::build_insecure_http_client(true),
            )
        } else {
            (self.client.clone(), self.raw_client.clone())
        };
        let res = fetch_subscription_conditional(&client, &raw_client, url, headers)
            .await
            .map_err(|error| PortError::Network(error.to_string()))?;
        match res {
            ConditionalDocumentResultIntermediate::NotModified {
                userinfo,
                etag,
                last_modified,
            } => Ok(ConditionalDocumentResult::NotModified {
                userinfo,
                etag,
                last_modified,
            }),
            ConditionalDocumentResultIntermediate::Modified {
                text,
                userinfo,
                etag,
                last_modified,
            } => {
                let content = strip_utf8_bom(&text);
                let (content, _report) = apply_saved_options_for(profile, content)
                    .await
                    .map_err(|error| PortError::Io(error.to_string()))?;
                Ok(ConditionalDocumentResult::Modified {
                    document: SubscriptionDocument { content, userinfo },
                    etag,
                    last_modified,
                })
            }
        }
    }
}

enum ConditionalDocumentResultIntermediate {
    Modified {
        text: String,
        userinfo: Option<SubscriptionUserInfo>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
    NotModified {
        userinfo: Option<SubscriptionUserInfo>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

async fn fetch_subscription_conditional(
    client: &HttpClient,
    raw_client: &HttpClient,
    url: &CheckedSubscriptionUrl,
    headers: &ConditionalFetchHeaders,
) -> Result<ConditionalDocumentResultIntermediate, CoreError> {
    let mut req = client.get(url.as_str());
    if let Some(ref ua) = headers.custom_user_agent {
        req = req.header("User-Agent", ua.as_str());
    }
    if let Some(ref etag) = headers.etag {
        req = req.header("If-None-Match", etag.as_str());
    }
    if let Some(ref ims) = headers.if_modified_since {
        req = req.header("If-Modified-Since", ims.as_str());
    }

    let mut resp = req.send().await?;
    if resp.status().as_u16() == 304 {
        let userinfo = resp
            .headers()
            .get("subscription-userinfo")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_subscription_userinfo);
        let etag = resp
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let last_modified = resp
            .headers()
            .get("last-modified")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        return Ok(ConditionalDocumentResultIntermediate::NotModified {
            userinfo,
            etag,
            last_modified,
        });
    }

    if !resp.status().is_success() {
        let mut raw_req = raw_client.get(url.as_str());
        if let Some(ref ua) = headers.custom_user_agent {
            raw_req = raw_req.header("User-Agent", ua.as_str());
        }
        if let Some(ref etag) = headers.etag {
            raw_req = raw_req.header("If-None-Match", etag.as_str());
        }
        if let Some(ref ims) = headers.if_modified_since {
            raw_req = raw_req.header("If-Modified-Since", ims.as_str());
        }
        resp = raw_req.send().await?;
    }

    if resp.status().as_u16() == 304 {
        let userinfo = resp
            .headers()
            .get("subscription-userinfo")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_subscription_userinfo);
        let etag = resp
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let last_modified = resp
            .headers()
            .get("last-modified")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        return Ok(ConditionalDocumentResultIntermediate::NotModified {
            userinfo,
            etag,
            last_modified,
        });
    }

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let diag = WafChallengeDetector::inspect_response(status, resp.headers(), "");
        if diag.is_challenge {
            return Err(CoreError::io(format!(
                "订阅请求被拦截 [{}]: {}",
                status, diag.summary
            )));
        }
        return Err(CoreError::io(format!(
            "订阅链接请求失败: HTTP {}",
            resp.status()
        )));
    }

    let etag = resp
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let last_modified = resp
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let userinfo = resp
        .headers()
        .get("subscription-userinfo")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_subscription_userinfo);

    let encoding = content_encoding(resp.headers());
    let bytes = read_body_capped(resp).await?;
    let decoded_bytes = decode_subscription_bytes(bytes, encoding)?;
    let text = String::from_utf8(decoded_bytes)
        .map_err(|e| CoreError::parse(format!("UTF-8 编码错误: {}", e)))?;

    if subscription::WafChallengeDetector::is_html_disguised(&text) {
        return Err(CoreError::io(
            "订阅返回了 HTML 网页内容而非节点配置，可能已被防爬/5秒盾拦截或套餐已过期",
        ));
    }

    Ok(ConditionalDocumentResultIntermediate::Modified {
        text,
        userinfo,
        etag,
        last_modified,
    })
}

/// Fetch the subscription text through the normal client and retry once with
/// the raw client when the provider returns a non-success status.
pub async fn fetch_subscription_text(
    client: &HttpClient,
    raw_client: &HttpClient,
    url: &CheckedSubscriptionUrl,
) -> Result<String, CoreError> {
    fetch_subscription_with_info(client, raw_client, url)
        .await
        .map(|(text, _)| text)
}

/// Fetch the subscription body together with the provider traffic metadata
/// from the `subscription-userinfo` response header.
pub async fn fetch_subscription_with_info(
    client: &HttpClient,
    raw_client: &HttpClient,
    url: &CheckedSubscriptionUrl,
) -> Result<(String, Option<SubscriptionUserInfo>), CoreError> {
    let mut resp = client.get(url.as_str()).send().await?;
    if !resp.status().is_success() {
        resp = raw_client.get(url.as_str()).send().await?;
    }

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let diag = WafChallengeDetector::inspect_response(status, resp.headers(), "");
        if diag.is_challenge {
            return Err(CoreError::io(format!(
                "订阅请求被拦截 [{}]: {}",
                status, diag.summary
            )));
        }
        return Err(CoreError::io(format!(
            "订阅链接请求失败: HTTP {}",
            resp.status()
        )));
    }

    let userinfo = resp
        .headers()
        .get("subscription-userinfo")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_subscription_userinfo);

    let encoding = content_encoding(resp.headers());
    let bytes = read_body_capped(resp).await?;
    let decoded_bytes = decode_subscription_bytes(bytes, encoding)?;
    let text = String::from_utf8(decoded_bytes)
        .map_err(|e| CoreError::parse(format!("UTF-8 编码错误: {}", e)))?;

    if subscription::WafChallengeDetector::is_html_disguised(&text) {
        return Err(CoreError::io(
            "订阅返回了 HTML 网页内容而非节点配置，可能已被防爬/5秒盾拦截或套餐已过期",
        ));
    }

    Ok((text, userinfo))
}

/// Advanced subscription fetcher supporting custom headers, anti-scraping
/// camouflage, and mirror fallbacks.
pub async fn fetch_subscription_advanced(
    client: &HttpClient,
    raw_client: &HttpClient,
    url: &CheckedSubscriptionUrl,
    options: &SubscriptionFetchOptions,
) -> Result<(String, Option<SubscriptionUserInfo>, Option<WafDiagnostic>), CoreError> {
    let mut candidate_urls = vec![url.clone()];
    candidate_urls.extend(options.fallback_mirrors.clone());

    let mut last_err = CoreError::not_found("无可用订阅地址");

    for cand_url in candidate_urls {
        let ua = if let Some(ref custom_ua) = options.user_agent {
            custom_ua.as_str()
        } else if let Some(ref preset) = options.user_agent_preset {
            UserAgentCatalog::find_by_id(preset)
                .map(|p| p.header)
                .unwrap_or_else(UserAgentCatalog::default_user_agent)
        } else {
            UserAgentCatalog::smart_user_agent_for_url(cand_url.as_str())
        };

        let mut req = client.get(cand_url.as_str()).header("User-Agent", ua);
        for (k, v) in &options.custom_headers {
            req = req.header(k.as_str(), v.as_str());
        }
        if let Some(ref cookie_str) = options.cookies {
            req = req.header("Cookie", cookie_str.as_str());
        }

        let resp_res = req.send().await;
        let resp = match resp_res {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                let status = r.status().as_u16();
                let headers = r.headers().clone();
                let sample_bytes = read_body_capped(r).await.unwrap_or_default();
                let sample_text = String::from_utf8_lossy(&sample_bytes);
                let diag = WafChallengeDetector::inspect_response(status, &headers, &sample_text);
                last_err = CoreError::io(format!("请求失败 HTTP {}: {}", status, diag.summary));
                continue;
            }
            Err(e) => {
                // Fallback to raw client.
                let mut raw_req = raw_client.get(cand_url.as_str()).header("User-Agent", ua);
                for (k, v) in &options.custom_headers {
                    raw_req = raw_req.header(k.as_str(), v.as_str());
                }
                match raw_req.send().await {
                    Ok(r) if r.status().is_success() => r,
                    Ok(r) => {
                        let status = r.status().as_u16();
                        last_err = CoreError::io(format!("Raw 请求失败 HTTP {}", status));
                        continue;
                    }
                    Err(raw_e) => {
                        last_err = CoreError::io(format!("网络连接失败: {} / {}", e, raw_e));
                        continue;
                    }
                }
            }
        };

        let userinfo = resp
            .headers()
            .get("subscription-userinfo")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_subscription_userinfo);

        let encoding = content_encoding(resp.headers());
        let bytes = read_body_capped(resp).await?;
        let decoded_bytes = decode_subscription_bytes(bytes, encoding)?;
        let text = String::from_utf8(decoded_bytes)
            .map_err(|e| CoreError::parse(format!("UTF-8 编码错误: {}", e)))?;

        if subscription::WafChallengeDetector::is_html_disguised(&text) {
            let diag = WafChallengeDetector::inspect_response(200, &HeaderMap::new(), &text);
            last_err = CoreError::invalid(format!("订阅返回了网页 HTML 内容: {}", diag.summary));
            continue;
        }

        return Ok((text, userinfo, None));
    }

    Err(last_err)
}

fn content_encoding(headers: &HeaderMap) -> Option<&'static str> {
    headers
        .get("content-encoding")
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            if v.contains("gzip") {
                "gzip"
            } else if v.contains("deflate") {
                "deflate"
            } else {
                "plain"
            }
        })
}

async fn read_body_capped(resp: Response) -> Result<Vec<u8>, CoreError> {
    if let Some(len) = resp.content_length()
        && len as usize > MAX_SUBSCRIPTION_BYTES
    {
        return Err(CoreError::invalid(format!(
            "订阅内容超过大小上限 ({MAX_SUBSCRIPTION_BYTES} 字节)"
        )));
    }
    let mut resp = resp;
    let mut buffer = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if buffer.len().saturating_add(chunk.len()) > MAX_SUBSCRIPTION_BYTES {
            return Err(CoreError::invalid(format!(
                "订阅内容超过大小上限 ({MAX_SUBSCRIPTION_BYTES} 字节)"
            )));
        }
        buffer.extend_from_slice(&chunk);
    }
    Ok(buffer)
}

/// HTTP-specific WAF adapter. The classifier itself is domain logic; only
/// HeaderMap-to-values conversion belongs here.
pub struct WafChallengeDetector;

impl WafChallengeDetector {
    pub fn inspect_response(
        status_code: u16,
        headers: &HeaderMap,
        body_sample: &str,
    ) -> WafDiagnostic {
        let metadata = WafResponseMetadata {
            server_header: headers
                .get("server")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned),
            cf_ray: headers
                .get("cf-ray")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned),
            retry_after_secs: headers
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok()),
        };
        subscription::WafChallengeDetector::inspect_response(status_code, &metadata, body_sample)
    }

    pub fn is_html_disguised(body: &str) -> bool {
        subscription::WafChallengeDetector::is_html_disguised(body)
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn an_explicit_runtime_proxy_receives_the_absolute_subscription_request() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("proxy listener");
        let address = listener.local_addr().expect("proxy address");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&seen);
        let proxy = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("proxy connection");
            let mut buffer = [0u8; 4096];
            let read = socket.read(&mut buffer).await.expect("proxy request");
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            recorded.lock().unwrap().push(request);
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nproxies: []",
                )
                .await
                .expect("proxy response");
        });

        let source = HttpSubscriptionSource::with_default_clients();
        let url = CheckedSubscriptionUrl::parse("http://example.com/sub.yaml").expect("url");
        let policy = ProfileImportNetworkPolicy::runtime_proxy(format!("http://{address}"))
            .expect("loopback proxy policy");
        let document = source
            .fetch_with_network_policy("proxy-test", &url, &policy)
            .await
            .expect("proxied subscription");
        proxy.await.expect("proxy task");

        assert_eq!(document.content.trim(), "proxies: []");
        let request = seen.lock().unwrap().join("\n");
        assert!(
            request.starts_with("GET http://example.com/sub.yaml HTTP/1.1"),
            "the proxy saw {request}"
        );
    }
}
