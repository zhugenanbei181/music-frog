use infiltrator_contract::profile_configuration::ProxyProviderSection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyProvidersPayload {
    pub providers: ProxyProviderSection,
}
