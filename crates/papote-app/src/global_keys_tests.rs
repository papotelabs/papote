use super::*;
use std::cell::RefCell;

/// The system, faked: the keys it holds for Papote, and the ones another program holds.
#[derive(Default)]
struct FakeSystem {
    held: RefCell<Vec<Shortcut>>,
    others: Vec<Shortcut>,
    broken: bool,
}

impl Registrar for FakeSystem {
    fn register(&self, key: Shortcut) -> Result<(), RegisterFailure> {
        if self.broken {
            return Err(RegisterFailure::Failed("no message window".into()));
        }
        if self.others.contains(&key) || self.held.borrow().contains(&key) {
            return Err(RegisterFailure::Taken);
        }
        self.held.borrow_mut().push(key);
        Ok(())
    }

    fn unregister(&self, key: Shortcut) -> Result<(), String> {
        self.held.borrow_mut().retain(|k| *k != key);
        Ok(())
    }
}

fn key(binding: &str) -> Shortcut {
    parse_binding(binding).expect("a key")
}

#[test]
fn the_default_key_is_alt_p() {
    assert_eq!(
        parse_binding("Alt+P"),
        Ok(Shortcut::new(Some(Modifiers::ALT), Code::KeyP))
    );
}

#[test]
fn every_modifier_and_named_digit_function_and_punctuation_keys_are_read() {
    let ctrl = if cfg!(target_os = "macos") {
        Modifiers::SUPER | Modifiers::CONTROL
    } else {
        Modifiers::CONTROL
    };
    assert_eq!(
        key("Mod+Ctrl+Alt+Shift+PageDown"),
        Shortcut::new(
            Some(ctrl | Modifiers::ALT | Modifiers::SHIFT),
            Code::PageDown
        )
    );
    assert_eq!(
        key("Alt+F24"),
        Shortcut::new(Some(Modifiers::ALT), Code::F24)
    );
    assert_eq!(
        key("Ctrl+Shift+F3"),
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::F3)
    );
    assert_eq!(
        key("Ctrl+7"),
        Shortcut::new(Some(Modifiers::CONTROL), Code::Digit7)
    );
    assert_eq!(
        key("Alt+Esc"),
        Shortcut::new(Some(Modifiers::ALT), Code::Escape)
    );
    assert_eq!(
        key("Ctrl+`"),
        Shortcut::new(Some(Modifiers::CONTROL), Code::Backquote)
    );
    assert_eq!(
        key("Alt+\\"),
        Shortcut::new(Some(Modifiers::ALT), Code::Backslash)
    );
    assert_eq!(
        key("Alt+Enter"),
        Shortcut::new(Some(Modifiers::ALT), Code::Enter)
    );
    assert_eq!(
        key("alt+shift+p"),
        key("Alt+Shift+P"),
        "case does not matter"
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn mod_is_ctrl_outside_macos() {
    assert_eq!(key("Mod+K"), key("Ctrl+K"));
}

#[test]
fn a_binding_the_system_cannot_hold_says_why() {
    let plus = parse_binding("Ctrl+Plus").expect_err("no such key");
    assert!(plus.contains("\"Plus\""), "{plus}");
    let hyper = parse_binding("Hyper+P").expect_err("no such modifier");
    assert!(hyper.contains("\"Hyper\""), "{hyper}");
    assert!(parse_binding("Alt+F0").is_err());
    assert!(parse_binding("Alt+F25").is_err());
    assert!(parse_binding("").is_err());
    assert!(parse_binding("Alt+").is_err());
    assert!(parse_binding("Alt+é").is_err());
}

#[test]
fn a_key_with_no_mod_ctrl_or_alt_is_refused_and_never_registered() {
    for binding in [
        "A",
        "Enter",
        "Space",
        "Tab",
        "F5",
        "Esc",
        "Shift+A",
        "Shift+Enter",
        "shift+f3",
    ] {
        let why = parse_binding(binding).expect_err(binding);
        assert!(why.contains("Mod, Ctrl or Alt"), "{binding}: {why}");
    }
    let system = FakeSystem::default();
    let keys = GlobalKeys::default();
    assert!(keys.set(&system, "a.b", Some("Enter")).is_err());
    assert!(system.held.borrow().is_empty());
    for binding in ["Mod+Enter", "ctrl+space", "ALT+A"] {
        assert!(parse_binding(binding).is_ok(), "{binding}");
    }
}

#[test]
fn a_key_is_registered_then_moved_then_released() {
    let system = FakeSystem::default();
    let keys = GlobalKeys::default();
    assert_eq!(
        keys.set(&system, "screenshot.capture", Some("Alt+P")),
        Ok(GlobalKeyAnswer::Ok)
    );
    assert_eq!(*system.held.borrow(), [key("Alt+P")]);
    assert_eq!(
        keys.command_of(&key("Alt+P")).as_deref(),
        Some("screenshot.capture")
    );

    assert_eq!(
        keys.set(&system, "screenshot.capture", Some("Ctrl+Shift+S")),
        Ok(GlobalKeyAnswer::Ok)
    );
    assert_eq!(*system.held.borrow(), [key("Ctrl+Shift+S")]);
    assert_eq!(keys.command_of(&key("Alt+P")), None);

    assert_eq!(
        keys.set(&system, "screenshot.capture", None),
        Ok(GlobalKeyAnswer::Ok)
    );
    assert!(system.held.borrow().is_empty());
    assert_eq!(keys.command_of(&key("Ctrl+Shift+S")), None);
}

#[test]
fn asking_again_for_the_held_key_changes_nothing() {
    let system = FakeSystem::default();
    let keys = GlobalKeys::default();
    keys.set(&system, "a.b", Some("Alt+P")).expect("set");
    // A real system would answer "taken" for a second registration of the same key.
    assert_eq!(
        keys.set(&system, "a.b", Some("alt+p")),
        Ok(GlobalKeyAnswer::Ok)
    );
    assert_eq!(system.held.borrow().len(), 1);
    assert_eq!(keys.set(&system, "a.b", None), Ok(GlobalKeyAnswer::Ok));
    assert_eq!(keys.set(&system, "a.b", None), Ok(GlobalKeyAnswer::Ok));
}

#[test]
fn a_key_another_program_holds_is_taken_and_the_old_one_is_released() {
    let system = FakeSystem {
        others: vec![key("Alt+P")],
        ..FakeSystem::default()
    };
    let keys = GlobalKeys::default();
    keys.set(&system, "a.b", Some("Alt+O")).expect("set");
    assert_eq!(
        keys.set(&system, "a.b", Some("Alt+P")),
        Ok(GlobalKeyAnswer::Taken)
    );
    assert!(system.held.borrow().is_empty());
    assert_eq!(keys.command_of(&key("Alt+O")), None);
    assert_eq!(keys.command_of(&key("Alt+P")), None);
}

#[test]
fn two_commands_cannot_share_a_key() {
    let system = FakeSystem::default();
    let keys = GlobalKeys::default();
    keys.set(&system, "first.cmd", Some("Alt+P")).expect("set");
    let why = keys
        .set(&system, "second.cmd", Some("Alt+P"))
        .expect_err("refused");
    assert!(why.contains("first.cmd"), "{why}");
    assert_eq!(keys.command_of(&key("Alt+P")).as_deref(), Some("first.cmd"));
}

#[test]
fn a_bad_binding_or_a_system_failure_is_an_error_not_taken() {
    let keys = GlobalKeys::default();
    assert!(
        keys.set(&FakeSystem::default(), "a.b", Some("Hyper+P"))
            .is_err()
    );
    let broken = FakeSystem {
        broken: true,
        ..FakeSystem::default()
    };
    let why = keys.set(&broken, "a.b", Some("Alt+P")).expect_err("failed");
    assert!(why.contains("no message window"), "{why}");
}

#[test]
fn clearing_releases_every_key_and_forgets_its_command() {
    let system = FakeSystem::default();
    let keys = GlobalKeys::default();
    keys.set(&system, "a.b", Some("Alt+P")).expect("set");
    keys.set(&system, "c.d", Some("Ctrl+Shift+S")).expect("set");
    assert_eq!(keys.clear(&system), Ok(()));
    assert!(system.held.borrow().is_empty());
    assert_eq!(keys.command_of(&key("Alt+P")), None);
    assert_eq!(keys.command_of(&key("Ctrl+Shift+S")), None);
    assert_eq!(keys.clear(&system), Ok(()), "clearing nothing is fine");
}

#[test]
fn a_key_set_again_after_clearing_is_registered_again() {
    let system = FakeSystem::default();
    let keys = GlobalKeys::default();
    keys.set(&system, "a.b", Some("Alt+P")).expect("set");
    keys.clear(&system).expect("clear");
    // Without the clear forgetting it, this would answer Ok without asking the system.
    assert_eq!(
        keys.set(&system, "a.b", Some("Alt+P")),
        Ok(GlobalKeyAnswer::Ok)
    );
    assert_eq!(*system.held.borrow(), [key("Alt+P")]);
    assert_eq!(keys.command_of(&key("Alt+P")).as_deref(), Some("a.b"));
}

#[test]
fn a_dev_build_takes_no_key_and_answers_taken() {
    let keys = GlobalKeys::default();
    assert_eq!(
        keys.set(&LeftToTheRelease, "screenshot.capture", Some("Alt+P")),
        Ok(GlobalKeyAnswer::Taken)
    );
    assert_eq!(keys.command_of(&key("Alt+P")), None);
    assert_eq!(
        keys.set(&LeftToTheRelease, "screenshot.capture", None),
        Ok(GlobalKeyAnswer::Ok)
    );
    assert_eq!(keys.clear(&LeftToTheRelease), Ok(()));
}
