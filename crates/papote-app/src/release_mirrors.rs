//! Trying the release repositories in order, like mirrors: the first that answers decides.
//!
//! The repositories are one folder served at several addresses (`release-repositories.json`,
//! see [`update_source`](crate::update_source)); an address may be down, or not usable yet
//! (an IP address before its certificate exists). So a repository that fails to answer, or
//! answers with an offer that is refused, is passed over for the next. A repository that
//! answers "nothing newer" is an answer: the rest are not asked.
//!
//! Tauri's updater could take every feed as its endpoints and try them itself, but it does not
//! say which one answered, and the installer must come from the repository whose feed offered
//! it; so each repository gets its own try here.

use crate::check_limit;
use std::future::Future;
use std::time::Duration;

/// Asks each of `repositories` in order with `ask`, each bounded by `limit` (a timeout or a
/// panic counts as a failure), until one answers. When all fail, the error is the first
/// repository's, the one the build prefers, with a note when others failed too; each failure
/// is logged with its repository. No repository at all is
/// [`NO_REPOSITORY`](crate::update_source::NO_REPOSITORY).
pub async fn first_answer<T, F, Fut>(
    repositories: &[String],
    limit: Duration,
    mut ask: F,
) -> Result<T, String>
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = Result<T, String>>,
{
    let mut first_error: Option<String> = None;
    for base in repositories {
        match check_limit::bounded(limit, ask(base.clone())).await {
            Ok(answer) => {
                if first_error.is_some() {
                    log::info!("the release repository {base} answered");
                }
                return Ok(answer);
            }
            Err(e) => {
                log::warn!("the release repository {base} failed: {e}");
                first_error.get_or_insert(e);
            }
        }
    }
    Err(match first_error {
        None => crate::update_source::NO_REPOSITORY.into(),
        Some(e) if repositories.len() > 1 => {
            format!("{e} Papote's other release addresses failed too.")
        }
        Some(e) => e,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check_limit::{PANICKED, TIMED_OUT};
    use crate::update_source::NO_REPOSITORY;
    use std::sync::Mutex;

    const LIMIT: Duration = Duration::from_secs(30);

    fn list(bases: &[&str]) -> Vec<String> {
        bases.iter().map(|b| b.to_string()).collect()
    }

    /// Runs [`first_answer`] over `bases` with a fake repository per base (`"ok"`, `"none"`,
    /// `"fail"`, `"hang"`, `"panic"` in its name), returning the answer and the bases asked.
    async fn run(bases: &[&str]) -> (Result<Option<String>, String>, Vec<String>) {
        let asked = Mutex::new(Vec::new());
        let answer = first_answer(&list(bases), LIMIT, |base: String| {
            asked.lock().unwrap().push(base.clone());
            async move {
                if base.contains("hang") {
                    std::future::pending::<()>().await;
                }
                if base.contains("panic") {
                    panic!("in the updater");
                }
                if base.contains("fail") {
                    return Err(format!("{base} is down."));
                }
                if base.contains("none") {
                    return Ok(None);
                }
                Ok(Some(base))
            }
        })
        .await;
        (answer, asked.into_inner().unwrap())
    }

    #[tokio::test]
    async fn the_first_repository_that_answers_decides() {
        let (answer, asked) = run(&["https://ok-a", "https://ok-b"]).await;
        assert_eq!(answer, Ok(Some("https://ok-a".into())));
        assert_eq!(asked, list(&["https://ok-a"]), "the second is not asked");
    }

    #[tokio::test(start_paused = true)]
    async fn a_failing_hanging_or_panicking_repository_falls_through() {
        let (answer, asked) = run(&[
            "https://fail",
            "https://hang",
            "https://panic",
            "https://ok",
        ])
        .await;
        assert_eq!(answer, Ok(Some("https://ok".into())));
        assert_eq!(asked.len(), 4);
    }

    #[tokio::test]
    async fn nothing_newer_is_an_answer_and_stops() {
        let (answer, asked) = run(&["https://fail", "https://none", "https://ok"]).await;
        assert_eq!(answer, Ok(None));
        assert_eq!(asked, list(&["https://fail", "https://none"]));
    }

    #[tokio::test(start_paused = true)]
    async fn when_all_fail_the_first_error_is_said() {
        let (answer, _) = run(&["https://fail-a", "https://hang"]).await;
        assert_eq!(
            answer,
            Err("https://fail-a is down. Papote's other release addresses failed too.".into())
        );
        let (answer, _) = run(&["https://hang"]).await;
        assert_eq!(answer, Err(TIMED_OUT.into()));
        let (answer, _) = run(&["https://panic"]).await;
        assert_eq!(answer, Err(PANICKED.into()));
    }

    #[tokio::test]
    async fn no_repository_is_not_configured() {
        let (answer, asked) = run(&[]).await;
        assert_eq!(answer, Err(NO_REPOSITORY.into()));
        assert!(asked.is_empty());
    }
}
