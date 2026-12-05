//! The supervision loop against a scripted fake starter, in paused time.

use super::*;
use crate::boot_status::BootPhase;
use std::collections::VecDeque;
use std::sync::Mutex;
use tokio::sync::oneshot;

/// What the fake does on its next start.
enum Script {
    /// Fails to start with this reason (a failure a restart may fix).
    Fail(&'static str),
    /// Fails to start with this failure.
    FailWith(BootFailure),
    /// Starts on this port and runs until the sender fires (with the exit text).
    Run(u16, oneshot::Receiver<String>),
}

#[derive(Default)]
struct Fake {
    script: Mutex<VecDeque<Script>>,
    /// The tokens each start was given.
    tokens: Mutex<Vec<String>>,
    /// How many runs were stopped through `Running::stop`.
    stopped: Arc<Mutex<u32>>,
}

struct FakeRunning {
    exit: oneshot::Receiver<String>,
    stopped: Arc<Mutex<u32>>,
}

#[async_trait]
impl Running for FakeRunning {
    async fn exited(&mut self) -> String {
        (&mut self.exit).await.unwrap_or_else(|_| "dropped".into())
    }
    async fn stop(self: Box<Self>, _grace: Duration) {
        *self.stopped.lock().unwrap() += 1;
    }
}

#[async_trait]
impl Starter for Fake {
    async fn start(
        &self,
        token: &LaunchToken,
        _tracker: &Tracker,
    ) -> Result<(u16, Box<dyn Running>), BootFailure> {
        self.tokens.lock().unwrap().push(token.expose().to_owned());
        let next = self.script.lock().unwrap().pop_front();
        match next {
            Some(Script::Run(port, exit)) => Ok((
                port,
                Box::new(FakeRunning {
                    exit,
                    stopped: self.stopped.clone(),
                }),
            )),
            Some(Script::Fail(why)) => Err(BootFailure::new(FailureKind::Crashed, why)),
            Some(Script::FailWith(failure)) => Err(failure),
            None => Err(BootFailure::new(FailureKind::Crashed, "script ended")),
        }
    }
}

fn policy() -> RestartPolicy {
    RestartPolicy::new(
        vec![Duration::from_millis(100), Duration::from_millis(200)],
        3,
        Duration::from_secs(60),
    )
}

const WAIT: Duration = Duration::from_secs(30);

/// A tracker telling no one.
fn quiet() -> Arc<Tracker> {
    Arc::new(Tracker::new(Box::new(|_| {}), Box::new(|_| {}), || 0, None))
}

/// Starts the loop on the test runtime; the give-up reasons land in the returned list.
fn run(fake: Arc<Fake>) -> (Handle, Arc<Mutex<Vec<String>>>) {
    run_with(fake, quiet())
}

fn run_with(fake: Arc<Fake>, tracker: Arc<Tracker>) -> (Handle, Arc<Mutex<Vec<String>>>) {
    let gave_up = Arc::new(Mutex::new(Vec::new()));
    let seen = gave_up.clone();
    let (handle, task) = supervise(fake, policy(), tracker, move |why| {
        seen.lock().unwrap().push(why.reason.clone())
    });
    tokio::spawn(task);
    (handle, gave_up)
}

#[tokio::test(start_paused = true)]
async fn hands_out_the_port_and_the_token_the_sidecar_got() {
    let (_exit, rx) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    fake.script.lock().unwrap().push_back(Script::Run(4100, rx));
    let (handle, _) = run(fake.clone());

    let launch = handle.launch(WAIT).await.unwrap();
    assert_eq!(launch.port, 4100);
    assert_eq!(fake.tokens.lock().unwrap()[0], launch.token.expose());
    let json = serde_json::to_value(&launch).unwrap();
    assert_eq!(json["port"], 4100);
    assert_eq!(json["token"], launch.token.expose());
    assert!(!format!("{launch:?}").contains(launch.token.expose()));
}

#[tokio::test(start_paused = true)]
async fn restarts_a_dead_sidecar_with_a_new_token_and_port() {
    let (exit1, rx1) = oneshot::channel();
    let (_exit2, rx2) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    {
        let mut s = fake.script.lock().unwrap();
        s.push_back(Script::Run(4100, rx1));
        s.push_back(Script::Run(4200, rx2));
    }
    let (handle, gave_up) = run(fake.clone());
    let first = handle.launch(WAIT).await.unwrap();

    exit1.send("exit code 101".into()).unwrap();
    for _ in 0..3 {
        tokio::task::yield_now().await;
    }
    assert!(matches!(
        handle.status(),
        Status::Restarting { ref failure } if failure.reason == "exit code 101"
    ));
    let second = handle.launch(WAIT).await.unwrap();
    assert_eq!(second.port, 4200);
    assert_ne!(first.token, second.token);
    assert_eq!(fake.tokens.lock().unwrap().len(), 2);
    assert!(gave_up.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn gives_up_after_the_cap_and_says_why_once() {
    let fake = Arc::new(Fake::default());
    {
        let mut s = fake.script.lock().unwrap();
        for _ in 0..10 {
            s.push_back(Script::Fail("no ready line"));
        }
    }
    let (handle, gave_up) = run(fake.clone());
    let err = handle.launch(WAIT).await.unwrap_err();
    assert!(err.contains("no ready line"), "{err}");
    // One first try plus three restarts, then nothing more.
    assert_eq!(fake.tokens.lock().unwrap().len(), 4);
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(fake.tokens.lock().unwrap().len(), 4);
    assert_eq!(gave_up.lock().unwrap().as_slice(), ["no ready line"]);
    // Every later call answers at once with the same reason.
    assert!(
        handle
            .launch(WAIT)
            .await
            .unwrap_err()
            .contains("no ready line")
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_start_then_a_good_one_recovers() {
    let (_exit, rx) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    {
        let mut s = fake.script.lock().unwrap();
        s.push_back(Script::Fail("port in use"));
        s.push_back(Script::Run(4300, rx));
    }
    let (handle, gave_up) = run(fake);
    assert_eq!(handle.launch(WAIT).await.unwrap().port, 4300);
    assert!(gave_up.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn shutdown_stops_the_running_sidecar() {
    let (_exit, rx) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    fake.script.lock().unwrap().push_back(Script::Run(4100, rx));
    let (handle, gave_up) = run(fake.clone());
    handle.launch(WAIT).await.unwrap();

    handle.shutdown(WAIT).await;
    assert_eq!(handle.status(), Status::Stopped);
    assert_eq!(*fake.stopped.lock().unwrap(), 1);
    assert_eq!(handle.launch(WAIT).await.unwrap_err(), "Papote is closing.");
    assert!(gave_up.lock().unwrap().is_empty());
    assert_eq!(fake.tokens.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn launch_times_out_while_still_starting() {
    struct Slow;
    #[async_trait]
    impl Starter for Slow {
        async fn start(
            &self,
            _: &LaunchToken,
            _: &Tracker,
        ) -> Result<(u16, Box<dyn Running>), BootFailure> {
            std::future::pending().await
        }
    }
    let (handle, task) = supervise(Arc::new(Slow), policy(), quiet(), |_| {});
    tokio::spawn(task);
    let err = handle.launch(Duration::from_secs(5)).await.unwrap_err();
    assert_eq!(err, "Papote's backend is still starting.");
    handle.shutdown(WAIT).await;
    assert_eq!(handle.status(), Status::Stopped);
}

#[tokio::test(start_paused = true)]
async fn a_permanent_failure_gives_up_at_once() {
    let fake = Arc::new(Fake::default());
    {
        let mut s = fake.script.lock().unwrap();
        s.push_back(Script::FailWith(BootFailure::new(
            FailureKind::PortInUse,
            "port 4317 is already used by another program.",
        )));
        s.push_back(Script::Fail("never reached"));
    }
    let (handle, gave_up) = run(fake.clone());
    let err = handle.launch(WAIT).await.unwrap_err();
    assert!(err.contains("port 4317"), "{err}");
    assert_eq!(fake.tokens.lock().unwrap().len(), 1);
    assert_eq!(gave_up.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn retry_starts_over_after_a_give_up() {
    let (_exit, rx) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    {
        let mut s = fake.script.lock().unwrap();
        s.push_back(Script::FailWith(BootFailure::new(
            FailureKind::ApiMismatch,
            "another API.",
        )));
        s.push_back(Script::Run(4400, rx));
    }
    let tracker = quiet();
    let (handle, gave_up) = run_with(fake.clone(), tracker.clone());
    assert!(handle.launch(WAIT).await.is_err());
    assert!(matches!(tracker.status().phase, BootPhase::Failed { .. }));
    // Nothing starts again on its own.
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(fake.tokens.lock().unwrap().len(), 1);

    assert!(handle.retry());
    assert_eq!(handle.launch(WAIT).await.unwrap().port, 4400);
    let st = tracker.status();
    assert_eq!((st.phase, st.attempt), (BootPhase::Ready, 2));
    assert_eq!(gave_up.lock().unwrap().len(), 1);
    // While running, Retry does nothing.
    assert!(!handle.retry());
    assert_eq!(fake.tokens.lock().unwrap().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn shutdown_after_a_give_up_stops_the_loop() {
    let fake = Arc::new(Fake::default());
    fake.script
        .lock()
        .unwrap()
        .push_back(Script::FailWith(BootFailure::new(
            FailureKind::MissingServer,
            "gone.",
        )));
    let (handle, _) = run(fake);
    assert!(handle.launch(WAIT).await.is_err());
    handle.shutdown(WAIT).await;
    tokio::task::yield_now().await;
    assert_eq!(handle.status(), Status::Stopped);
    assert!(!handle.retry());
}
