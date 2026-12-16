//! Real NSH inputs and keyboard traversal with an entirely offline owner.
//! The fixture accepts no command, so Cancel cannot silently import or switch.
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::platform::{ColorScheme, Idiom, Os};
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(4);
const OPEN: &str = "多渠道导入 (URL / 本地 / 剪贴板)";
const MODAL: &str = "id:profile-import-modal";
const NAME: &str = "id:profile-import-name";
const SOURCE: &str = "id:profile-import-source";
const SOURCE_LABEL: &str = "id:profile-import-source-label";
const CONFIRM: &str = "id:profile-import-confirm";
const CANCEL: &str = "id:profile-import-modal >> 取消";
const ACTIVE: &str = "id:profile-activate-unchanged-fixture";
const URL: &str = "https://profiles.example.test/never-import.yaml";

struct ReadOnlyOwner {
    snapshot: SurfaceSnapshot,
    submissions: AtomicUsize,
}

#[async_trait::async_trait]
impl NshHost for ReadOnlyOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        self.submissions.fetch_add(1, Ordering::SeqCst);
        Err(PortError::Failed(
            "The offline fixture accepts no writes".into(),
        ))
    }
}

fn owner() -> Arc<ReadOnlyOwner> {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("fixture-import-accessibility").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Stopped;
    snapshot.core.failure = None;
    snapshot.core.generation = 1;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: "unchanged-fixture".into(),
            name: "Catalog fixture".into(),
            url: String::new(),
            updated_at: String::new(),
            upload_bytes: None,
            download_bytes: None,
            total_bytes: None,
            is_active: true,
            user_agent: String::new(),
            insecure_skip_verify: false,
            etag: None,
            last_modified: None,
            has_backup: false,
            cron_expression: None,
            auto_update_enabled: false,
            update_interval_hours: None,
            next_update: None,
            auto_reload_core: true,
            filter: Default::default(),
            filter_source: Err(Failure::unsupported("not exercised")),
            write_protection: Default::default(),
        }],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: Default::default(),
    });
    Arc::new(ReadOnlyOwner {
        snapshot,
        submissions: AtomicUsize::new(0),
    })
}

fn assert_field(app: &Headless, selector: &str, value: &str) {
    assert_eq!(
        app.screen().input_field_text(selector).unwrap(),
        Some(value)
    );
}

fn field_label(app: &mut Headless, field: &str, expected: &str) {
    let label = format!("{}-label", field.trim_start_matches("id:"));
    app.wait_until(expected, WAIT, |screen| {
        screen.layout_nodes().iter().any(|node| {
            node.test_id.as_deref() == Some(label.as_str())
                && !node.hidden
                && node
                    .text
                    .as_ref()
                    .is_some_and(|text| text.text.visible_text() == expected)
        })
    })
    .unwrap();
    // This name belongs to the editing control, not only the visible text.
    assert_eq!(
        app.screen()
            .id(&format!("{MODAL} >> label:{expected}"))
            .unwrap(),
        app.screen().id(field).unwrap()
    );
}

fn replay(width: f32, height: f32, color_scheme: ColorScheme) {
    let host = owner();
    queue_host(host.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.environment.color_scheme = color_scheme;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for(ACTIVE).unwrap();
    app.set_viewport(Size {
        width: px(width),
        height: px(height),
    })
    .unwrap();
    assert!(app.screen().selected(ACTIVE).unwrap());

    app.press(OPEN).unwrap();
    app.wait_for(MODAL).unwrap();
    field_label(&mut app, NAME, "配置名称");
    field_label(&mut app, SOURCE, "订阅链接");
    assert!(!app.screen().enabled(CONFIRM).unwrap());

    // Do not focus a field via type_text: test the modal's actual initial
    // focus, Tab to the second field, then Shift+Tab back to the first.
    app.press_key("n").unwrap();
    assert_field(&app, NAME, "n");
    assert_field(&app, SOURCE, "");
    app.press_key("tab").unwrap();
    app.press_key("u").unwrap();
    assert_field(&app, SOURCE, "u");
    app.press_key("backspace").unwrap();
    app.press_key("shift+tab").unwrap();
    app.press_key("s").unwrap();
    assert_field(&app, NAME, "ns");
    app.type_text(SOURCE, URL).unwrap();
    assert_field(&app, SOURCE, URL);
    field_label(&mut app, NAME, "配置名称");
    field_label(&mut app, SOURCE, "订阅链接");
    assert!(app.screen().enabled(CONFIRM).unwrap());

    app.press("id:profile-import-modal >> 从本地文件导入")
        .unwrap();
    field_label(&mut app, SOURCE, "本地 YAML 路径");
    assert_field(&app, SOURCE, "");
    assert_field(&app, NAME, "ns");
    app.type_text(SOURCE, "fixture-only.yaml").unwrap();
    field_label(&mut app, SOURCE, "本地 YAML 路径");
    assert!(app.screen().enabled(CONFIRM).unwrap());

    app.press("id:profile-import-modal >> 从剪贴板导入")
        .unwrap();
    app.wait_for_gone(SOURCE, WAIT).unwrap();
    app.wait_for_gone(SOURCE_LABEL, WAIT).unwrap();
    app.wait_for("确认后将读取系统剪贴板中的内容。").unwrap();
    field_label(&mut app, NAME, "配置名称");
    app.press(CANCEL).unwrap();
    app.wait_for_gone(MODAL, WAIT).unwrap();

    // The owner never saw a command and still selects precisely its one
    // original profile. Reopening cannot reuse the canceled values or channel.
    app.wait_for(ACTIVE).unwrap();
    assert!(app.screen().selected(ACTIVE).unwrap());
    assert_eq!(host.submissions.load(Ordering::SeqCst), 0);
    app.press(OPEN).unwrap();
    app.wait_for(MODAL).unwrap();
    field_label(&mut app, SOURCE, "订阅链接");
    assert_field(&app, NAME, "");
    assert_field(&app, SOURCE, "");
    assert!(!app.screen().enabled(CONFIRM).unwrap());
    app.press(CANCEL).unwrap();
    app.wait_for_gone(MODAL, WAIT).unwrap();
    assert_eq!(host.submissions.load(Ordering::SeqCst), 0);
}

#[test]
fn import_labels_and_tab_focus_follow_the_source_and_cancel_writes_nothing() {
    replay(1180.0, 780.0, ColorScheme::Light);
    replay(720.0, 480.0, ColorScheme::Dark);
}
