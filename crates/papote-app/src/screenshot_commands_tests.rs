use super::*;
use global_hotkey::hotkey::{Code, HotKey};
use serde_json::json;

fn shot() -> Shot {
    Shot {
        png: vec![0x89, b'P', b'N', b'G'],
        width: 2560,
        height: 1440,
        scale: 1.5,
    }
}

#[test]
fn a_held_capture_is_described_then_taken_once() {
    let captures = Captures::default();
    let now = Instant::now();
    let info = hold(&captures, Ok(shot()), now).expect("held");
    assert_eq!((info.width, info.height, info.scale), (2560, 1440, 1.5));
    assert_eq!(captures.take(&info.handle, now), Some(shot()));
    assert_eq!(captures.take(&info.handle, now), None);
}

#[test]
fn a_system_that_cannot_capture_answers_unsupported() {
    let error = hold(
        &Captures::default(),
        Err(CaptureFailure::Unsupported),
        Instant::now(),
    )
    .expect_err("no picture");
    assert_eq!(error.code, CaptureErrorCode::Unsupported);
    assert_eq!(
        serde_json::to_value(&error).expect("json"),
        json!({ "code": "unsupported", "message": "Papote cannot capture the screen on this system yet." })
    );
}

#[test]
fn a_failed_capture_keeps_its_sentence() {
    let error = CaptureError::from(CaptureFailure::Failed(
        "The screen could not be copied.".into(),
    ));
    assert_eq!(error.code, CaptureErrorCode::CaptureFailed);
    assert_eq!(
        serde_json::to_value(&error).expect("json")["code"],
        "capture-failed"
    );
    assert_eq!(error.message, "The screen could not be copied.");
}

#[test]
fn the_event_carries_the_command_and_the_capture() {
    let captures = Captures::default();
    let capture = hold(&captures, Ok(shot()), Instant::now()).expect("held");
    let handle = serde_json::to_value(&capture.handle).expect("json");
    let event = GlobalKeyEvent {
        id: "screenshot.capture".into(),
        capture: Some(capture),
        error: None,
    };
    assert_eq!(
        serde_json::to_value(&event).expect("json"),
        json!({
            "id": "screenshot.capture",
            "capture": { "handle": handle, "width": 2560, "height": 1440, "scale": 1.5 },
            "error": null,
        })
    );
}

#[test]
fn a_key_held_elsewhere_is_taken_and_other_failures_are_not() {
    let key = HotKey::new(None, Code::KeyP);
    let already =
        tauri_plugin_global_shortcut::Error::from(global_hotkey::Error::AlreadyRegistered(key));
    assert_eq!(register_failure(already), RegisterFailure::Taken);
    let refused = tauri_plugin_global_shortcut::Error::from(
        global_hotkey::Error::FailedToRegister("BadAccess".into()),
    );
    assert_eq!(register_failure(refused), RegisterFailure::Taken);
    let os = tauri_plugin_global_shortcut::Error::from(global_hotkey::Error::OsError(
        std::io::Error::other("no message window"),
    ));
    assert!(
        matches!(register_failure(os), RegisterFailure::Failed(text) if text.contains("no message window"))
    );
}
