//! Test-only GTK host for the Rules search smoke. It mounts the same NSH
//! `App` as the desktop program without opening a Core or product session.
//! Only the private Xvfb runner should launch this synthetic, read-only host.

#[cfg(all(target_os = "linux", feature = "desktop-backend"))]
mod linux {
    use infiltrator_contract::command::{CommandIntent, CommandResult};
    use infiltrator_contract::language::LanguagePreference;
    use infiltrator_contract::rule_snapshot::RuleSnapshot;
    use infiltrator_contract::surface::HostKind;
    use infiltrator_contract::surface_snapshot::{RulesPageSnapshot, SurfaceSnapshot};
    use infiltrator_nsh::store::{NshHost, queue_host};
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
    use lurker_core_contract::lifecycle::CoreLifecycle;
    use lurker_core_contract::page::PageData;
    use lurker_core_contract::session::SessionToken;
    use lurker_core_ports::error::PortError;
    use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};
    use std::fs::{File, OpenOptions};
    use std::io::{self, Write};
    use std::path::PathBuf;
    use std::process::{self, Termination};
    use std::sync::{Arc, Mutex};

    const AUDIT_NAME: &str = "native-rules-search-owner.audit";

    struct ReadOnlyRules {
        snapshot: SurfaceSnapshot,
        audit: Mutex<File>,
    }

    impl ReadOnlyRules {
        fn record(&self, event: &[u8]) {
            let wrote = self
                .audit
                .lock()
                .ok()
                .is_some_and(|mut file| file.write_all(event).is_ok());
            if !wrote {
                // It is never valid to claim that nothing was submitted if
                // the fixture cannot account for attempts.
                eprintln!("native Rules fixture lost its mandatory audit");
                process::exit(2);
            }
        }

        fn reject(&self) -> PortError {
            self.record(b"write-rejected\n");
            PortError::Rejected(Failure::unsupported("read-only native Rules fixture"))
        }
    }

    #[async_trait::async_trait]
    impl NshHost for ReadOnlyRules {
        async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
            self.record(b"read\n");
            Ok(self.snapshot.clone())
        }

        async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
            Err(self.reject())
        }

        async fn submit_rendered(
            &self,
            _: Option<CoreScope>,
            _: CommandIntent,
        ) -> Result<CommandResult, PortError> {
            Err(self.reject())
        }
    }

    fn rule(id: usize, raw: &str, kind: &str, payload: &str, proxy: &str) -> RuleSnapshot {
        RuleSnapshot {
            id,
            raw: raw.into(),
            rule_type: kind.into(),
            payload: payload.into(),
            proxy: proxy.into(),
            is_enabled: true,
            ..Default::default()
        }
    }

    fn snapshot() -> SurfaceSnapshot {
        let mut state = SurfaceSnapshot::unavailable(
            infiltrator_nsh::SURFACE,
            HostKind::Desktop,
            Failure::unsupported("synthetic Rules fixture; there is no running Core"),
        );
        let owner =
            CoreInstanceId::new("native-rules-search-fixture").unwrap_or_else(|_| process::exit(2));
        state.core.identity = Some(CoreIdentity::new(EngineId::mihomo(), owner, None));
        // A synthetic loaded read model, not the state of a process.
        state.core.lifecycle = CoreLifecycle::Running;
        state.core.session_token = Some(SessionToken::new(1));
        state.core.failure = None;
        state.language_settings.preference = Some(LanguagePreference::English);
        state.pages.rules = PageData::ready(RulesPageSnapshot {
            document: None,
            total_rules: 3,
            default_action: "DIRECT".into(),
            providers: Vec::new(),
            rules: vec![
                rule(
                    1,
                    "DOMAIN-SUFFIX,juniper.test,DIRECT",
                    "DOMAIN-SUFFIX",
                    "juniper.test",
                    "DIRECT",
                ),
                rule(
                    2,
                    "DOMAIN,redwood.test,REJECT",
                    "DOMAIN",
                    "redwood.test",
                    "REJECT",
                ),
                rule(
                    3,
                    "RULE-SET,willow-fixture,FORWARD,no-resolve",
                    "RULE-SET",
                    "willow-fixture",
                    "FORWARD",
                ),
            ],
            tracer: Default::default(),
            mrs_acceleration: Default::default(),
            hit_audit: None,
            rule_publish_limit: 3,
            provider_cache: Default::default(),
            etag_support: Default::default(),
            json_documents: Vec::new(),
        });
        state
    }

    fn create_audit() -> io::Result<File> {
        use std::env::{var, var_os};
        // This program is not a demo mode. Refuse accidental launches on a
        // normal desktop before taking any action (even with synthetic data).
        if !var("DISPLAY").is_ok_and(|value| value.starts_with("127.0.0.1:"))
            || var_os("MUSICFROG_CAPTURE_X11_FDS").is_none()
            || var_os("MUSICFROG_CAPTURE_X11_PORT").is_none()
        {
            return Err(io::Error::other(
                "use the isolated native Rules smoke runner",
            ));
        }
        let home = var_os("MIHOMO_HOME")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("fixture has no private home"))?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(home.join(AUDIT_NAME))?;
        file.write_all(b"native-rules-search-fixture-v1\n")?;
        Ok(file)
    }

    pub fn main() -> impl Termination {
        let audit = create_audit().unwrap_or_else(|error| {
            eprintln!("native Rules fixture refused: {error}");
            process::exit(2);
        });
        queue_host(Arc::new(ReadOnlyRules {
            snapshot: snapshot(),
            audit: Mutex::new(audit),
        }));
        run_app(
            AppSource::Rust(Root::of::<infiltrator_nsh::App>()),
            AppOptions {
                title: "NSH test-only Rules fixture".into(),
                app_id: "com.musicfrog.test.native-rules-search".into(),
                size: (1180, 780),
                ..Default::default()
            },
        )
    }
}

#[cfg(all(target_os = "linux", feature = "desktop-backend"))]
use std::process::Termination;

#[cfg(all(target_os = "linux", feature = "desktop-backend"))]
fn main() -> impl Termination {
    linux::main()
}

#[cfg(not(all(target_os = "linux", feature = "desktop-backend")))]
use std::process::ExitCode;

#[cfg(not(all(target_os = "linux", feature = "desktop-backend")))]
fn main() -> ExitCode {
    eprintln!("the native Rules fixture requires Linux with the desktop-backend feature");
    ExitCode::from(2)
}
