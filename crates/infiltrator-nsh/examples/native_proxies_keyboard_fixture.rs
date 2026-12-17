//! Test-only Linux GTK Proxies window. The real App is backed only by
//! three synthetic members and the shared in-memory preference owner.
//! No product session, Core process, controller, probe, network, or OS writes.

#[cfg(all(target_os = "linux", feature = "desktop-backend"))]
mod linux {
    use infiltrator_application::outbound_application::preferences::OutboundUiPreferencesApplication;
    use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
    use infiltrator_contract::command_output::CommandOutput;
    use infiltrator_contract::language::LanguagePreference;
    use infiltrator_contract::surface::HostKind;
    use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
    use infiltrator_nsh::store::{NshHost, queue_host};
    use infiltrator_nsh::{App, SURFACE};
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
    use lurker_core_contract::lifecycle::CoreLifecycle;
    use lurker_core_contract::outbound::details::{
        OutboundDetailsSnapshot, OutboundDetailsState, OutboundSnapshot,
    };
    use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
    use lurker_core_contract::outbound::inventory::{
        OutboundInventorySnapshot, OutboundInventoryState, OutboundObservationSnapshot,
        OutboundSelectionSet, OutboundSelectionState, SelectionAvailability,
    };
    use lurker_core_contract::outbound::preferences::{
        OutboundFavoriteState, OutboundLayout, OutboundSortOrder, OutboundUiPreferenceIntent,
        OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
    };
    use lurker_core_contract::outbound::probe::OutboundSelectionIntent;
    use lurker_core_contract::page::PageData;
    use lurker_core_contract::session::SessionToken;
    use lurker_core_ports::error::PortError;
    use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};
    use std::fs::{File, OpenOptions, read_link};
    use std::io::{self, Write};
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::PathBuf;
    use std::process::{self, Termination};
    use std::sync::{Arc, Mutex};

    const INITIAL_INVENTORY: u64 = 7;
    const INITIAL_PREFERENCES: u64 = 11;
    const HEADER: &[u8] = b"native-proxies-keyboard-fixture-v1\n";
    const AUDIT: &str = "native-proxies-keyboard-owner.audit";

    struct State {
        observation: OutboundObservationSnapshot,
        phase: u8,
    }

    struct Owner {
        template: SurfaceSnapshot,
        scope: CoreScope,
        state: Mutex<State>,
        preferences: OutboundUiPreferencesApplication,
        audit: Mutex<File>,
    }

    impl Owner {
        fn record(&self, event: &str) {
            if !self
                .audit
                .lock()
                .ok()
                .is_some_and(|mut file| writeln!(file, "{event}").is_ok())
            {
                eprintln!("native Proxies fixture lost its mandatory audit");
                process::exit(2);
            }
        }

        fn reject(&self) -> PortError {
            self.record("reject");
            PortError::Rejected(Failure::unsupported("outside the synthetic Proxies replay"))
        }
    }

    #[async_trait::async_trait]
    impl NshHost for Owner {
        async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
            let state = self.state.lock().map_err(|_| self.reject())?;
            let mut snapshot = self.template.clone();
            snapshot.revision = u64::from(state.phase);
            snapshot.outbound_inventory = PageData::ready(state.observation.inventory().clone());
            snapshot.outbound_details = PageData::ready(state.observation.details().clone());
            snapshot.outbound_ui_preferences = PageData::ready(
                self.preferences
                    .snapshot(&self.scope)
                    .map_err(|_| self.reject())?,
            );
            self.record(&format!("read {}", state.phase));
            Ok(snapshot)
        }

        async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
            Err(self.reject())
        }

        async fn submit_rendered(
            &self,
            rendered: Option<CoreScope>,
            intent: CommandIntent,
        ) -> Result<CommandResult, PortError> {
            if rendered.as_ref() != Some(&self.scope) {
                return Err(self.reject());
            }
            let mut state = self.state.lock().map_err(|_| self.reject())?;
            let (event, output) = match (state.phase, intent) {
                (0, CommandIntent::SelectOutbound { request })
                    if request.collection_id() == &id("relay")
                        && request.intent() == &OutboundSelectionIntent::Select(id("birch"))
                        && request.expected_revision()
                            == state.observation.inventory().revision() =>
                {
                    state.observation = observation(&self.scope, INITIAL_INVENTORY + 1, "birch");
                    (
                        "select birch 7 8",
                        CommandOutput::OutboundInventory(state.observation.inventory().clone()),
                    )
                }
                (phase @ (1 | 2), CommandIntent::ApplyOutboundUiPreference { request }) => {
                    let (desired, revision, event) = if phase == 1 {
                        (
                            OutboundFavoriteState::Pinned,
                            INITIAL_PREFERENCES,
                            "pin birch 11 12",
                        )
                    } else {
                        (
                            OutboundFavoriteState::Unpinned,
                            INITIAL_PREFERENCES + 1,
                            "unpin birch 12 13",
                        )
                    };
                    if request.expected_revision() != SnapshotRevision::new(revision)
                        || request.intent()
                            != &(OutboundUiPreferenceIntent::SetFavorite {
                                outbound_id: id("birch"),
                                state: desired,
                            })
                    {
                        return Err(self.reject());
                    }
                    let readback = self
                        .preferences
                        .apply(&self.scope, &request, &state.observation)
                        .map_err(|_| self.reject())?;
                    (event, CommandOutput::OutboundUiPreferencesApplied(readback))
                }
                _ => return Err(self.reject()),
            };
            state.phase += 1;
            self.record(event);
            Ok(CommandResult::Produced {
                request_id: RequestId(u64::from(state.phase)),
                output: Box::new(output),
            })
        }
    }

    fn id(name: &str) -> OutboundId {
        OutboundId::new(EngineId::concord(), name).expect("valid fixture member")
    }

    fn observation(
        scope: &CoreScope,
        revision: u64,
        selected: &str,
    ) -> OutboundObservationSnapshot {
        let names = [
            ("alder", "Alder fixture"),
            ("birch", "Birch fixture"),
            ("willow", "Willow fixture"),
        ];
        let inventory = OutboundInventorySnapshot::new(
            scope.clone(),
            SnapshotRevision::new(revision),
            OutboundInventoryState::Ready {
                entries: names
                    .into_iter()
                    .map(|(name, label)| OutboundSnapshot {
                        id: id(name),
                        display_name: Some(label.into()),
                    })
                    .collect(),
                collections: vec![OutboundSelectionSet {
                    id: id("relay"),
                    member_ids: ["willow", "alder", "birch"].into_iter().map(id).collect(),
                    availability: SelectionAvailability::Selectable,
                    selection: OutboundSelectionState::Ready {
                        selected: id(selected),
                    },
                    hidden: Default::default(),
                    preferred: Default::default(),
                }],
            },
        )
        .expect("valid synthetic inventory");
        // No addresses, latency, probes or generated live details. The
        // actual disclosure still renders the real field names as unknown.
        let details = OutboundDetailsSnapshot::new(
            scope.clone(),
            SnapshotRevision::new(1),
            OutboundDetailsState::Unknown,
        )
        .expect("a scoped unknown observation");
        OutboundObservationSnapshot::new(inventory, details).expect("one fixture scope")
    }

    fn owner(audit: File) -> Owner {
        let mut template = SurfaceSnapshot::unavailable(
            SURFACE,
            HostKind::Desktop,
            Failure::unsupported("synthetic Proxies fixture"),
        );
        template.failure = None;
        template.core.failure = None;
        template.core.identity = Some(CoreIdentity::new(
            EngineId::concord(),
            CoreInstanceId::new("native-proxies-fixture").expect("fixture identity"),
            None,
        ));
        template.core.generation = 1;
        template.core.session_token = Some(SessionToken::new(1));
        template.core.lifecycle = CoreLifecycle::Running;
        template.language_settings.preference = Some(LanguagePreference::English);
        let scope = template.core.scope().expect("fixture scope");
        let initial = OutboundUiPreferencesSnapshot::new(
            scope.clone(),
            SnapshotRevision::new(INITIAL_PREFERENCES),
            OutboundUiPreferencesValues {
                layout: OutboundLayout::CompactList,
                sort_order: OutboundSortOrder::NameAscending,
                ..Default::default()
            },
        )
        .expect("fixture preferences");
        Owner {
            template,
            state: Mutex::new(State {
                observation: observation(&scope, INITIAL_INVENTORY, "alder"),
                phase: 0,
            }),
            scope,
            preferences: OutboundUiPreferencesApplication::with_initial(initial),
            audit: Mutex::new(audit),
        }
    }

    fn create_audit() -> io::Result<File> {
        use std::env::{var, var_os};
        let display = var("MUSICFROG_CAPTURE_X11_PORT")
            .ok()
            .and_then(|port| port.parse::<u16>().ok())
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
                    && fds.iter().all(|fd| {
                        read_link(format!("/proc/self/fd/{fd}"))
                            .is_ok_and(|path| path.to_string_lossy().starts_with("socket:["))
                    })
            })
            || !var_os("XAUTHORITY").is_some_and(|path| PathBuf::from(path).is_file())
            || var("DBUS_SESSION_BUS_ADDRESS").as_deref() != Ok("disabled:")
            || var("DBUS_SYSTEM_BUS_ADDRESS").as_deref() != Ok("disabled:")
        {
            return Err(io::Error::other("use the sealed native Proxies runner"));
        }
        let runtime_path = |key| -> io::Result<PathBuf> {
            let path = var_os(key)
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::other("missing private fixture directory"))?;
            let canonical = path.canonicalize()?;
            let metadata = canonical.metadata()?;
            if path != canonical || !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0
            {
                return Err(io::Error::other(
                    "fixture directory is not a private plain directory",
                ));
            }
            Ok(canonical)
        };
        let product = runtime_path("MIHOMO_HOME")?;
        let home = runtime_path("HOME")?;
        if product.parent() != home.parent()
            || !product.ends_with("product")
            || !home.ends_with("home")
        {
            return Err(io::Error::other(
                "fixture home directories are not isolated",
            ));
        }
        let mut file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .mode(0o600)
            .open(product.join(AUDIT))?;
        file.write_all(HEADER)?;
        Ok(file)
    }

    pub fn main() -> impl Termination {
        let audit = create_audit().unwrap_or_else(|error| {
            eprintln!("native Proxies fixture refused: {error}");
            process::exit(2);
        });
        queue_host(Arc::new(owner(audit)));
        run_app(
            AppSource::Rust(Root::of::<App>()),
            AppOptions {
                title: "NSH test-only Proxies keyboard fixture".into(),
                app_id: "com.musicfrog.test.native-proxies-keyboard".into(),
                size: (1180, 780),
                ..Default::default()
            },
        )
    }
}

#[cfg(not(all(target_os = "linux", feature = "desktop-backend")))]
use std::process::ExitCode;
#[cfg(all(target_os = "linux", feature = "desktop-backend"))]
use std::process::Termination;

#[cfg(all(target_os = "linux", feature = "desktop-backend"))]
fn main() -> impl Termination {
    linux::main()
}

#[cfg(not(all(target_os = "linux", feature = "desktop-backend")))]
fn main() -> ExitCode {
    eprintln!("native Proxies fixture requires Linux and the desktop backend");
    ExitCode::FAILURE
}
