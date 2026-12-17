//! Test-only GTK host for the Connections search-and-paint smoke. It mounts the same NSH
//! `App` as the desktop program without opening a Core or product session.
//! Only the private Xvfb runner should launch this synthetic, read-only host.

#[cfg(all(target_os = "linux", feature = "desktop-backend"))]
mod linux {
    use infiltrator_contract::command::{CommandIntent, CommandResult};
    use infiltrator_contract::language::LanguagePreference;
    use infiltrator_contract::surface::HostKind;
    use infiltrator_contract::surface_snapshot::{
        ConnectionSnapshot, ConnectionsPageSnapshot, SurfaceSnapshot,
    };
    use infiltrator_domain::connection_view::display_endpoint;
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

    const AUDIT_NAME: &str = "native-connections-highlight-owner.audit";

    struct ReadOnlyConnections {
        snapshot: SurfaceSnapshot,
        audit: Mutex<File>,
    }

    impl ReadOnlyConnections {
        fn record(&self, event: &[u8]) {
            let wrote = self
                .audit
                .lock()
                .ok()
                .is_some_and(|mut file| file.write_all(event).is_ok());
            if !wrote {
                // It is never valid to claim that nothing was submitted if
                // the fixture cannot account for attempts.
                eprintln!("native Connections fixture lost its mandatory audit");
                process::exit(2);
            }
        }

        fn reject(&self) -> PortError {
            self.record(b"write-rejected\n");
            PortError::Rejected(Failure::unsupported("read-only native Connections fixture"))
        }
    }

    #[async_trait::async_trait]
    impl NshHost for ReadOnlyConnections {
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

    fn connection(id: &str, host: &str, port: &str) -> ConnectionSnapshot {
        ConnectionSnapshot {
            id: id.into(),
            start: "2026-12-16T05:00:00Z".into(),
            destination_host: host.into(),
            host: display_endpoint(host, port),
            process: String::new(),
            rule: String::new(),
            rule_payload: String::new(),
            chain: "DIRECT".into(),
            chains: vec!["DIRECT".into()],
            network: "tcp".into(),
            source_ip: "192.0.2.32".into(),
            source_port: "51000".into(),
            destination_ip: String::new(),
            destination_port: port.into(),
            destination_geo_ip: None,
            destination_ip_asn: String::new(),
            rate_observation: Default::default(),
            upload_bps: 0.0,
            download_bps: 0.0,
            upload_total: 0,
            download_total: 0,
        }
    }

    fn snapshot() -> SurfaceSnapshot {
        let mut state = SurfaceSnapshot::unavailable(
            infiltrator_nsh::SURFACE,
            HostKind::Desktop,
            Failure::unsupported("synthetic Connections fixture; there is no running Core"),
        );
        let owner = CoreInstanceId::new("native-connections-highlight-fixture")
            .unwrap_or_else(|_| process::exit(2));
        state.core.identity = Some(CoreIdentity::new(EngineId::mihomo(), owner, None));
        // Match the mounted endpoint witness; these rows were never sockets.
        state.revision = 1;
        state.core.generation = 1;
        state.core.lifecycle = CoreLifecycle::Running;
        state.core.session_token = Some(SessionToken::new(1));
        state.failure = None;
        state.core.failure = None;
        state.language_settings.preference = Some(LanguagePreference::English);
        let mut original = connection("west-wanted", "前置🧭-west.fixture.test", "8443");
        original.process = "/fixture/privacy-probe/client.exe".into();
        original.rule_payload = "sentinel-hidden-fixture-rule-tail".into();
        state.pages.connections = PageData::ready(ConnectionsPageSnapshot {
            total_connections: 3,
            total_upload_bytes: 0,
            total_download_bytes: 0,
            connections: vec![
                original,
                connection("west-other-port", "west.fixture.test", "9443"),
                connection("east-same-port", "east.fixture.test", "8443"),
            ],
        });
        state
    }

    fn create_audit() -> io::Result<File> {
        use std::env::{var, var_os};
        // Fail closed before any GTK initialization. These are the inherited
        // descriptors from the runner's authenticated private display.
        let port = var("MUSICFROG_CAPTURE_X11_PORT")
            .ok()
            .and_then(|port| port.parse::<u16>().ok());
        let display = port
            .filter(|port| *port > 6000)
            .map(|port| format!("127.0.0.1:{}", port - 6000));
        let descriptors = var("MUSICFROG_CAPTURE_X11_FDS").ok().and_then(|list| {
            list.split(',')
                .map(|fd| fd.parse::<u32>().ok().filter(|fd| *fd > 2))
                .collect::<Option<Vec<_>>>()
        });
        if display.is_none()
            || var("DISPLAY").ok() != display
            || !descriptors.is_some_and(|mut fds| {
                fds.sort_unstable();
                fds.dedup();
                fds.len() == 6
            })
            || var_os("XAUTHORITY").is_none()
        {
            return Err(io::Error::other(
                "use the isolated native Connections runner",
            ));
        }
        let home = var_os("MIHOMO_HOME")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("fixture has no private owner directory"))?
            .canonicalize()?;
        let user_home = var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("fixture has no private home"))?
            .canonicalize()?;
        if home.parent() != user_home.parent()
            || !home.ends_with("product")
            || !user_home.ends_with("home")
        {
            return Err(io::Error::other(
                "fixture home directories are not isolated",
            ));
        }
        let mut file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(home.join(AUDIT_NAME))?;
        file.write_all(b"native-connections-highlight-fixture-v1\n")?;
        Ok(file)
    }

    pub fn main() -> impl Termination {
        let audit = create_audit().unwrap_or_else(|error| {
            eprintln!("native Connections fixture refused: {error}");
            process::exit(2);
        });
        queue_host(Arc::new(ReadOnlyConnections {
            snapshot: snapshot(),
            audit: Mutex::new(audit),
        }));
        run_app(
            AppSource::Rust(Root::of::<infiltrator_nsh::App>()),
            AppOptions {
                title: "NSH test-only Connections fixture".into(),
                app_id: "com.musicfrog.test.native-connections-highlight".into(),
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
    eprintln!("the native Connections fixture requires Linux with the desktop-backend feature");
    ExitCode::from(2)
}
