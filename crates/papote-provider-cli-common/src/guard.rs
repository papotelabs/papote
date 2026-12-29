//! A task tied to the scope that started it.

use tokio::task::JoinHandle;

/// A spawned task, aborted when this is dropped: the future that started it ending, or being
/// cancelled, ends the task too.
pub struct AbortOnDrop(pub JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::oneshot;

    #[tokio::test]
    async fn dropping_the_guard_ends_the_task() {
        let (alive, ended) = oneshot::channel::<()>();
        let guard = AbortOnDrop(tokio::spawn(async move {
            // Holds `alive` and never ends by itself: only an abort drops it.
            let _alive = alive;
            std::future::pending::<()>().await;
        }));
        drop(guard);
        // The sender is dropped with the aborted task: the receiver then errs.
        assert!(ended.await.is_err());
    }
}
