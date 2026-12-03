//! Demo data fixtures: traffic history, mihomo-style logs, connection
//! snapshots, rules, profiles and the JSON/YAML editor cache contents.

use infiltrator_contract::rule_document::RuleDefinition;
use infiltrator_contract::traffic_waveform::{TrafficSample, TrafficWaveformSnapshot};
use infiltrator_desktop::process_enumerator::{ExtendedProcessInfo, ProcessCategory};
use infiltrator_domain::connection_observation::{
    ConnectionObservationInstant, ObservedConnections,
};
use infiltrator_domain::profiles::ProfileInfo;
use infiltrator_domain::runtime::{Connection, ConnectionMetadata, ConnectionSnapshot};
use std::collections::VecDeque;

/// The instant the demo observed its connections at.
///
/// The demo is a capture surface: a wall clock here would make every frame
/// differ from the last one, so the demo reads one fixed instant and the
/// ages it renders stay reproducible.
const DEMO_OBSERVED_AT: &str = "2026-08-29T15:30:00+08:00";

/// Pair one demo snapshot with the instant the demo observed it at.
pub(super) fn demo_observation(snapshot: ConnectionSnapshot) -> ObservedConnections {
    ObservedConnections::new(
        snapshot,
        ConnectionObservationInstant::observed_at(
            chrono::DateTime::parse_from_rfc3339(DEMO_OBSERVED_AT)
                .expect("demo instant")
                .with_timezone(&chrono::Utc),
        ),
    )
}

/// 60 samples (the app's own history cap and the chart's `max_points`) of a
/// believable wave: up 0.5–4 MB/s, down 1–12 MB/s.
pub(super) fn demo_traffic_history() -> VecDeque<(u64, u64)> {
    const MB: f64 = 1024.0 * 1024.0;
    (0..60u32)
        .map(|i| {
            let up_wave = 0.5 + (f64::from(i) * 0.35).sin().mul_add(0.5, 0.5) * 3.5;
            let down_wave = (f64::from(i) * 0.22 + 1.3)
                .sin()
                .mul_add(0.5, 0.5)
                .mul_add(11.0, 1.0);
            ((up_wave * MB) as u64, (down_wave * MB) as u64)
        })
        .collect()
}

/// The demo history as the shared live-waveform snapshot, so the demo HUD and
/// Overview consume the same shape the live pump publishes (fixture values,
/// never a fabricated live number).
pub(super) fn demo_traffic_waveform() -> TrafficWaveformSnapshot {
    let history = demo_traffic_history();
    TrafficWaveformSnapshot {
        generation: 1,
        revision: history.len() as u64,
        samples: history
            .iter()
            .map(|(up, down)| TrafficSample {
                sampled_at_epoch_ms: None,
                upload_bps: *up as f64,
                download_bps: *down as f64,
            })
            .collect(),
    }
}

/// ~40 mixed mihomo-style log lines (info/warn/error, Chinese included).
pub(super) fn demo_logs() -> VecDeque<String> {
    let lines: &[&str] = &[
        "INFO[0001] Start initial configuration in progress",
        "INFO[0001] MMDB(geoip.metadb) 已加载，包含 320547 条记录",
        "INFO[0002] Level-1 负载均衡已启用",
        "INFO[0002] RESTful API listening at 127.0.0.1:9090",
        "INFO[0003] [TCP] 192.168.1.23:52118 --> www.google.com:443 match DomainSuffix(google.com) using PROXIES[HK-01]",
        "INFO[0004] [UDP] 192.168.1.23:52119 --> 8.8.8.8:53 match Ip CIDR(8.8.8.8/32) using DIRECT-GROUP[DIRECT]",
        "WARN[0006] [TCP] connect error (ZGO): dial tcp 104.21.0.0:36712: i/o timeout",
        "INFO[0007] [TCP] 192.168.1.23:52124 --> api.openai.com:443 match DomainSuffix(openai.com) using AI[US-01]",
        "INFO[0008] [TCP] 192.168.1.23:52130 --> www.youtube.com:443 match DomainKeyword(youtube) using PROXIES[HK-01]",
        "ERROR[0009] DNS 解析失败：resolver default: lookup doh.privatedns.example: server misbehaving",
        "INFO[0010] [TCP] 192.168.1.23:52131 --> github.com:443 match DomainSuffix(github.com) using PROXIES[DMIT]",
        "INFO[0011] external controller 已就绪",
        "WARN[0013] provider 机场订阅 的更新间隔小于推荐值 (24h)",
        "INFO[0014] [TCP] 192.168.1.23:52140 --> cdn.jsdelivr.net:443 match DomainSuffix(jsdelivr.net) using PROXIES[HK-02]",
        "INFO[0015] [TCP] 192.168.1.23:52144 --> mail.qq.com:443 match DomainSuffix(qq.com) using DIRECT-GROUP[DIRECT]",
        "INFO[0016] Sniffer 已启用：对 443 端口执行 TLS 嗅探",
        "INFO[0017] [UDP] 192.168.1.23:52150 --> 1.1.1.1:53 match RuleSet(cn-cidr) using DIRECT-GROUP[DIRECT]",
        "ERROR[0019] 延迟测试失败 (ZGO): context deadline exceeded",
        "INFO[0020] [TCP] 192.168.1.23:52155 --> store.steampowered.com:443 match DomainSuffix(steamcontent.com) using GAMING[JP-02]",
        "INFO[0021] [TCP] 192.168.1.23:52158 --> chat.openai.com:443 match DomainSuffix(openai.com) using AI[US-01]",
        "WARN[0023] TUN 未启用，系统代理模式运行中",
        "INFO[0024] [TCP] 192.168.1.23:52160 --> www.bilibili.com:443 match GeoIP(CN) using DIRECT-GROUP[DIRECT]",
        "INFO[0025] Fake-IP 缓存已持久化 (198.18.0.1/16)",
        "INFO[0026] [TCP] 192.168.1.23:52166 --> api.telegram.org:443 match DomainSuffix(telegram.org) using PROXIES[SG-01]",
        "ERROR[0028] WebDAV 同步失败：401 Unauthorized (请检查账号密码)",
        "INFO[0029] [TCP] 192.168.1.23:52170 --> twitch.tv:443 match DomainSuffix(twitch.tv) using PROXIES[DMIT]",
        "INFO[0030] 规则集 google 更新完成 (785 条)",
        "INFO[0031] [UDP] 192.168.1.23:52175 --> 223.5.5.5:443 match RuleSet(cn-cidr) using DIRECT-GROUP[DIRECT]",
        "INFO[0032] [TCP] 192.168.1.23:52180 --> www.icloud.com:443 match RuleSet(icloud) using DIRECT-GROUP[DIRECT]",
        "WARN[0034] 节点 HK-02 连续 3 次延迟高于 200ms",
        "INFO[0035] [TCP] 192.168.1.23:52188 --> twitter.com:443 match DomainSuffix(twitter.com) using PROXIES[DMIT]",
        "INFO[0036] 内存占用：92.00 MB (上限 0)",
        "INFO[0037] [TCP] 192.168.1.23:52192 --> xiaomi.com:443 match DomainSuffix(xiaomi.com) using DIRECT-GROUP[DIRECT]",
        "INFO[0038] 订阅更新成功：机场订阅 (24h 后自动更新)",
        "INFO[0039] [TCP] 192.168.1.23:52196 --> edge.microsoft.com:443 match DomainSuffix(microsoft.com) using PROXIES[HK-01]",
        "ERROR[0041] 连接中断 (GAMING[JP-02]): connection reset by peer",
        "INFO[0042] 自动重连成功：api.openai.com:443",
        "INFO[0043] [TCP] 192.168.1.23:52200 --> v2ex.com:443 match Match(漏网之鱼) using PROXIES[HK-01]",
        "INFO[0044] 当前出口：HK-01 (148ms)",
        "INFO[0045] 心跳正常，运行时间 02:41:17",
    ];
    lines.iter().map(|s| s.to_string()).collect()
}

/// 10 mixed connection rows (hosts / ports / rules / chains / traffic).
pub(super) fn demo_connections() -> ConnectionSnapshot {
    // (host, port, rule type, rule payload, chain group, exit node, down, up)
    type DemoRow = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        u64,
        u64,
    );
    let rows: [DemoRow; 10] = [
        (
            "www.google.com",
            "443",
            "DomainSuffix",
            "google.com",
            "PROXIES",
            "HK-01",
            48_234_112,
            2_097_152,
        ),
        (
            "api.openai.com",
            "443",
            "DomainSuffix",
            "openai.com",
            "AI",
            "US-01",
            12_884_901,
            6_291_456,
        ),
        (
            "www.youtube.com",
            "443",
            "DomainKeyword",
            "youtube",
            "PROXIES",
            "HK-01",
            335_544_320,
            15_728_640,
        ),
        (
            "github.com",
            "443",
            "DomainSuffix",
            "github.com",
            "PROXIES",
            "DMIT",
            22_020_096,
            4_194_304,
        ),
        (
            "cdn.jsdelivr.net",
            "443",
            "DomainSuffix",
            "jsdelivr.net",
            "PROXIES",
            "HK-02",
            8_388_608,
            1_572_864,
        ),
        (
            "mail.qq.com",
            "443",
            "DomainSuffix",
            "qq.com",
            "DIRECT-GROUP",
            "DIRECT",
            6_291_456,
            2_621_440,
        ),
        (
            "www.bilibili.com",
            "443",
            "GeoIP",
            "CN",
            "DIRECT-GROUP",
            "DIRECT",
            18_874_368,
            3_355_443,
        ),
        (
            "store.steampowered.com",
            "443",
            "DomainSuffix",
            "steamcontent.com",
            "GAMING",
            "JP-02",
            96_468_992,
            8_388_608,
        ),
        (
            "chat.openai.com",
            "443",
            "DomainSuffix",
            "openai.com",
            "AI",
            "SG-01",
            5_242_880,
            1_048_576,
        ),
        (
            "v2ex.com",
            "443",
            "Match",
            "漏网之鱼",
            "PROXIES",
            "HK-01",
            3_145_728,
            786_432,
        ),
    ];

    let connections = rows
        .iter()
        .enumerate()
        .map(
            |(i, (host, port, rule, payload, chain, node, download, upload))| Connection {
                id: format!("demo-conn-{i:03}"),
                metadata: ConnectionMetadata {
                    network: if i % 4 == 3 { "udp" } else { "tcp" }.to_string(),
                    connection_type: if i % 4 == 3 { "UDP" } else { "TLS" }.to_string(),
                    source_ip: "192.168.1.23".to_string(),
                    destination_ip: format!("203.0.113.{}", 10 + i),
                    source_port: format!("{}", 52_100 + i * 7),
                    destination_port: port.to_string(),
                    host: host.to_string(),
                    dns_mode: "fake-ip".to_string(),
                    process_path: if i % 3 == 0 {
                        "/usr/bin/chromium".to_string()
                    } else {
                        String::new()
                    },
                    special_proxy: String::new(),
                    destination_geo_ip: None,
                    destination_ip_asn: String::new(),
                },
                upload: *upload,
                download: *download,
                start: format!(
                    "2026-08-29T15:{:02}:{:02}.000000+08:00",
                    20 + i,
                    (i * 7) % 60
                ),
                rule: rule.to_string(),
                rule_payload: payload.to_string(),
                chains: vec![node.to_string(), chain.to_string()],
            },
        )
        .collect();

    ConnectionSnapshot {
        download_total: 3_758_096_384,
        upload_total: 728_766_464,
        connections,
    }
}

/// 15 rules covering the DOMAIN* / IP-CIDR / GEOIP / RuleSet / MATCH families.
pub(super) fn demo_rules() -> Vec<RuleDefinition> {
    let rules = [
        "DOMAIN-SUFFIX,google.com,PROXIES",
        "DOMAIN-SUFFIX,openai.com,AI",
        "DOMAIN-KEYWORD,youtube,PROXIES",
        "DOMAIN-SUFFIX,telegram.org,PROXIES",
        "DOMAIN-SUFFIX,github.com,PROXIES",
        "DOMAIN-SUFFIX,qq.com,DIRECT",
        "DOMAIN-SUFFIX,bilibili.com,DIRECT",
        "DOMAIN-SUFFIX,xiaomi.com,DIRECT",
        "DOMAIN-SUFFIX,steamcontent.com,GAMING",
        "DOMAIN-SUFFIX,microsoft.com,PROXIES",
        "IP-CIDR,8.8.8.8/32,DIRECT-GROUP,no-resolve",
        "IP-CIDR,192.168.0.0/16,DIRECT,no-resolve",
        "IP-CIDR6,2620:0:2d0:200::7/32,REJECT,no-resolve",
        "GEOIP,CN,DIRECT",
        "MATCH,漏网之鱼",
    ];
    rules
        .into_iter()
        .map(|rule| RuleDefinition {
            rule: rule.to_string(),
            enabled: true,
        })
        .collect()
}

/// 3 profiles: an active subscription, a local file and a standby subscription.
pub(super) fn demo_profiles() -> Vec<ProfileInfo> {
    use chrono::TimeZone;
    let updated = chrono::Utc
        .with_ymd_and_hms(2026, 8, 29, 13, 45, 0)
        .unwrap();
    vec![
        ProfileInfo {
            name: "机场订阅".to_string(),
            path: "/home/demo/.config/musicfrog-infiltrator/profiles/机场订阅.yaml".to_string(),
            active: true,
            controller_url: None,
            controller_changed: None,
            subscription_url: Some(
                "https://sub.example.com/api/v1/client/subscribe?token=demo-token".to_string(),
            ),
            auto_update_enabled: true,
            update_interval_hours: Some(24),
            last_updated: Some(updated),
            next_update: Some(updated + chrono::Duration::hours(24)),
            // subscription-userinfo fixture: 88.75 GiB of 300 GiB used, expiring 2027-07-17.
            traffic_upload: Some(1_164_153_320),
            traffic_download: Some(94_225_183_607),
            traffic_total: Some(322_122_547_200),
            expire_at: Some(1_811_395_200),
            ..Default::default()
        },
        ProfileInfo {
            name: "本地配置".to_string(),
            path: "/home/demo/.config/musicfrog-infiltrator/profiles/本地配置.yaml".to_string(),
            active: false,
            controller_url: None,
            controller_changed: None,
            subscription_url: None,
            auto_update_enabled: false,
            update_interval_hours: None,
            last_updated: Some(updated),
            next_update: None,
            traffic_upload: None,
            traffic_download: None,
            traffic_total: None,
            expire_at: None,
            ..Default::default()
        },
        ProfileInfo {
            name: "备用线路".to_string(),
            path: "/home/demo/.config/musicfrog-infiltrator/profiles/备用线路.yaml".to_string(),
            active: false,
            controller_url: None,
            controller_changed: None,
            subscription_url: Some("https://backup.example.com/link/demo".to_string()),
            auto_update_enabled: false,
            update_interval_hours: Some(12),
            last_updated: Some(updated),
            next_update: None,
            traffic_upload: None,
            traffic_download: None,
            traffic_total: None,
            expire_at: None,
            ..Default::default()
        },
    ]
}

pub(super) fn rule_providers_json_fixture() -> String {
    [
        "{",
        "  \"reject\": { \"type\": \"classical\", \"behavior\": \"domain\", \"vehicleType\": \"HTTP\", \"ruleCount\": 52345, \"updatedAt\": \"2026-08-29T12:00:00.000000+08:00\" },",
        "  \"icloud\": { \"type\": \"classical\", \"behavior\": \"domain\", \"vehicleType\": \"HTTP\", \"ruleCount\": 1482, \"updatedAt\": \"2026-08-29T12:00:00.000000+08:00\" },",
        "  \"google\": { \"type\": \"classical\", \"behavior\": \"domain\", \"vehicleType\": \"HTTP\", \"ruleCount\": 785, \"updatedAt\": \"2026-08-29T12:00:00.000000+08:00\" },",
        "  \"cn-cidr\": { \"type\": \"classical\", \"behavior\": \"ipcidr\", \"vehicleType\": \"HTTP\", \"ruleCount\": 9412, \"updatedAt\": \"2026-08-29T12:00:00.000000+08:00\" }",
        "}",
    ]
    .join("\n")
}

pub(super) fn proxy_providers_json_fixture() -> String {
    [
        "{",
        "  \"机场订阅\": { \"type\": \"proxy\", \"vehicleType\": \"HTTP\", \"updatedAt\": \"2026-08-29T13:45:00.000000+08:00\", \"proxies\": 7 }",
        "}",
    ]
    .join("\n")
}

pub(super) fn sniffer_json_fixture() -> String {
    [
        "{",
        "  \"enable\": true,",
        "  \"parse-pure-ip\": true,",
        "  \"override-destination\": true,",
        "  \"sniff\": {",
        "    \"TLS\": { \"ports\": [443, 8443] },",
        "    \"HTTP\": { \"ports\": [80, \"8080-8880\"] },",
        "    \"QUIC\": { \"ports\": [443, 8443] }",
        "  }",
        "}",
    ]
    .join("\n")
}

pub(super) fn dns_json_fixture() -> String {
    [
        "{",
        "  \"enable\": true,",
        "  \"ipv6\": true,",
        "  \"cache\": true,",
        "  \"use-hosts\": true,",
        "  \"use-system-hosts\": true,",
        "  \"enhanced-mode\": \"fake-ip\",",
        "  \"fake-ip-range\": \"198.18.0.1/16\",",
        "  \"nameserver\": [\"223.5.5.5\", \"119.29.29.29\", \"https://doh.pub/dns-query\"],",
        "  \"fallback\": [\"8.8.8.8\", \"1.1.1.1\"]",
        "}",
    ]
    .join("\n")
}

pub(super) fn fake_ip_json_fixture() -> String {
    [
        "{",
        "  \"fake-ip-range\": \"198.18.0.1/16\",",
        "  \"fake-ip-filter\": [\"*.lan\", \"*.local\"],",
        "  \"store-fake-ip\": true",
        "}",
    ]
    .join("\n")
}

pub(super) fn tun_json_fixture() -> String {
    [
        "{",
        "  \"enable\": false,",
        "  \"stack\": \"gvisor\",",
        "  \"mtu\": 9001,",
        "  \"dns-hijack\": [\"any:53\"],",
        "  \"auto-route\": true,",
        "  \"auto-detect-interface\": true,",
        "  \"strict-route\": false",
        "}",
    ]
    .join("\n")
}

pub(super) fn profile_yaml_fixture() -> String {
    [
        "# Ice 演示配置 (demo fixture)",
        "mixed-port: 7890",
        "allow-lan: false",
        "mode: rule",
        "log-level: info",
        "external-controller: 127.0.0.1:9090",
        "",
        "proxies:",
        "  - name: \"HK-01\"",
        "    type: ss",
        "    server: hk-iepl-01.example.com",
        "    port: 8443",
        "    cipher: aes-256-gcm",
        "    password: \"demo-password\"",
        "    udp: true",
        "",
        "proxy-groups:",
        "  - name: \"PROXIES\"",
        "    type: select",
        "    proxies:",
        "      - HK-01",
        "      - DMIT",
        "      - AUTO",
        "",
        "rules:",
        "  - DOMAIN-SUFFIX,google.com,PROXIES",
        "  - GEOIP,CN,DIRECT",
        "  - MATCH,漏网之鱼",
        "",
    ]
    .join("\n")
}

/// The process grid of the App Routing page.
///
/// The demo never enumerates the host's processes, so the policy editor
/// renders a small believable grid instead of an empty page.
pub(super) fn demo_app_routing_processes() -> Vec<ExtendedProcessInfo> {
    vec![
        ExtendedProcessInfo {
            pid: 1001,
            ppid: None,
            name: "chrome".to_string(),
            display_name: "Google Chrome".to_string(),
            canonical_name: "chrome".to_string(),
            binary_path: Some("/usr/bin/chrome".to_string()),
            is_system: false,
            category: ProcessCategory::Browser,
            icon_hint: Some("browser".to_string()),
            memory_bytes: 512 * 1024 * 1024,
            total_memory_bytes: 512 * 1024 * 1024,
            child_pids: vec![],
        },
        ExtendedProcessInfo {
            pid: 2002,
            ppid: None,
            name: "code".to_string(),
            display_name: "Visual Studio Code".to_string(),
            canonical_name: "code".to_string(),
            binary_path: Some("/usr/bin/code".to_string()),
            is_system: false,
            category: ProcessCategory::Developer,
            icon_hint: Some("editor".to_string()),
            memory_bytes: 256 * 1024 * 1024,
            total_memory_bytes: 256 * 1024 * 1024,
            child_pids: vec![],
        },
        ExtendedProcessInfo {
            pid: 3003,
            ppid: None,
            name: "telegram".to_string(),
            display_name: "Telegram".to_string(),
            canonical_name: "telegram".to_string(),
            binary_path: Some("/usr/bin/telegram".to_string()),
            is_system: false,
            category: ProcessCategory::Communication,
            icon_hint: None,
            memory_bytes: 128 * 1024 * 1024,
            total_memory_bytes: 128 * 1024 * 1024,
            child_pids: vec![],
        },
    ]
}
