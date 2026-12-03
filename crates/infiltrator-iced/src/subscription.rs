use crate::admin_server::admin_commands_subscription;
use crate::ime::composition_message;
use crate::state::AppState;
use crate::tray::tray_events_subscription;
use crate::types::app::Route;
use crate::types::message::bus::Message;
use crate::types::runtime::{RuntimeStatus, RuntimeStreamKind, RuntimeStreamState};
use futures_util::StreamExt;
use futures_util::stream::pending;
use iced::event::listen_with;
use iced::futures::channel::mpsc;
use iced::futures::stream::BoxStream;
use iced::system::theme_changes;
use iced::theme::Mode;
use iced::{Subscription, keyboard, stream, window};
use infiltrator_application::connection_application::ConnectionApplication;
use infiltrator_application::runtime_query_application::RuntimeQueryApplication;
use infiltrator_application::system_proxy_application::SystemProxyApplication;
use infiltrator_contract::cadence::RenderCadence;
use infiltrator_contract::shortcuts::KeyModifiers;
use infiltrator_contract::theme::AppearanceMode;
use infiltrator_domain::connection_observation::ObservedConnections;
use infiltrator_ports::host_runtime::HostRuntime;
use infiltrator_ports::runtime_stream::{
    RuntimeStreamEvent, RuntimeStreamTerminal, ScopedRuntimeStreamEvent,
};
use lurker_core_contract::identity::CoreScope;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::{self, sleep};

#[derive(Clone)]
struct RuntimeStreamInput {
    identity: usize,
    scope: CoreScope,
    runtime: RuntimeQueryApplication,
    connections: ConnectionApplication,
    log_level: String,
    shared_logs: bool,
}

#[derive(Clone)]
struct SystemProxyWatchdogInput {
    identity: usize,
    application: SystemProxyApplication,
}

impl Hash for SystemProxyWatchdogInput {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identity.hash(state);
    }
}

impl Hash for RuntimeStreamInput {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identity.hash(state);
        self.scope.identity.hash(state);
        self.scope.generation.hash(state);
        self.scope.session_token.hash(state);
        self.log_level.hash(state);
        self.shared_logs.hash(state);
    }
}

/// Start the three controller streams as one declarative subscription. The
/// identity is tied to the runtime Arc and full core scope, so a stopped or
/// replaced core cancels all old receivers before a new one starts.
pub(crate) fn runtime_streams_subscription(
    runtime: &Arc<dyn HostRuntime>,
    scope: CoreScope,
    log_level: &str,
    shared_logs: bool,
) -> Subscription<Message> {
    let input = RuntimeStreamInput {
        identity: Arc::as_ptr(runtime) as *const () as usize,
        scope,
        runtime: RuntimeQueryApplication::new(
            runtime.core_scope_source(),
            runtime.runtime_stream_port(),
        ),
        connections: ConnectionApplication::new(
            runtime.core_scope_source(),
            runtime.connection_port(),
        ),
        log_level: log_level.to_string(),
        shared_logs,
    };
    Subscription::run_with(input, build_runtime_stream)
}

fn build_runtime_stream(input: &RuntimeStreamInput) -> BoxStream<'static, Message> {
    let input = input.clone();
    let channel = stream::channel(256, move |mut output: mpsc::Sender<Message>| async move {
        loop {
            if !input.shared_logs {
                let _ = output.try_send(stream_state(
                    RuntimeStreamKind::Logs,
                    &input.scope,
                    RuntimeStreamState::Connecting,
                ));
            }
            let _ = output.try_send(stream_state(
                RuntimeStreamKind::Traffic,
                &input.scope,
                RuntimeStreamState::Connecting,
            ));
            let _ = output.try_send(stream_state(
                RuntimeStreamKind::Connections,
                &input.scope,
                RuntimeStreamState::Connecting,
            ));

            let logs = if input.shared_logs {
                Ok(Box::pin(pending()) as BoxStream<'static, ScopedRuntimeStreamEvent<String>>)
            } else {
                input.runtime.logs(Some(input.log_level.clone())).await
            };
            let traffic = input.runtime.traffic().await;
            let connections = input.connections.stream().await;

            let (mut logs, mut traffic, mut connections) = match (logs, traffic, connections) {
                (Ok(logs), Ok(traffic), Ok(connections)) => (logs, traffic, connections),
                (logs, traffic, connections) => {
                    if let Err(error) = logs {
                        let _ = output.try_send(stream_state(
                            RuntimeStreamKind::Logs,
                            &input.scope,
                            RuntimeStreamState::Failed(error.to_string()),
                        ));
                    }
                    if let Err(error) = traffic {
                        let _ = output.try_send(stream_state(
                            RuntimeStreamKind::Traffic,
                            &input.scope,
                            RuntimeStreamState::Failed(error.to_string()),
                        ));
                    }
                    if let Err(error) = connections {
                        let _ = output.try_send(stream_state(
                            RuntimeStreamKind::Connections,
                            &input.scope,
                            RuntimeStreamState::Failed(error.to_string()),
                        ));
                    }
                    sleep(Duration::from_secs(3)).await;
                    continue;
                }
            };

            loop {
                tokio::select! {
                    item = logs.next() => match item {
                        Some(event) => match event.event {
                            RuntimeStreamEvent::Item(line) => {
                                if output.try_send(Message::RuntimeStreamLogReceived(event.scope, line)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Connecting => {
                                if output.try_send(stream_state(RuntimeStreamKind::Logs, &event.scope, RuntimeStreamState::Connecting)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Connected => {
                                if output.try_send(stream_state(RuntimeStreamKind::Logs, &event.scope, RuntimeStreamState::Connected)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Reconnecting(_) => {
                                if output.try_send(stream_state(RuntimeStreamKind::Logs, &event.scope, RuntimeStreamState::Reconnecting)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Terminal(terminal) => {
                                let state = terminal_state(terminal);
                                if output.try_send(stream_state(RuntimeStreamKind::Logs, &event.scope, state)).is_err() { return; }
                                break;
                            }
                        },
                        None => break,
                    },
                    item = traffic.next() => match item {
                        Some(event) => match event.event {
                            RuntimeStreamEvent::Item(data) => {
                                if output
                                    .try_send(Message::RuntimeStreamTrafficReceived(event.scope, data))
                                    .is_err()
                                {
                                    return;
                                }
                            }
                            RuntimeStreamEvent::Connecting => {
                                if output.try_send(stream_state(RuntimeStreamKind::Traffic, &event.scope, RuntimeStreamState::Connecting)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Connected => {
                                if output.try_send(stream_state(RuntimeStreamKind::Traffic, &event.scope, RuntimeStreamState::Connected)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Reconnecting(_) => {
                                if output.try_send(stream_state(RuntimeStreamKind::Traffic, &event.scope, RuntimeStreamState::Reconnecting)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Terminal(terminal) => {
                                let state = terminal_state(terminal);
                                if output.try_send(stream_state(RuntimeStreamKind::Traffic, &event.scope, state)).is_err() { return; }
                                break;
                            }
                        },
                        None => break,
                    },
                    item = connections.next() => match item {
                        Some(event) => match event.event {
                            RuntimeStreamEvent::Item(snapshot) => {
                                if output
                                    .try_send(Message::RuntimeStreamConnectionsReceived(
                                        event.scope,
                                        ObservedConnections::new(
                                            snapshot.snapshot().clone(),
                                            snapshot.instant(),
                                        ),
                                    ))
                                    .is_err()
                                {
                                    return;
                                }
                            }
                            RuntimeStreamEvent::Connecting => {
                                if output.try_send(stream_state(RuntimeStreamKind::Connections, &event.scope, RuntimeStreamState::Connecting)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Connected => {
                                if output.try_send(stream_state(RuntimeStreamKind::Connections, &event.scope, RuntimeStreamState::Connected)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Reconnecting(_) => {
                                if output.try_send(stream_state(RuntimeStreamKind::Connections, &event.scope, RuntimeStreamState::Reconnecting)).is_err() { return; }
                            }
                            RuntimeStreamEvent::Terminal(terminal) => {
                                let state = terminal_state(terminal);
                                if output.try_send(stream_state(RuntimeStreamKind::Connections, &event.scope, state)).is_err() { return; }
                                break;
                            }
                        },
                        None => break,
                    },
                }
            }

            for kind in [
                RuntimeStreamKind::Logs,
                RuntimeStreamKind::Traffic,
                RuntimeStreamKind::Connections,
            ] {
                let _ = output.try_send(stream_state(
                    kind,
                    &input.scope,
                    RuntimeStreamState::Reconnecting,
                ));
            }
            sleep(Duration::from_secs(1)).await;
        }
    });
    Box::pin(channel)
}

fn terminal_state(terminal: RuntimeStreamTerminal) -> RuntimeStreamState {
    match terminal {
        RuntimeStreamTerminal::Cancelled => RuntimeStreamState::Idle,
        RuntimeStreamTerminal::Failed(failure) | RuntimeStreamTerminal::Unsupported(failure) => {
            RuntimeStreamState::Failed(failure.message)
        }
    }
}

pub(crate) fn system_proxy_watchdog_subscription(
    application: &Option<SystemProxyApplication>,
) -> Subscription<Message> {
    let Some(application) = application else {
        return Subscription::none();
    };
    let input = SystemProxyWatchdogInput {
        identity: application.identity(),
        application: application.clone(),
    };
    Subscription::run_with(input, build_system_proxy_watchdog)
}

fn build_system_proxy_watchdog(input: &SystemProxyWatchdogInput) -> BoxStream<'static, Message> {
    let application = input.application.clone();
    let channel = stream::channel(16, move |mut output: mpsc::Sender<Message>| async move {
        let mut interval = time::interval(Duration::from_secs(3));
        loop {
            interval.tick().await;
            let snapshot = application.snapshot().await;
            if output
                .try_send(Message::SystemProxyReconciled(snapshot))
                .is_err()
            {
                return;
            }
        }
    });
    Box::pin(channel)
}

fn stream_state(kind: RuntimeStreamKind, scope: &CoreScope, state: RuntimeStreamState) -> Message {
    Message::RuntimeStreamStateChanged {
        kind,
        scope: scope.clone(),
        state,
    }
}

impl AppState {
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![];

        // 1. Tray Events (neutral channel; only subscribed when a tray is live)
        if let Some(rx) = &self.shell.tray_events {
            subs.push(tray_events_subscription(rx));
        }

        // 1b. Admin host commands (context -> app bridge for the Web UI)
        if let Some(rx) = &self.shell.admin_commands {
            subs.push(admin_commands_subscription(rx));
        }

        // 1c. Shared application surface snapshots. The desktop/mobile
        // composition owns the pump; Iced only drains typed messages.
        if let Some(bridge) = &self.surface_bridge {
            subs.push(bridge.subscription());
        }

        // System proxy ownership is host-side state rather than core stream
        // state. Keep a three-second reconciliation loop even when Mihomo is
        // stopped so a stale desktop proxy can be restored safely.
        if !self.shell.demo {
            subs.push(system_proxy_watchdog_subscription(
                &self.runtime.system_proxy_application,
            ));
        }

        // 2. Scheduled subscription auto-update checks
        subs.push(Subscription::run(|| {
            stream::channel(100, |mut output: mpsc::Sender<Message>| async move {
                let mut sub_interval = time::interval(Duration::from_secs(900));
                loop {
                    sub_interval.tick().await;
                    let _ = output.try_send(Message::TickSubUpdate);
                }
            })
        }));

        // 3. WebDAV scheduling is independent of the core lifecycle: profile
        // files can be synchronized while mihomo is stopped. The persisted
        // interval is part of the subscription identity, so changing it
        // replaces the old timer declaratively.
        if self.profile.webdav_enabled {
            let interval_secs = self
                .profile
                .webdav_sync_interval_mins
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|minutes| *minutes > 0)
                .unwrap_or(60)
                .saturating_mul(60);
            subs.push(Subscription::run_with(interval_secs, |seconds: &u64| {
                let interval = Duration::from_secs(*seconds);
                stream::channel(100, move |mut output: mpsc::Sender<Message>| async move {
                    let mut sync_interval = time::interval(interval);
                    loop {
                        sync_interval.tick().await;
                        let _ = output.try_send(Message::TickWebDavSync);
                    }
                })
            }));
        }
        if let Some(runtime) = self.runtime.runtime.as_ref()
            && matches!(self.runtime.status, RuntimeStatus::Running)
            && let Some(scope) = self.core_lifecycle_snapshot().scope()
        {
            subs.push(runtime_streams_subscription(
                runtime,
                scope,
                &self.diag.log_level,
                self.commands.is_some(),
            ));
        }
        if self.runtime.runtime.is_some()
            && self.shell.current_route.observes_runtime()
            && self.runtime.runtime_auto_refresh
            && matches!(self.runtime.status, RuntimeStatus::Running)
        {
            subs.push(Subscription::run(|| {
                stream::channel(100, |mut output: mpsc::Sender<Message>| async move {
                    let mut refresh_interval = time::interval(Duration::from_millis(2000));
                    loop {
                        refresh_interval.tick().await;
                        let _ = output.try_send(Message::TickRuntimeRefresh);
                    }
                })
            }));
        }

        // 4. 全局键盘订阅：把每一次按下原样转成 `KeyboardChord`，由
        // `update` 对照共享 `ShortcutRegistry` 解析（Command Palette
        // Ctrl+K / Cmd+K、系统代理、TUN、Mini HUD、主题循环），捕获模式下
        // 则作为新的绑定组合键。订阅是纯转发，因此不需要捕获状态。
        subs.push(listen_with(|event, _status, _window| {
            let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
            else {
                return None;
            };
            let key_name = match &key {
                keyboard::Key::Character(character) => character.to_string(),
                keyboard::Key::Named(named) => format!("{named:?}"),
                _ => return None,
            };
            Some(Message::KeyboardChord {
                key: key_name,
                modifiers: KeyModifiers {
                    ctrl: modifiers.control(),
                    shift: modifiers.shift(),
                    alt: modifiers.alt(),
                    meta: modifiers.command(),
                },
            })
        }));

        // 4a. 系统外观订阅：`system` 偏好下即时跟随 OS 明暗切换。
        subs.push(theme_changes().map(|mode| {
            let appearance = AppearanceMode::from_prefers_dark(matches!(mode, Mode::Dark));
            Message::SystemThemeChanged(appearance)
        }));

        // 4b. 窗口尺寸订阅：唯一驱动共享 4 阶响应式投影的来源。窗口拖拽
        // 只影响本地布局，但阶的判定必须走 shared contract，两端一致。
        subs.push(
            window::resize_events()
                .map(|(_id, size)| Message::WindowResized(size.width, size.height)),
        );

        // 4c. 窗口焦点订阅（DUAL-15-08）：唯一驱动共享渲染调步的宿主事实。
        subs.push(window::events().filter_map(|(_id, event)| match event {
            window::Event::Focused => Some(Message::WindowFocusChanged(true)),
            window::Event::Unfocused => Some(Message::WindowFocusChanged(false)),
            _ => None,
        }));

        // 4d. 输入法组合订阅（DUAL-15-11）：把 toolkit 的真实 `InputMethod`
        //     事件映射进共享组合语法。候选框位置由 iced 的 `text_input`
        //     经 `set_ime_cursor_area` 自行携带，shell 只记录会话状态，
        //     组合期间的按键不再被当作全局和弦。
        subs.push(listen_with(|event, _status, _window| {
            composition_message(&event)
        }));

        // 5. 高性能动画订阅：只有正在转场、概览拓扑流动或连接高吞吐脉冲时
        //    才开启帧回调；帧率由共享 `RenderCadence` 决定（前台跟随真实
        //    帧信号，后台 2 FPS）。
        let capture_pending = self.capture_geometry_pending();
        if capture_pending
            || self.shell.animations.is_animating(Instant::now())
            || (self.shell.current_route == Route::Overview
                && self.runtime.traffic_topology.is_flowing())
            || (self.shell.current_route.observes_runtime() && self.diag.connection_pulse_active())
        {
            let cadence = if capture_pending {
                RenderCadence::Active
            } else {
                RenderCadence::from_focused(self.shell.window_focused)
            };
            subs.push(frame_cadence_subscription(cadence));
        }

        Subscription::batch(subs)
    }
}

/// The animation frame tick at the shared cadence (DUAL-15-08): the foreground
/// keeps Iced's real frame signal, the background is a 2 FPS timer, and a
/// suspended host schedules no frames at all.
pub(crate) fn frame_cadence_subscription(cadence: RenderCadence) -> Subscription<Message> {
    use infiltrator_contract::cadence::RenderCadence;
    match cadence {
        RenderCadence::Active => window::frames().map(Message::TickFrame),
        RenderCadence::Background | RenderCadence::Idling => {
            Subscription::run_with(cadence, |cadence: &RenderCadence| {
                let cadence = *cadence;
                stream::channel(4, move |mut output: mpsc::Sender<Message>| async move {
                    let Some(interval) = cadence.frame_interval() else {
                        return;
                    };
                    let mut ticker = time::interval(interval);
                    loop {
                        ticker.tick().await;
                        if output.try_send(Message::TickFrame(Instant::now())).is_err() {
                            break;
                        }
                    }
                })
            })
        }
        RenderCadence::Suspended => Subscription::none(),
    }
}
