//! Filling the search index after the start ([`SqliteStore::finish_search_index`]), in a task
//! of its own, tried again after a failure (a database held by another program, a full disk)
//! rather than left stopped until the next start.

use papote_store_sqlite::SqliteStore;
use std::fmt::Display;
use std::future::Future;
use std::time::Duration;

/// The pauses before each new try once a fill failed, growing: five tries in about two and a
/// half minutes, then the fill waits for the next start.
pub const FILL_PAUSES: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
];

/// Fills `store`'s search index, tried again after [`FILL_PAUSES`]; what happened goes to the
/// server's error output.
pub async fn fill(store: SqliteStore) {
    match with_retries(|| store.finish_search_index(), &FILL_PAUSES).await {
        Ok(0) => {}
        Ok(read) => eprintln!("papote-server: search index: {read} messages read into it"),
        Err(e) => eprintln!(
            "papote-server: search index: filling it stopped: {e}; it goes on at the next start"
        ),
    }
}

/// Runs `attempt` until it succeeds, pausing `pauses[i]` after the failure of try `i`; the
/// error of the last try once every pause is spent. Each try goes on from where the one before
/// stopped (the backfill keeps its place in the database), so a try is never wasted work.
pub async fn with_retries<T, E, F, Fut>(mut attempt: F, pauses: &[Duration]) -> Result<T, E>
where
    E: Display,
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let mut pauses = pauses.iter();
    loop {
        let e = match attempt().await {
            Ok(done) => return Ok(done),
            Err(e) => e,
        };
        let Some(pause) = pauses.next() else {
            return Err(e);
        };
        eprintln!(
            "papote-server: search index: filling it failed ({e}); trying again in {pause:?}"
        );
        tokio::time::sleep(*pause).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use tokio::time::Instant;

    #[tokio::test(start_paused = true)]
    async fn a_failed_fill_is_tried_again_after_growing_pauses() {
        let tries = Cell::new(0);
        let started = Instant::now();
        let done = with_retries(
            || {
                tries.set(tries.get() + 1);
                let n = tries.get();
                async move { if n < 3 { Err("busy") } else { Ok(7) } }
            },
            &FILL_PAUSES,
        )
        .await;
        assert_eq!(done, Ok(7));
        assert_eq!(tries.get(), 3);
        assert_eq!(started.elapsed(), FILL_PAUSES[0] + FILL_PAUSES[1]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_last_error_is_given_once_every_pause_is_spent() {
        let tries = Cell::new(0);
        let started = Instant::now();
        let done: Result<u32, String> = with_retries(
            || {
                tries.set(tries.get() + 1);
                let n = tries.get();
                async move { Err(format!("failure {n}")) }
            },
            &FILL_PAUSES,
        )
        .await;
        assert_eq!(done, Err("failure 5".to_owned()));
        assert_eq!(tries.get(), FILL_PAUSES.len() + 1);
        assert_eq!(started.elapsed(), FILL_PAUSES.iter().sum::<Duration>());
    }

    #[tokio::test(start_paused = true)]
    async fn a_fill_that_succeeds_at_once_never_waits() {
        let started = Instant::now();
        let done: Result<u32, &str> = with_retries(|| async { Ok(0) }, &FILL_PAUSES).await;
        assert_eq!(done, Ok(0));
        assert_eq!(started.elapsed(), Duration::ZERO);
    }
}
