//! 0.80 pilot: run real NSH views against a controllable shared owner.
//! Only the owner port is replaced. Navigation, gestures, command wiring,
//! correlation, copy and readback still go through the mounted product.

use infiltrator_contract::android_control::{
    VpnOwnerCoreReadback, VpnOwnerLifecycle, VpnOwnerReadiness, VpnOwnerResourceFact,
    VpnOwnerResourceKind, VpnOwnerResourceState, VpnOwnerSnapshot,
};
use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CoreCapabilityEntry, CoreCapabilityMatrix,
    CoreCapabilityScope, CoreCapabilitySnapshot, CoreOperation, EngineCapabilityDecision,
    HostCapabilityDecision, ProviderOperation,
};
use infiltrator_contract::dns_query::{
    DnsQueryOperation, DnsQueryOperationId, DnsQueryReport, DnsQueryRequest, DnsQueryResponse,
    DnsQuerySnapshot, DnsQuestion, DnsRecord, DnsRecordType,
};
use infiltrator_contract::doctor::DoctorStatus;
use infiltrator_contract::rule_provider_runtime::{RuleProviderId, RuleProviderRevision};
use infiltrator_contract::rule_provider_snapshot::{
    RuleProviderControllerReference, RuleProviderSnapshot,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    DoctorCheckSnapshot, DoctorPageSnapshot, RulesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_contract::vpn::{VpnGeneration, VpnSurfaceObservation};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(3);
// queue_host is a process-wide handoff before mount.
static APP_LANE: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    commands: Sender<Submission>,
}
struct Submission {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    terminal: oneshot::Sender<CommandResult>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("production NSH must carry the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let (terminal, reflected) = oneshot::channel();
        self.commands
            .send(Submission {
                scope,
                intent,
                terminal,
            })
            .map_err(|error| PortError::Failed(error.to_string()))?;
        reflected
            .await
            .map_err(|error| PortError::Failed(error.to_string()))
    }
}

impl Owner {
    fn observe(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
        snapshot.revision += 1;
    }
}

impl Submission {
    fn complete(self) {
        self.terminal
            .send(CommandResult::Completed {
                request_id: RequestId(1),
            })
            .unwrap();
    }

    fn reject(self, failure: Failure) {
        self.terminal
            .send(CommandResult::Rejected {
                request_id: RequestId(1),
                failure,
            })
            .unwrap();
    }
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    calls: Receiver<Submission>,
    scope: CoreScope,
    _lane: MutexGuard<'static, ()>,
}

impl Fixture {
    fn start(snapshot: SurfaceSnapshot) -> Self {
        let lane = APP_LANE.lock().unwrap_or_else(|error| error.into_inner());
        let (commands, calls) = channel();
        let scope = snapshot.core.scope().expect("observed Core scope");
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(snapshot),
            commands,
        });
        queue_host(owner.clone());
        let app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>()))
            .expect("mount NSH product");
        Self {
            app,
            owner,
            calls,
            scope,
            _lane: lane,
        }
    }

    fn see(&mut self, text: &str) {
        self.app
            .wait_until(text, WAIT, |screen| {
                screen.texts().iter().any(|line| line.contains(text))
            })
            .unwrap();
    }

    fn see_at(&mut self, selector: &str, text: &str) {
        self.app
            .wait_until(&format!("{selector} contains {text}"), WAIT, |screen| {
                screen
                    .accessibility(Some(selector))
                    .ok()
                    .flatten()
                    .is_some_and(|node| node.name.contains(text))
            })
            .unwrap();
    }

    fn press(&mut self, selector: &str) {
        self.app.wait_for_within(selector, WAIT).unwrap();
        self.app.press(selector).unwrap();
    }

    fn gone(&mut self, selector: &str) {
        self.app.wait_for_gone(selector, WAIT).unwrap();
    }

    fn take(&self) -> Submission {
        let call = self.calls.recv_timeout(WAIT).expect("one owner command");
        assert_eq!(call.scope.as_ref(), Some(&self.scope));
        call
    }

    fn take_intent(&self, intent: CommandIntent) -> Submission {
        let call = self.take();
        assert_eq!(call.intent, intent);
        call
    }

    fn no_command(&self) {
        assert!(
            self.calls.try_recv().is_err(),
            "unexpected duplicate or write"
        );
    }
}

fn snapshot(host: HostKind) -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        host,
        Failure::unsupported("fixture has no other owner"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("pilot-controls").unwrap(),
        Some(CoreVersion::new("1.19.12").unwrap()),
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 24;
    snapshot.core.failure = None;
    snapshot
}

fn doctor_report(fix_available: bool, detail: &str) -> DoctorPageSnapshot {
    DoctorPageSnapshot {
        overall_healthy: !fix_available,
        last_run: "2026-12-16 14:30".into(),
        checks: vec![DoctorCheckSnapshot {
            id: "ports".into(),
            name: "Controller listening port".into(),
            category: "network".into(),
            state: if fix_available {
                DoctorStatus::Fail
            } else {
                DoctorStatus::Pass
            },
            detail: detail.into(),
            fix_available,
            hint: None,
            kind: None,
            detail_copy_key: None,
        }],
        report_started_at: Some(1),
        report_finished_at: Some(2),
    }
}

#[test]
fn lifecycle_recovery_panel_retries_the_same_repair_and_reads_the_owner_report() {
    let mut observed = snapshot(HostKind::Desktop);
    observed.pages.doctor = PageData {
        status: PageStatus::Empty,
        data: None,
    };
    let mut ux = Fixture::start(observed);
    ux.press("系统设置");
    ux.press("前往 自愈诊断");
    ux.press("id:doctor-diagnose");
    let diagnose = ux.take_intent(CommandIntent::RunDoctorDiagnostics);
    ux.see("正在执行诊断操作");
    assert!(ux.app.press("id:doctor-diagnose").is_err());
    ux.no_command();
    ux.owner.observe(|s| {
        s.pages.doctor = PageData::ready(doctor_report(true, "port owner observed a conflict"));
    });
    diagnose.complete();
    ux.see("port owner observed a conflict");
    ux.see("0/1");

    let repair = CommandIntent::RepairDoctorIssue {
        check_id: "ports".into(),
    };
    ux.press("id:doctor-repair-ports");
    let failed = ux.take_intent(repair.clone());
    let failure = Failure::new(
        ErrorCode::Permission,
        "controller port repair was denied",
        false,
    );
    ux.owner.observe(|s| {
        s.pages.doctor.status = PageStatus::Failed {
            failure: failure.clone(),
        };
    });
    failed.reject(failure);
    ux.see_at("id:doctor-feedback", "controller port repair was denied");
    ux.see("port owner observed a conflict");
    ux.press("id:doctor-retry");
    let retry = ux.take_intent(repair);
    ux.see("port owner observed a conflict");
    ux.see("正在执行诊断操作");
    ux.gone("id:doctor-retry");
    ux.owner.observe(|s| {
        s.pages.doctor = PageData::ready(doctor_report(false, "port owner verified the repair"));
    });
    retry.complete();
    ux.see("port owner verified the repair");
    ux.see("1/1");
    ux.gone("id:doctor-repair-ports");
    ux.no_command();
}

fn query_intent(call: &Submission) -> (DnsQueryOperationId, DnsQueryRequest) {
    let CommandIntent::QueryDns { operation, request } = &call.intent else {
        panic!("expected a scoped QueryDns, got {:?}", call.intent);
    };
    (*operation, request.clone())
}

fn query_report(
    revision: u64,
    operation: DnsQueryOperationId,
    request: DnsQueryRequest,
    records: usize,
) -> DnsQuerySnapshot {
    let response = DnsQueryResponse {
        status: 0,
        questions: vec![DnsQuestion {
            name: request.name.clone(),
            record_type: request.record_type.number(),
            class: 1,
        }],
        truncated: false,
        recursion_desired: true,
        recursion_available: true,
        authenticated_data: false,
        checking_disabled: false,
        answers: (1..=records)
            .map(|n| DnsRecord {
                name: request.name.clone(),
                record_type: request.record_type.number(),
                ttl: 30,
                data: format!("{n} mail{n}.owner.test"),
            })
            .collect(),
        authority: (records > 0)
            .then(|| DnsRecord {
                name: request.name.clone(),
                record_type: 2,
                ttl: 45,
                data: "ns.owner.test".into(),
            })
            .into_iter()
            .collect(),
        additional: (records > 0)
            .then(|| DnsRecord {
                name: "mail1.owner.test".into(),
                record_type: 1,
                ttl: 60,
                data: "192.0.2.19".into(),
            })
            .into_iter()
            .collect(),
    };
    DnsQuerySnapshot {
        revision,
        operation_id: Some(operation),
        report_id: Some(operation),
        operation: DnsQueryOperation::Completed,
        report: Some(DnsQueryReport { request, response }),
        failure: None,
    }
}

#[test]
fn dns_query_details_drives_sections_retry_cancel_and_correlated_readback() {
    let mut observed = snapshot(HostKind::Desktop);
    observed.dns_query = DnsQuerySnapshot::default();
    let mut ux = Fixture::start(observed);
    ux.press("系统设置");
    ux.press("前往 域名解析");
    ux.press("id:dns-query-open");
    ux.app.type_text("id:dns-query-name", "pilot.test").unwrap();
    ux.press("MX");
    ux.press("id:dns-query-cancel");
    ux.gone("id:dns-query-name");
    ux.no_command();

    ux.press("id:dns-query-open");
    ux.press("id:dns-query-run");
    let query = ux.take();
    let (id, request) = query_intent(&query);
    assert_eq!(request.name, "pilot.test");
    assert_eq!(request.record_type, DnsRecordType::Mx);
    ux.see("正在等待控制器 DNS 响应");
    ux.gone("id:dns-query-cancel");
    assert!(ux.app.press("id:dns-query-run").is_err());
    ux.no_command();

    ux.owner.observe(|s| {
        s.dns_query = query_report(
            5,
            id + 99,
            DnsQueryRequest {
                name: "foreign.test".into(),
                record_type: DnsRecordType::Mx,
            },
            1,
        );
        s.pages.dns = PageData::failed(Failure::unsupported("foreign DNS poll was delivered"));
    });
    ux.see("foreign DNS poll was delivered");
    query.complete();
    ux.see("命令已结束，等待关联响应观测");
    assert!(
        !ux.app
            .screen()
            .texts()
            .iter()
            .any(|line| line.contains("foreign.test"))
    );

    ux.owner
        .observe(|s| s.dns_query = query_report(6, id, request.clone(), 9));
    ux.see("本次查询的响应");
    ux.see("QTYPE 15 / QCLASS 1");
    ux.see("TC=false RD=true RA=true AD=false CD=false");
    ux.see("mail1.owner.test");
    ux.press("下一页");
    ux.see("第 2/2 页");
    ux.see("mail9.owner.test");
    ux.press("上一页");
    ux.see("第 1/2 页");
    ux.press("权威");
    ux.see("ns.owner.test");
    ux.press("附加");
    ux.see("192.0.2.19");
    ux.press("答案");

    ux.press("id:dns-query-run");
    let failed = ux.take();
    let (failed_id, failed_request) = query_intent(&failed);
    assert_eq!(failed_request, request);
    assert_ne!(failed_id, id);
    let failure = Failure::new(ErrorCode::Network, "owner resolver timed out", true);
    ux.owner.observe(|s| {
        s.dns_query.revision += 1;
        s.dns_query.operation_id = Some(failed_id);
        s.dns_query.operation = DnsQueryOperation::Failed;
        s.dns_query.failure = Some(failure.clone());
    });
    failed.reject(failure);
    ux.see_at(
        "id:dns-query-status",
        "DNS 查询未能完成：owner resolver timed out",
    );
    ux.see("上次已观测响应（并非新查询结果）");
    ux.see("mail1.owner.test");
    ux.press("重试查询");
    let retry = ux.take();
    let (retry_id, retry_request) = query_intent(&retry);
    assert_eq!(retry_request, request);
    assert_ne!(retry_id, failed_id);
    ux.owner
        .observe(|s| s.dns_query = query_report(8, retry_id, retry_request, 0));
    retry.complete();
    ux.see("DNS 响应状态码：0");
    ux.see("本次查询的响应");
    ux.see("此响应段没有记录");
    assert!(
        !ux.app
            .screen()
            .texts()
            .iter()
            .any(|line| line.contains("mail1.owner.test"))
    );

    ux.press("id:dns-query-run");
    ux.take()
        .reject(Failure::unsupported("owner stopped publishing DNS queries"));
    ux.see("DNS 查询未能完成：owner stopped publishing DNS queries");
    ux.gone("重试查询");
    ux.press("id:dns-query-cancel");
    ux.gone("id:dns-query-status");
    ux.no_command();
}

#[test]
fn settings_tun_permission_checks_consent_only_after_confirm_and_renders_owner_terminal() {
    let mut observed = snapshot(HostKind::Android);
    observed.capabilities.entries.push(CapabilityStatus {
        capability: Capability::VpnService,
        availability: Availability::Supported,
    });
    observed.vpn = VpnSurfaceObservation::from_android_owner(VpnOwnerSnapshot {
        owner_session_id: "android-vpn-pilot".into(),
        revision: 4,
        vpn_generation: VpnGeneration::new(8),
        vpn_state: VpnOwnerLifecycle::PermissionRequired,
        readiness: VpnOwnerReadiness::PermissionRequired,
        resources: [
            VpnOwnerResourceKind::PreparedConfiguration,
            VpnOwnerResourceKind::Worker,
            VpnOwnerResourceKind::TunnelDescriptor,
            VpnOwnerResourceKind::RoutingLease,
        ]
        .into_iter()
        .map(|kind| VpnOwnerResourceFact {
            kind,
            state: VpnOwnerResourceState::Absent,
        })
        .collect(),
        foreground: false,
        mtu: None,
        route_count: 0,
        dns_servers: Vec::new(),
        ipv6: false,
        core: VpnOwnerCoreReadback::Available(observed.core.lifecycle_snapshot()),
    });
    let mut ux = Fixture::start(observed);
    ux.press("系统设置");
    ux.see_at("id:settings-tun-permission-readback", "等待授权");
    ux.press("id:settings-tun-permission-open");
    ux.see("此操作不会启动 VPN");
    ux.no_command();
    ux.press("id:settings-tun-permission-cancel");
    ux.gone("id:settings-tun-permission-confirm");
    ux.no_command();

    ux.press("id:settings-tun-permission-open");
    ux.press("id:settings-tun-permission-confirm");
    let denied = ux.take_intent(CommandIntent::CheckVpnAuthorization);
    ux.gone("id:settings-tun-permission-cancel");
    assert!(ux.app.press("id:settings-tun-permission-open").is_err());
    denied.reject(Failure::new(
        ErrorCode::Permission,
        "Android owner denies consent",
        false,
    ));
    ux.see("VPN 授权检查未通过：Android owner denies consent");
    ux.see("等待授权");

    ux.press("id:settings-tun-permission-open");
    ux.press("id:settings-tun-permission-confirm");
    let approved = ux.take_intent(CommandIntent::CheckVpnAuthorization);
    ux.owner.observe(|s| {
        let mut owner = s.vpn.android_owner().unwrap().clone();
        owner.revision += 1;
        owner.vpn_state = VpnOwnerLifecycle::Stopped;
        owner.readiness = VpnOwnerReadiness::Stopped;
        s.vpn = VpnSurfaceObservation::from_android_owner(owner);
    });
    approved.complete();
    ux.see_at(
        "id:settings-tun-permission-status",
        "Android 服务确认已获 VPN 授权",
    );
    ux.see_at("id:settings-tun-permission-readback", "已停止");

    ux.owner.observe(|s| {
        s.vpn = VpnSurfaceObservation::Unsupported {
            reason: "owner platform has no consent API".into(),
        };
    });
    ux.see("owner platform has no consent API");
    assert!(ux.app.press("id:settings-tun-permission-open").is_err());
    ux.no_command();
}

#[test]
fn settings_tun_permission_desktop_cannot_ask_for_android_consent() {
    let mut ux = Fixture::start(snapshot(HostKind::Desktop));
    ux.press("系统设置");
    ux.see("此宿主不适用 Android VPN 授权检查");
    assert!(ux.app.press("id:settings-tun-permission-open").is_err());
    ux.gone("id:settings-tun-permission-confirm");
    ux.no_command();
}

fn provider_rules(provider: RuleProviderSnapshot) -> RulesPageSnapshot {
    RulesPageSnapshot {
        document: None,
        total_rules: 0,
        default_action: "DIRECT".into(),
        providers: vec![provider],
        rules: Vec::new(),
        tracer: Default::default(),
        mrs_acceleration: Default::default(),
        hit_audit: None,
        rule_publish_limit: 0,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    }
}

#[test]
fn rules_provider_refresh_error_retains_facts_and_retries_only_a_live_inventory() {
    let mut observed = snapshot(HostKind::Desktop);
    let provider = RuleProviderSnapshot {
        name: "pilot-rule-set".into(),
        provider_type: "Rule".into(),
        rule_count: 4,
        behavior: "domain".into(),
        vehicle_type: "HTTP".into(),
        updated_at: "observed before refresh".into(),
        controller: Some(RuleProviderControllerReference {
            id: RuleProviderId::new(EngineId::mihomo(), "pilot-rule-set").unwrap(),
            inventory_revision: RuleProviderRevision::new(1).unwrap(),
        }),
        source_url: None,
        refresh_interval_secs: None,
        cache_fingerprint: None,
    };
    observed.pages.rules = PageData::ready(provider_rules(provider));
    let capability_scope = CoreCapabilityScope::new(
        EngineId::mihomo(),
        observed.core.identity.as_ref().unwrap().version.clone(),
        HostKind::Desktop,
        AdapterRevision::new(1),
    );
    let matrix = CoreCapabilityMatrix::new(
        capability_scope,
        [ProviderOperation::ListRule, ProviderOperation::UpdateRule]
            .map(|operation| {
                CoreCapabilityEntry::new(
                    CoreOperation::Provider(operation),
                    EngineCapabilityDecision::Supported,
                    HostCapabilityDecision::Supported,
                    AdapterCapabilityDecision::Supported,
                )
            })
            .to_vec(),
    )
    .unwrap();
    observed.core_capability_snapshot =
        PageData::ready(CoreCapabilitySnapshot::from_matrix(&matrix));

    let mut ux = Fixture::start(observed);
    ux.press("分流规则");
    ux.press("id:rules-tab-providers");
    ux.see("observed before refresh");
    ux.press("id:rules-provider-refresh");
    ux.see("从当前内核刷新以下规则集：pilot-rule-set");
    ux.owner.observe(|s| {
        let provider = &mut s.pages.rules.data.as_mut().unwrap().providers[0];
        provider.controller.as_mut().unwrap().inventory_revision =
            RuleProviderRevision::new(2).unwrap();
    });
    ux.see("规则集清单已变化");
    assert!(ux.app.press("id:rules-provider-refresh-confirm").is_err());
    ux.press("id:rules-provider-refresh-cancel");
    ux.gone("id:rules-provider-refresh-confirm");
    ux.no_command();

    ux.press("id:rules-provider-refresh");
    ux.press("id:rules-provider-refresh-confirm");
    let failed = ux.take_intent(CommandIntent::RefreshRuleProviders);
    assert!(ux.app.press("id:rules-provider-refresh").is_err());
    ux.no_command();
    failed.reject(Failure::new(
        ErrorCode::Network,
        "provider refresh was refused",
        true,
    ));
    ux.see_at(
        "id:rules-provider-refresh-status",
        "规则集刷新未完成：provider refresh was refused",
    );
    ux.see("observed before refresh");

    ux.press("id:rules-provider-refresh-retry");
    let retry = ux.take_intent(CommandIntent::RefreshRuleProviders);
    ux.gone("id:rules-provider-refresh-retry");
    ux.owner.observe(|s| {
        let provider = &mut s.pages.rules.data.as_mut().unwrap().providers[0];
        provider.rule_count = 7;
        provider.updated_at = "owner refreshed the inventory".into();
        provider.controller.as_mut().unwrap().inventory_revision =
            RuleProviderRevision::new(3).unwrap();
    });
    retry.complete();
    ux.see("内核已完成规则集刷新");
    // The owner's update time and the rule count are separate fields.
    ux.see("owner refreshed the inventory");
    ux.see("7");
    ux.no_command();
}
