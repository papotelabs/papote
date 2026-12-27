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
    /// How long a run takes to stop once asked (the server's graceful stop).
    stop_takes: Duration,
    /// How many runs were killed: their stop took longer than the grace they were given.
    killed: Arc<Mutex<u32>>,
}

struct FakeRunning {
    exit: oneshot::Receiver<String>,
    stopped: Arc<Mutex<u32>>,
    stop_takes: Duration,
    killed: Arc<Mutex<u32>>,
}

#[async_trait]
impl Running for FakeRunning {
    async fn exited(&mut self) -> String {
        (&mut self.exit).await.unwrap_or_else(|_| "dropped".into())
    }
    /// As the real sidecar: waits for the stop up to `grace`, then kills.
    async fn stop(self: Box<Self>, grace: Duration) {
        tokio::time::sleep(self.stop_takes.min(grace)).await;
        if self.stop_takes > grace {
            *self.killed.lock().unwrap() += 1;
        }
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
                    stop_takes: self.stop_takes,
                    killed: self.killed.clone(),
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

#[tokio::test(start_paused = true)]
async fn the_server_gets_its_whole_graceful_stop_before_a_kill() {
    let (_exit, rx) = oneshot::channel();
    // A stop near the server's bound: turns interrupted, plugins stopped, Activity written.
    let fake = Arc::new(Fake {
        stop_takes: SERVER_STOP_LIMIT - Duration::from_millis(500),
        ..Fake::default()
    });
    fake.script.lock().unwrap().push_back(Script::Run(4100, rx));
    let (handle, _) = run(fake.clone());
    handle.launch(WAIT).await.unwrap();

    let begun = Instant::now();
    handle.shutdown(STOP_WAIT).await;
    assert_eq!(
        handle.status(),
        Status::Stopped,
        "the exit waited for the stop"
    );
    assert_eq!(
        *fake.killed.lock().unwrap(),
        0,
        "killed during its graceful stop"
    );
    assert!(begun.elapsed() >= SERVER_STOP_LIMIT - Duration::from_millis(500));
    assert!(STOP_GRACE > SERVER_STOP_LIMIT && STOP_WAIT > STOP_GRACE);
}

#[tokio::test(start_paused = true)]
async fn a_server_stuck_past_the_grace_is_killed_within_the_wait() {
    let (_exit, rx) = oneshot::channel();
    let fake = Arc::new(Fake {
        stop_takes: Duration::from_secs(600),
        ..Fake::default()
    });
    fake.script.lock().unwrap().push_back(Script::Run(4100, rx));
    let (handle, _) = run(fake.clone());
    handle.launch(WAIT).await.unwrap();

    handle.shutdown(STOP_WAIT).await;
    assert_eq!(handle.status(), Status::Stopped);
    assert_eq!(*fake.killed.lock().unwrap(), 1);
}

#[test]
fn the_server_stop_limit_is_the_servers_own() {
    // The app does not depend on papote-server: its \`LIMIT\` is read from the source.
    let source = include_str!("../../papote-server/src/shutdown.rs");
    let line = source
        .lines()
        .find(|l| l.starts_with("pub const LIMIT: Duration"))
        .expect("papote-server's shutdown::LIMIT");
    let secs: u64 = line
        .split("from_secs(")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("LIMIT is not in whole seconds: {line}"));
    assert_eq!(SERVER_STOP_LIMIT, Duration::from_secs(secs));
}

#[tokio::test(start_paused = true)]
async fn resume_after_a_shutdown_starts_a_new_sidecar() {
    let (_exit1, rx1) = oneshot::channel();
    let (_exit2, rx2) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    {
        let mut s = fake.script.lock().unwrap();
        s.push_back(Script::Run(4100, rx1));
        s.push_back(Script::Run(4200, rx2));
    }
    let (handle, gave_up) = run(fake.clone());
    let first = handle.launch(WAIT).await.unwrap();
    assert!(!handle.resume(), "nothing to resume while running");

    // An update's install stops the sidecar, then fails.
    handle.shutdown(WAIT).await;
    assert_eq!(handle.status(), Status::Stopped);
    assert!(!handle.retry(), "Retry leaves a give-up only");

    assert!(handle.resume());
    let second = handle.launch(WAIT).await.unwrap();
    assert_eq!(second.port, 4200);
    assert_ne!(first.token, second.token);
    assert!(!handle.resume(), "resumed once");
    assert!(gave_up.lock().unwrap().is_empty());

    // And the app's exit still stops it.
    handle.shutdown(WAIT).await;
    assert_eq!(handle.status(), Status::Stopped);
    assert_eq!(*fake.stopped.lock().unwrap(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_held_back_loop_never_starts_a_sidecar_even_when_resumed() {
    let (_exit, rx) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    fake.script.lock().unwrap().push_back(Script::Run(4600, rx));
    let (handle, task) = supervise(fake.clone(), policy(), quiet(), |_| {});
    handle.hold_back();
    tokio::spawn(task);
    // Shutting down a loop that never ran returns at once.
    handle.shutdown(WAIT).await;
    assert_eq!(handle.status(), Status::Stopped);
    assert!(
        fake.script.lock().unwrap().len() == 1,
        "nothing was started"
    );
    // A failed update install resumes the sidecar: there is none to resume in remote mode.
    assert!(!handle.resume());
    assert_eq!(handle.status(), Status::Stopped);
    assert!(fake.script.lock().unwrap().len() == 1, "a sidecar started");
}

#[tokio::test(start_paused = true)]
async fn a_stop_asked_before_the_loop_first_runs_still_ends_stopped() {
    let (_exit, rx) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    fake.script.lock().unwrap().push_back(Script::Run(4601, rx));
    let (handle, task) = supervise(fake.clone(), policy(), quiet(), |_| {});
    // The app closes as it starts: the stop is asked before the loop's task first runs. The
    // loop is not held back, so it must still come to `Stopped`, or the exit waits in vain.
    let closing = handle.clone();
    let started = Instant::now();
    let stopping = tokio::spawn(async move { closing.shutdown(WAIT).await });
    // The shutdown has asked for the stop and waits for the loop.
    tokio::task::yield_now().await;
    tokio::spawn(task);
    stopping.await.unwrap();
    assert_eq!(handle.status(), Status::Stopped);
    assert!(
        started.elapsed() < WAIT,
        "the exit waited for a loop that never said it had stopped"
    );
    // A sidecar the start had already brought up was stopped, none was left running.
    let started_runs = fake.tokens.lock().unwrap().len() as u32;
    assert_eq!(*fake.stopped.lock().unwrap(), started_runs.min(1));
}

#[tokio::test(start_paused = true)]
async fn resume_after_a_shutdown_during_a_give_up_starts_over() {
    let (_exit, rx) = oneshot::channel();
    let fake = Arc::new(Fake::default());
    {
        let mut s = fake.script.lock().unwrap();
        s.push_back(Script::FailWith(BootFailure::new(
            FailureKind::MissingServer,
            "gone.",
        )));
        s.push_back(Script::Run(4500, rx));
    }
    let (handle, _) = run(fake);
    assert!(handle.launch(WAIT).await.is_err());
    handle.shutdown(WAIT).await;
    assert_eq!(handle.status(), Status::Stopped);
    assert!(handle.resume());
    assert_eq!(handle.launch(WAIT).await.unwrap().port, 4500);
}
