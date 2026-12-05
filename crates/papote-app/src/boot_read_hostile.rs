//! The start-up reader against hostile output: garbage, cut lines, endless lines, floods,
//! another API. Each ends the start with a reason; none is read as a port.

use super::*;
use crate::boot_status::{BootPhase, Tracker};
use papote_core::boot::{BootStep, MAX_LINES};
use tokio::io::BufReader;

fn tracker() -> Tracker {
    Tracker::new(Box::new(|_| {}), Box::new(|_| {}), || 0, None)
}

async fn read(bytes: &[u8]) -> (Result<StartUp, BootFailure>, Tracker) {
    let t = tracker();
    let mut reader = BufReader::new(bytes);
    let r = read_start_up(&mut reader, &t).await;
    (r, t)
}

const BOOT: &str = "{\"event\":\"boot\",\"api\":1}\n";

#[tokio::test]
async fn a_good_start_reaches_the_port_and_tells_the_steps() {
    let text = format!(
        "{BOOT}{{\"event\":\"step\",\"step\":\"plugins\"}}\n\
         {{\"event\":\"progress\",\"done\":2,\"total\":3}}\n\
         {{\"event\":\"ready\",\"port\":4317,\"api\":1}}\n\
         this is after ready and never read\n"
    );
    let (r, t) = read(text.as_bytes()).await;
    assert_eq!(r, Ok(StartUp::Ready(4317)));
    let st = t.status();
    assert_eq!(st.step, Some(BootStep::Plugins));
    assert_eq!(st.progress.map(|p| (p.done, p.total)), Some((2, 3)));
    assert_eq!(st.phase, BootPhase::Starting);
}

#[tokio::test]
async fn the_servers_own_failure_is_passed_on() {
    let text = format!(
        "{BOOT}{{\"event\":\"failed\",\"kind\":\"port-in-use\",\"reason\":\"port 4317 is already used by another program.\"}}\n"
    );
    let (r, _) = read(text.as_bytes()).await;
    assert_eq!(
        r,
        Ok(StartUp::Failed(BootFailure::new(
            FailureKind::PortInUse,
            "port 4317 is already used by another program."
        )))
    );
}

#[tokio::test]
async fn output_ending_early_is_an_end_not_a_port() {
    for text in ["", BOOT, "{\"event\":\"boot\",\"api\":1}"] {
        let (r, _) = read(text.as_bytes()).await;
        // The last case is cut mid-way at the end of output: still a whole line to the parser.
        assert!(
            matches!(r, Ok(StartUp::Ended)) || r.is_err(),
            "{text:?}: {r:?}"
        );
        assert!(!matches!(r, Ok(StartUp::Ready(_))));
    }
    let (r, _) = read(b"{\"event\":\"ready\",\"port\":43").await;
    assert_eq!(r.unwrap_err().kind, FailureKind::BadOutput);
}

#[tokio::test]
async fn garbage_is_bad_output() {
    for text in [
        "thread 'main' panicked at src/main.rs:12\n",
        "Compiling papote-server v0.1.0\n",
        "{\"event\":\"ready\",\"port\":4321}\n",
        "{\"event\":\"ready\",\"port\":4321,\"api\":1,\"token\":\"x\"}\n",
        "{\"event\":\"step\",\"step\":\"server\"}\n",
        "\u{feff}{\"event\":\"boot\",\"api\":1}\n",
    ] {
        let (r, _) = read(text.as_bytes()).await;
        assert_eq!(r.unwrap_err().kind, FailureKind::BadOutput, "{text:?}");
    }
    let mut not_utf8 = BOOT.as_bytes().to_vec();
    not_utf8.extend_from_slice(b"{\"event\":\"log\",\"text\":\"\xff\xfe\"}\n");
    let (r, _) = read(&not_utf8).await;
    let failure = r.unwrap_err();
    assert_eq!(failure.kind, FailureKind::BadOutput);
    assert!(failure.reason.contains("UTF-8"), "{}", failure.reason);
}

#[tokio::test]
async fn an_endless_line_is_refused_without_reading_it_all() {
    let endless = vec![b'x'; (MAX_LINE as usize) * 64];
    let (r, _) = read(&endless).await;
    let failure = r.unwrap_err();
    assert_eq!(failure.kind, FailureKind::BadOutput);
    assert!(failure.reason.contains("too long"), "{}", failure.reason);
}

#[tokio::test]
async fn a_flood_of_lines_is_refused() {
    let mut text = BOOT.to_owned();
    for _ in 0..MAX_LINES {
        text.push_str("{\"event\":\"progress\",\"done\":0,\"total\":1}\n");
    }
    text.push_str("{\"event\":\"ready\",\"port\":4317,\"api\":1}\n");
    let (r, _) = read(text.as_bytes()).await;
    assert_eq!(r.unwrap_err().kind, FailureKind::BadOutput);
}

#[tokio::test]
async fn another_api_is_a_mismatch_whatever_follows() {
    for text in [
        "{\"event\":\"boot\",\"api\":2}\n{\"event\":\"novel\"}\n",
        "{\"event\":\"ready\",\"port\":80,\"api\":2}\n",
    ] {
        let (r, _) = read(text.as_bytes()).await;
        let failure = r.unwrap_err();
        assert_eq!(failure.kind, FailureKind::ApiMismatch, "{text:?}");
        assert!(failure.reason.contains("API 2"), "{}", failure.reason);
    }
}

#[tokio::test]
async fn spoofing_text_never_reaches_the_log() {
    let text =
        format!("{BOOT}{{\"event\":\"log\",\"text\":\"ok\\n09:41:00.000  server  ready\"}}\n");
    let (r, t) = read(text.as_bytes()).await;
    assert_eq!(r.unwrap_err().kind, FailureKind::BadOutput);
    assert!(t.status().log.is_empty());
}
