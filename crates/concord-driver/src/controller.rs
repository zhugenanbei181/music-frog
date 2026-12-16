//! A fresh secret and a fixed numeric loopback address per activation.

use crate::profile::ManagedProfile;
use crate::{VERSION, hex, invalid_state};
use lurker_core_contract::identity::CoreVersion;
use lurker_core_ports::error::PortError;
use reqwest::redirect::Policy;
use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use serde_json::Value;
use std::net::SocketAddr;
use std::time::Duration;

pub(super) struct Controller {
    address: SocketAddr,
    secret: String,
    client: Client,
}

impl Controller {
    pub(super) fn new(address: SocketAddr) -> Result<Self, PortError> {
        if !address.ip().is_loopback() || address.port() == 0 {
            return Err(invalid_state(
                "Concord requires a fixed loopback controller",
            ));
        }
        let mut bytes = [0_u8; 32];
        getrandom::fill(&mut bytes)
            .map_err(|_| PortError::Failed("Concord controller randomness unavailable".into()))?;
        let secret = hex(&bytes);
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(3))
            .build()
            .map_err(|_| PortError::Failed("cannot construct Concord controller client".into()))?;
        Ok(Self {
            address,
            secret,
            client,
        })
    }

    pub(super) fn endpoint(&self) -> String {
        format!("http://{}", self.address)
    }

    pub(super) fn render(&self, profile: &ManagedProfile) -> Result<String, PortError> {
        profile.render(self.address, &self.secret)
    }

    fn request(&self, method: Method, path: &[&str]) -> Result<RequestBuilder, PortError> {
        let mut url =
            Url::parse(&self.endpoint()).map_err(|_| invalid_state("invalid Concord address"))?;
        if path
            .iter()
            .any(|segment| matches!(*segment, "" | "." | ".."))
        {
            return Err(invalid_state("invalid Concord controller resource"));
        }
        url.path_segments_mut()
            .map_err(|_| invalid_state("invalid Concord URL"))?
            .pop_if_empty()
            .extend(path);
        Ok(self.client.request(method, url).bearer_auth(&self.secret))
    }

    pub(super) async fn read(&self, path: &str, limit: usize) -> Result<Value, PortError> {
        let mut response = self
            .request(Method::GET, &[path])?
            .send()
            .await
            .map_err(|_| controller_unavailable())?;
        if response.status() != StatusCode::OK {
            return Err(unexpected(response.status()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| controller_unavailable())?
        {
            if chunk.len() > limit - body.len() {
                return Err(invalid_state("oversize Concord response"));
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| invalid_state("invalid Concord response"))
    }

    pub(super) async fn write(
        &self,
        method: Method,
        path: &[&str],
        body: Value,
    ) -> Result<(), PortError> {
        let response = self
            .request(method, path)?
            .json(&body)
            .send()
            .await
            .map_err(|_| controller_unavailable())?;
        if response.status() == StatusCode::NO_CONTENT {
            Ok(())
        } else {
            Err(unexpected(response.status()))
        }
    }

    pub(super) async fn version(&self) -> Result<CoreVersion, PortError> {
        let payload = self.read("version", 4096).await?;
        if payload["meta"] != true || payload["version"] != VERSION {
            return Err(invalid_state("Concord controller version mismatch"));
        }
        CoreVersion::new(VERSION).map_err(|_| invalid_state("invalid Concord version"))
    }
}

fn controller_unavailable() -> PortError {
    PortError::Network("Concord loopback controller unavailable".into())
}

fn unexpected(status: StatusCode) -> PortError {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            PortError::PermissionDenied("Concord controller rejected its owner".into())
        }
        _ => PortError::Network(format!(
            "Concord controller returned HTTP {}",
            status.as_u16()
        )),
    }
}
