//! A history command sent while the page comes back from the back-forward cache.
//!
//! After Back or Forward, Chromium may restore the page from its back-forward cache: for a
//! moment the session's frame is not the tab's active page, and a `Page` command is answered
//! [`NOT_ACTIVE`] even though the tab already says it is loaded. A Forward right after a Back
//! (a person's two clicks, or an agent's two calls) met it. Such a command is sent again until
//! the page is active, within [`ACTIVE_WAIT`].

use papote_core::plugin::browser::BrowserFailure;
use serde_json::Value;
use std::time::Duration;
use tokio::time::Instant;

/// Chromium's answer to a `Page` command whose session is not on the tab's active page.
const NOT_ACTIVE: &str = "Not attached to an active page";

/// How long a command waits for the page to be active again.
const ACTIVE_WAIT: Duration = Duration::from_secs(5);

/// How often it is sent again meanwhile.
const ACTIVE_POLL: Duration = Duration::from_millis(50);

/// The answer of `call`, sent again while Chromium answers [`NOT_ACTIVE`], up to
/// [`ACTIVE_WAIT`]; any other answer, or that one past the wait, is returned as it is. Only for
/// commands that change nothing when refused that way (a refused one did not run).
pub(crate) async fn when_active<F, Fut>(call: F) -> Result<Value, BrowserFailure>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Value, BrowserFailure>>,
{
    within(ACTIVE_WAIT, call).await
}

/// [`when_active`] with `wait` for [`ACTIVE_WAIT`].
async fn within<F, Fut>(wait: Duration, mut call: F) -> Result<Value, BrowserFailure>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Value, BrowserFailure>>,
{
    let deadline = Instant::now() + wait;
    loop {
        match call().await {
            Err(BrowserFailure::Failed(m))
                if m.contains(NOT_ACTIVE) && Instant::now() < deadline =>
            {
                tokio::time::sleep(ACTIVE_POLL).await;
            }
            answer => return answer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn inactive() -> Result<Value, BrowserFailure> {
        Err(BrowserFailure::Failed(format!(
            "Page.getNavigationHistory: {NOT_ACTIVE}"
        )))
    }

    #[tokio::test]
    async fn a_page_not_active_yet_is_asked_again_until_it_is() {
        let calls = AtomicUsize::new(0);
        let answer = when_active(|| async {
            match calls.fetch_add(1, Ordering::SeqCst) {
                0..=2 => inactive(),
                _ => Ok(json!({ "currentIndex": 1 })),
            }
        })
        .await;
        assert_eq!(answer.ok(), Some(json!({ "currentIndex": 1 })));
        assert_eq!(calls.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn another_failure_is_returned_at_once_and_inactive_past_the_wait() {
        let calls = AtomicUsize::new(0);
        let other = when_active(|| async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(BrowserFailure::Failed("Page.reload: target closed".into()))
        })
        .await;
        assert!(matches!(other, Err(BrowserFailure::Failed(m)) if m.contains("target closed")));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // A page that never becomes active: its refusal, once the wait is over.
        let never = within(ACTIVE_POLL * 2, || async { inactive() }).await;
        assert!(matches!(never, Err(BrowserFailure::Failed(m)) if m.contains(NOT_ACTIVE)));
    }
}
