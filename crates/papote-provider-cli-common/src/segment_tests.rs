use super::*;
use crate::fake::{Fake, FakeSteps};

fn early(
    resuming: bool,
    started: bool,
    last_error: Option<&str>,
    stderr: &str,
) -> Result<SegmentEvent, ProviderError> {
    let steps = FakeSteps {
        started,
        last_error: last_error.map(str::to_owned),
        ..FakeSteps::default()
    };
    early_end::<Fake>(&steps, resuming, stderr)
}

#[test]
fn a_resumed_session_the_cli_lost_is_a_lost_session_before_it_starts_only() {
    let said = "Error: Session not found: abc";
    assert!(matches!(
        early(true, false, None, said),
        Ok(SegmentEvent::SessionLost)
    ));
    let Err(e) = early(true, true, None, said) else {
        panic!("a started session is not lost");
    };
    assert_eq!(e.kind, ProviderErrorKind::Unavailable);
    let Err(e) = early(false, false, None, said) else {
        panic!("a new session is not lost");
    };
    assert!(e.message.contains("Session not found"), "{}", e.message);
}

#[test]
fn an_early_end_says_the_last_stream_error_else_stderr_else_nothing() {
    let Err(e) = early(false, true, Some("quota out"), "noise") else {
        panic!("a failure");
    };
    assert_eq!(e.message, "Fake CLI ended without a result: quota out");
    let Err(e) = early(false, false, None, "boom") else {
        panic!("a failure");
    };
    assert_eq!(e.message, "Fake CLI ended without a result: boom");
    let Err(e) = early(false, false, None, "") else {
        panic!("a failure");
    };
    assert_eq!(
        (e.kind, e.message.as_str()),
        (
            ProviderErrorKind::Unavailable,
            "Fake CLI ended without a result"
        )
    );
}
