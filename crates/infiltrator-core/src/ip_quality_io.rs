//! HTTP adapter for configurable IP quality intelligence probes.

use chrono::Utc;
use infiltrator_contract::ip_quality::{IpQualityRecord, IpRiskLevel, IpUsageType};
use infiltrator_http::HttpClient;
use infiltrator_ports::ip_quality::IpQualityProbePort;
use lurker_core_contract::capability::Capability;
use lurker_core_ports::error::PortError;
use serde::Deserialize;
use std::net::IpAddr;
use url::Url;

/// HTTP probe endpoint and its optional bearer credential.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IpQualityEndpoint {
    url: Url,
    token: Option<String>,
}

impl IpQualityEndpoint {
    pub fn new(url: impl AsRef<str>, token: Option<String>) -> Result<Self, PortError> {
        let url = Url::parse(url.as_ref()).map_err(|error| {
            PortError::Failed(format!("invalid IP quality endpoint URL: {error}"))
        })?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(PortError::Failed(
                "IP quality endpoint URL must use HTTP or HTTPS".to_owned(),
            ));
        }
        let token = token
            .map(|token| token.trim().to_owned())
            .filter(|token| !token.is_empty());
        Ok(Self { url, token })
    }

    fn for_ip(&self, ip: &str) -> Url {
        let mut url = self.url.clone();
        url.set_query(Some(&format!("ip={ip}")));
        url
    }
}

/// Production HTTP adapter for the `IpQualityProbePort`.
#[derive(Clone)]
pub struct HttpIpQualityProbe {
    client: HttpClient,
    endpoint: Option<IpQualityEndpoint>,
}

impl HttpIpQualityProbe {
    pub fn unconfigured() -> Self {
        Self {
            client: infiltrator_http::build_http_client(),
            endpoint: None,
        }
    }

    pub fn configured(endpoint: IpQualityEndpoint, client: HttpClient) -> Self {
        Self {
            client,
            endpoint: Some(endpoint),
        }
    }

    /// Build the adapter for one endpoint with the shared default client.
    pub fn with_endpoint(endpoint: IpQualityEndpoint) -> Self {
        Self::configured(endpoint, infiltrator_http::build_http_client())
    }

    fn endpoint(&self) -> Result<&IpQualityEndpoint, PortError> {
        self.endpoint.as_ref().ok_or_else(|| {
            PortError::unsupported(
                Capability::CoreLifecycle,
                "IP quality endpoint is not configured",
            )
        })
    }
}

#[derive(Deserialize)]
struct IpQualityResponse {
    ip: Option<String>,
    #[serde(default)]
    usage_type: Option<IpUsageTypeWire>,
    #[serde(default)]
    fraud_score: Option<u8>,
    #[serde(default)]
    is_proxy: bool,
    #[serde(default)]
    is_vpn: bool,
    #[serde(default)]
    is_tor: bool,
    #[serde(default)]
    is_datacenter: bool,
    #[serde(default)]
    is_abuser: bool,
    #[serde(default)]
    asn: Option<u32>,
    #[serde(default)]
    as_organization: Option<String>,
    #[serde(default)]
    country_code: Option<String>,
    #[serde(default)]
    city: Option<String>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    checked_at_epoch_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum IpUsageTypeWire {
    Residential,
    Cellular,
    Business,
    Hosting,
    Education,
    Unknown,
}

impl From<IpUsageTypeWire> for IpUsageType {
    fn from(wire: IpUsageTypeWire) -> Self {
        match wire {
            IpUsageTypeWire::Residential => Self::Residential,
            IpUsageTypeWire::Cellular => Self::Cellular,
            IpUsageTypeWire::Business => Self::Business,
            IpUsageTypeWire::Hosting => Self::Hosting,
            IpUsageTypeWire::Education => Self::Education,
            IpUsageTypeWire::Unknown => Self::Unknown,
        }
    }
}

fn parse_record(
    response: IpQualityResponse,
    requested_ip: &str,
) -> Result<IpQualityRecord, PortError> {
    let ip = response
        .ip
        .as_deref()
        .map(str::trim)
        .filter(|ip| !ip.is_empty())
        .unwrap_or(requested_ip);
    if ip.parse::<IpAddr>().is_err() {
        return Err(PortError::Failed(
            "IP quality response contains an invalid address".to_owned(),
        ));
    }
    let usage_type = response.usage_type.map_or(IpUsageType::Unknown, Into::into);
    let fraud_score = response.fraud_score.ok_or_else(|| {
        PortError::Failed("IP quality response is missing fraud_score".to_owned())
    })?;
    let mut record = IpQualityRecord::new(
        ip,
        usage_type,
        IpRiskLevel::from_fraud_score(fraud_score),
        response
            .checked_at_epoch_ms
            .unwrap_or_else(|| u64::try_from(Utc::now().timestamp_millis()).unwrap_or(u64::MAX)),
    );
    record.fraud_score = Some(fraud_score);
    record.is_proxy = response.is_proxy;
    record.is_vpn = response.is_vpn;
    record.is_tor = response.is_tor;
    record.is_datacenter = response.is_datacenter || usage_type == IpUsageType::Hosting;
    record.is_abuser = response.is_abuser;
    record.asn = response.asn;
    record.as_organization = response.as_organization;
    record.country_code = response.country_code;
    record.city = response.city;
    record.provider = response.provider;
    Ok(record)
}

async fn probe_record(
    client: HttpClient,
    endpoint: &IpQualityEndpoint,
    ip: &str,
) -> Result<IpQualityRecord, PortError> {
    let mut request = client.get(endpoint.for_ip(ip));
    if let Some(token) = endpoint.token.as_ref() {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|error| PortError::Network(error.to_string()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| PortError::Network(error.to_string()))?;
    if !status.is_success() {
        return Err(PortError::Network(format!(
            "IP quality provider returned HTTP {status}"
        )));
    }
    let response = serde_json::from_str::<IpQualityResponse>(&body)
        .map_err(|error| PortError::Failed(format!("invalid IP quality response JSON: {error}")))?;
    parse_record(response, ip)
}

#[async_trait::async_trait]
impl IpQualityProbePort for HttpIpQualityProbe {
    async fn probe_ip_quality(&self, ip: &str) -> Result<IpQualityRecord, PortError> {
        let ip = ip.trim();
        if ip.is_empty() {
            return Err(PortError::Failed("IP address cannot be empty".to_owned()));
        }
        let endpoint = self.endpoint()?;
        probe_record(self.client.clone(), endpoint, ip).await
    }

    async fn probe_active_ip_quality(&self) -> Result<IpQualityRecord, PortError> {
        Err(PortError::unsupported(
            Capability::Speedtest,
            "active egress address is not owned by the HTTP IP quality adapter",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn assert_record(record: IpQualityRecord) {
        assert_eq!(record.ip, "198.51.100.7");
        assert_eq!(record.usage_type, IpUsageType::Hosting);
        assert_eq!(record.risk_level, IpRiskLevel::High);
        assert_eq!(record.fraud_score, Some(76));
        assert!(
            record.is_proxy
                && record.is_vpn
                && record.is_tor
                && record.is_datacenter
                && record.is_abuser
        );
        assert_eq!(record.asn, Some(64512));
        assert_eq!(record.as_organization.as_deref(), Some("Example AS"));
        assert_eq!(record.country_code.as_deref(), Some("HK"));
        assert_eq!(record.city.as_deref(), Some("Hong Kong"));
        assert_eq!(record.provider.as_deref(), Some("fixture"));
        assert_eq!(record.checked_at_epoch_ms, 1_741_300_000_000);
    }

    #[tokio::test]
    async fn maps_a_successful_response() {
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/quality")
            .match_query("ip=198.51.100.7")
            .match_header("authorization", "Bearer secret")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(
                r#"{
                "ip": "198.51.100.7",
                "usage_type": "hosting",
                "fraud_score": 76,
                "is_proxy": true,
                "is_vpn": true,
                "is_tor": true,
                "is_datacenter": false,
                "is_abuser": true,
                "asn": 64512,
                "as_organization": "Example AS",
                "country_code": "HK",
                "city": "Hong Kong",
                "provider": "fixture",
                "checked_at_epoch_ms": 1741300000000
            }"#,
            )
            .create_async()
            .await;

        let adapter = HttpIpQualityProbe::configured(
            IpQualityEndpoint::new(
                format!("{}/quality", server.url()),
                Some("secret".to_owned()),
            )
            .expect("endpoint"),
            HttpClient::builder()
                .timeout(Duration::from_secs(2))
                .build()
                .expect("client"),
        );
        assert_record(
            adapter
                .probe_ip_quality("198.51.100.7")
                .await
                .expect("record"),
        );
        mock.assert_async().await;
    }

    #[tokio::test]
    async fn non_2xx_is_a_typed_network_failure() {
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/")
            .match_query("ip=198.51.100.7")
            .with_status(503)
            .create_async()
            .await;
        let adapter = HttpIpQualityProbe::configured(
            IpQualityEndpoint::new(server.url(), None).expect("endpoint"),
            HttpClient::builder().build().expect("client"),
        );
        let error = adapter
            .probe_ip_quality("198.51.100.7")
            .await
            .expect_err("failure");
        assert!(matches!(error, PortError::Network(_)));
        mock.assert_async().await;
    }

    #[tokio::test]
    async fn malformed_json_is_a_typed_adapter_failure() {
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/")
            .match_query("ip=198.51.100.7")
            .with_status(200)
            .with_body("not-json")
            .create_async()
            .await;
        let adapter = HttpIpQualityProbe::configured(
            IpQualityEndpoint::new(server.url(), None).expect("endpoint"),
            HttpClient::builder().build().expect("client"),
        );
        let error = adapter
            .probe_ip_quality("198.51.100.7")
            .await
            .expect_err("failure");
        assert!(matches!(error, PortError::Failed(_)));
        mock.assert_async().await;
    }

    #[tokio::test]
    async fn missing_endpoint_is_typed_unsupported() {
        let adapter = HttpIpQualityProbe::unconfigured();
        let error = adapter
            .probe_ip_quality("198.51.100.7")
            .await
            .expect_err("failure");
        assert!(matches!(error, PortError::Unsupported { .. }));
    }

    #[test]
    fn rejects_invalid_and_non_http_endpoints() {
        assert!(IpQualityEndpoint::new("not a url", None).is_err());
        assert!(IpQualityEndpoint::new("ftp://provider.test", None).is_err());
    }
}
