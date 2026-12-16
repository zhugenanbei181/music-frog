//! Drive the mounted App and its real navigation. The fake controls only
//! host observations and receipts, never NSH state or reducers.
use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::dns_hosts::DnsHostsProfile;
use infiltrator_contract::dns_query::DnsRecordType;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<CommandIntent>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }
    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("a UI action must include its rendered owner scope")
    }
    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let mut s = self.snapshot.lock().unwrap();
        assert_eq!(scope, s.core.scope());
        self.submitted.lock().unwrap().push(intent.clone());
        let request_id = RequestId(1);
        match intent {
            CommandIntent::StartCore => {
                s.core.lifecycle = CoreLifecycle::Running;
            }
            CommandIntent::StopCore => {
                s.core.lifecycle = CoreLifecycle::Stopped;
            }
            CommandIntent::QueryDns { .. } => {
                return Ok(CommandResult::Rejected {
                    request_id,
                    failure: Failure::unsupported("Resolver unavailable"),
                });
            }
            CommandIntent::ApplyDnsSettings { patch } => {
                assert_eq!(patch.expected_profile.as_deref(), Some("work"));
                s.dns_hosts.data.as_mut().unwrap().entries = patch.hosts.unwrap();
            }
            _ => panic!("unexpected action"),
        };
        s.revision += 1;
        Ok(CommandResult::Completed { request_id })
    }
}

#[test]
fn lifecycle_and_dns_draft_survive_navigation_resize_poll_and_rejection() {
    let mut s = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("fixture"),
    );
    s.core.identity = Some(CoreIdentity::new(
        EngineId::new("concord").unwrap(),
        CoreInstanceId::new("native").unwrap(),
        Some(CoreVersion::new("0.80").unwrap()),
    ));
    s.core.lifecycle = CoreLifecycle::Stopped;
    s.core.failure = None;
    s.capabilities.entries = vec![CapabilityStatus {
        capability: Capability::CoreLifecycle,
        availability: Availability::Supported,
    }];
    s.dns_hosts = PageData::ready(DnsHostsProfile {
        profile: "work".into(),
        entries: vec![],
        legacy_entries: vec![],
    });
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(s),
        submitted: Mutex::new(Vec::new()),
    });
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("concord · 内核版本 0.80").unwrap();
    app.press("启动内核").unwrap();
    app.wait_for("停止内核").unwrap();
    app.press("停止内核").unwrap();
    app.wait_for("启动内核").unwrap();
    app.press("内核管理").unwrap();
    app.wait_for("检查更新").unwrap();
    app.press("系统设置").unwrap();
    app.wait_for("前往 域名解析").unwrap();
    app.press("前往 域名解析").unwrap();
    app.wait_for("查询 DNS 记录").unwrap();
    app.press("查询 DNS 记录").unwrap();
    app.wait_for("id:dns-query-name").unwrap();
    app.type_text("id:dns-query-name", "example.org").unwrap();
    app.set_viewport(Size {
        width: px(390.),
        height: px(700.),
    })
    .unwrap();
    app.press("AAAA").unwrap();
    app.press("执行查询").unwrap();
    app.wait_for("Resolver unavailable").unwrap();
    app.press("关闭").unwrap();
    app.wait_for("编辑 Hosts 映射").unwrap();
    app.press("编辑 Hosts 映射").unwrap();
    app.wait_for("id:dns-host-domain").unwrap();
    app.type_text("id:dns-host-domain", "work.example").unwrap();
    app.type_text("id:dns-host-address", "192.0.2.1").unwrap();
    app.press("添加映射").unwrap();
    app.wait_for("work.example → 192.0.2.1").unwrap();
    app.set_viewport(Size {
        width: px(1120.),
        height: px(780.),
    })
    .unwrap();
    app.press("应用 Hosts 映射").unwrap();
    app.wait_until("host write", Duration::from_secs(2), |_| {
        owner.submitted.lock().unwrap().len() == 4
    })
    .unwrap();
    let submitted = owner.submitted.lock().unwrap();
    assert_eq!(submitted[0], CommandIntent::StartCore);
    assert_eq!(submitted[1], CommandIntent::StopCore);
    assert!(
        matches!(&submitted[2],CommandIntent::QueryDns{request,..} if request.name=="example.org"&&request.record_type==DnsRecordType::Aaaa)
    );
    assert!(
        matches!(&submitted[3],CommandIntent::ApplyDnsSettings{patch} if patch.expected_hosts.as_ref().is_some_and(Vec::is_empty)&&patch.hosts.as_ref().is_some_and(|h|h[0].domain=="work.example"))
    );
}
