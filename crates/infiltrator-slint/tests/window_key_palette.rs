//! test-intent: behavior

use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::window_chrome::WindowChrome;
use infiltrator_slint::surface::harness::{SurfaceHarness, SurfaceOutcome};
use lurker_core_contract::error::Failure;
use slint::platform::{Key, WindowEvent, update_timers_and_animations};
use slint::{ComponentHandle, PhysicalSize, SharedString, Window};

#[test]
fn window_ctrl_k_opens_the_palette_without_dispatching_an_owner_command() {
    for width in [1180, 720] {
        let (surface, fixture) = surface_window(width);
        let app = surface.window();
        let window = app.window();
        no_owner(surface.drive_window(|_| {
            key(window, "k");
            chord(window, &[Key::Control, Key::Shift], "K");
            chord(window, &[Key::Control, Key::Alt], "p");
            window.dispatch_event(WindowEvent::KeyPressed {
                text: Key::Control.into(),
            });
            window.dispatch_event(WindowEvent::KeyPressRepeated { text: "k".into() });
            window.dispatch_event(WindowEvent::KeyReleased {
                text: Key::Control.into(),
            });
        }));
        assert_eq!(app.get_page(), "Home", "nonmatching chords at {width}px");

        // One cold window, one with ordinary navigation focus: no input
        // capture hook or programmatic page change stands in for the chord.
        if width == 720 {
            key(window, Key::Tab);
        }
        no_owner(surface.drive_window(|_| chord(window, &[Key::Control], "k")));
        assert_eq!(app.get_page(), "ShellWorkbench", "Ctrl+K at {width}px");
        window.take_snapshot().unwrap();
        assert!(surface.workbench_item("shell-command-palette").is_some());
        // The retained owner preview is usable immediately: type straight
        // into the real query, without a click, Tab, or another owner poll.
        no_owner(surface.drive_window(|_| key(window, "p")));
        assert_eq!(app.get_workbench_draft(), "p");
        surface.publish_snapshot(fixture);
        window.take_snapshot().unwrap();
        no_owner(surface.drive_window(|_| key(window, "r")));
        assert_eq!(app.get_workbench_draft(), "pr");
    }
}

#[test]
fn window_ctrl_k_leaves_search_and_editor_input_in_control() {
    let (surface, _) = surface_window(1180);
    let app = surface.window();
    let window = app.window();

    // These are the ordinary Rules search, script draft, and true multiline
    // YAML Override editor. Tab and type through the Window, never set a draft
    // behind the field or call the abstract keyboard dispatcher.
    for (page, read) in [
        (
            "Rules",
            Box::new(|| app.get_rule_search()) as Box<dyn Fn() -> SharedString>,
        ),
        ("Editor", Box::new(|| app.get_workbench_draft())),
        ("Overrides", Box::new(|| app.get_override_body())),
    ] {
        surface.open_page(page);
        window.take_snapshot().unwrap();
        no_owner(surface.drive_window(|_| {
            focus_and_type(window, &read, "a");
            chord(window, &[Key::Control], "k");
            assert_eq!(app.get_page(), page);
            assert_eq!(read(), "a", "Ctrl+K changed the draft in {page}");
            // Standard selection/editing must still reach the focused field.
            chord(window, &[Key::Control], "a");
            key(window, "b");
            if page == "Overrides" {
                key(window, Key::Return);
                key(window, "c");
            }
        }));
        let expected = if page == "Overrides" { "b\nc" } else { "b" };
        assert_eq!(read(), expected, "the field lost focus in {page}");
    }
}

fn surface_window(width: u32) -> (SurfaceHarness, SurfaceSnapshot) {
    let surface = SurfaceHarness::new(None).unwrap();
    let app = surface.window();
    let window = app.window();
    // Render the same desktop title strip the product's desktop host installs.
    app.set_desktop_title_bar_units(WindowChrome::FRAMELESS.chrome_height_px() as i32);
    app.show().unwrap();
    window.set_size(PhysicalSize::new(width, 740));
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    let mut fixture = SurfaceSnapshot::unavailable(
        SurfaceKind::SlintDesktop,
        HostKind::Desktop,
        Failure::unsupported("the keyboard fixture never runs a Core"),
    );
    fixture.language_settings.preference = Some(LanguagePreference::English);
    surface.publish_snapshot(fixture.clone());
    update_timers_and_animations();
    window.take_snapshot().unwrap();
    assert_eq!(app.get_page(), "Home");
    (surface, fixture)
}

fn focus_and_type(window: &Window, read: impl Fn() -> SharedString, text: &str) {
    assert_eq!(read(), "");
    for _ in 0..32 {
        key(window, Key::Tab);
        key(window, text);
        if read() == text {
            return;
        }
    }
    panic!("the mounted field did not receive the keyboard");
}

fn no_owner(outcome: SurfaceOutcome) {
    assert!(
        matches!(&outcome, SurfaceOutcome::Dispatched(actions) if actions.is_empty()),
        "opening and searching the preview must not run an owner command: {outcome:?}"
    );
}

fn key(window: &Window, text: impl Into<SharedString>) {
    let text = text.into();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
    update_timers_and_animations();
}

fn chord(window: &Window, modifiers: &[Key], text: &str) {
    for modifier in modifiers {
        window.dispatch_event(WindowEvent::KeyPressed {
            text: (*modifier).into(),
        });
    }
    key(window, text);
    for modifier in modifiers.iter().rev() {
        window.dispatch_event(WindowEvent::KeyReleased {
            text: (*modifier).into(),
        });
    }
}
