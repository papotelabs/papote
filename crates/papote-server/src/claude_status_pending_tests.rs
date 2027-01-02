//! `planPending`: a slow `/usage` or a slow refresh's Detect is answered within
//! [`STATUS_BUDGET`] with what is known, and its result is kept for the next request; one
//! reading at a time, joined by whoever asks meanwhile. When a plan is known, a reading is not
//! waited for at all (stale-while-revalidate). Time is tokio's, paused: a wait ends at its
//! deadline as soon as nothing else can run, and the gates open only when a test says so.

use super::*;
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinHandle;

/// Enough permits for every later wait on a gate.
const OPEN: usize = 1_000;

/// A `/usage` that waits for its gate, each reading using up one permit, then answers `plan`,
/// or panics when `panics`.
struct Gated {
    plan: std::sync::Mutex<Option<PlanUsage>>,
    panics: bool,
    gate: Semaphore,
    started: Notify,
    runs: AtomicUsize,
}

impl Gated {
    fn new(plan: Option<PlanUsage>, panics: bool) -> Arc<Self> {
        Arc::new(Self {
            plan: std::sync::Mutex::new(plan),
            panics,
            gate: Semaphore::new(0),
            started: Notify::new(),
            runs: AtomicUsize::new(0),
        })
    }

    fn runs(&self) -> usize {
        self.runs.load(Ordering::SeqCst)
    }

    /// What the readings from now on answer.
    fn set_plan(&self, plan: Option<PlanUsage>) {
        *self.plan.lock().unwrap() = plan;
    }
}

#[async_trait]
impl UsageReader for Gated {
    async fn read(&self, _: &Path) -> Option<PlanUsage> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        self.started.notify_one();
        if let Ok(permit) = self.gate.acquire().await {
            // Used up: one permit lets exactly one reading through.
            permit.forget();
        }
        if self.panics {
            panic!("the reading broke");
        }
        self.plan.lock().unwrap().clone()
    }
}

/// A plan `/usage` gives later, told from [`usage_plan`] by its seven-day window.
fn newer_plan() -> PlanUsage {
    PlanUsage {
        seven_day: Some(window(0.42)),
        ..usage_plan()
    }
}

/// Starts one request in a task of its own, for a test to open a gate while it waits.
fn asking(source: &Arc<ServerClaudeStatus>, refresh: bool) -> JoinHandle<ClaudeStatus> {
    let source = source.clone();
    tokio::spawn(async move { source.status(refresh).await.unwrap() })
}

/// [`Counting`], whose every Detect after the start's waits for the gate.
struct SlowDetect {
    counting: Counting,
    gate: Semaphore,
}

#[async_trait]
impl Detector for SlowDetect {
    async fn detect(&self) -> Detection {
        if self.counting.0.load(Ordering::SeqCst) > 0 {
            let _open = self.gate.acquire().await;
        }
        self.counting.detect().await
    }
}

async fn over(reader: Arc<Gated>, reported: Vec<Conversation>) -> ServerClaudeStatus {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    save(&store, reported).await;
    source_of(store, Arc::new(Counting::default()), reader).await
}

/// Asks once, checking the answer came within the budget.
async fn in_time(source: &ServerClaudeStatus, refresh: bool) -> ClaudeStatus {
    let asked = Instant::now();
    let status = source.status(refresh).await.unwrap();
    assert!(asked.elapsed() <= STATUS_BUDGET, "{:?}", asked.elapsed());
    status
}

/// Opens `gate` for good, then [`settle`]s: the task it held ends before the next request.
async fn open(gate: &Semaphore) {
    gate.add_permits(OPEN);
    settle().await;
}

#[tokio::test(start_paused = true)]
async fn a_slow_reading_answers_pending_in_time_and_the_next_request_gets_its_plan() {
    let reader = Gated::new(Some(usage_plan()), false);
    let source = over(reader.clone(), Vec::new()).await;
    let first = in_time(&source, false).await;
    assert!(first.plan_pending);
    assert_eq!(first.plan, None, "nothing known yet");
    assert_eq!(serde_json::to_value(&first).unwrap()["planPending"], true);

    open(&reader.gate).await;
    let next = in_time(&source, false).await;
    assert!(!next.plan_pending);
    assert_eq!(next.plan.unwrap().seven_day, Some(window(0.19)));
    assert_eq!(
        reader.runs(),
        1,
        "the late reading answers the next request"
    );
    let text = serde_json::to_value(in_time(&source, false).await).unwrap();
    assert_eq!(text.get("planPending"), None);
    assert_eq!(reader.runs(), 1, "and is reused for its period");
}

#[tokio::test(start_paused = true)]
async fn a_reading_that_ends_without_a_plan_clears_pending() {
    let reader = Gated::new(None, false);
    let source = over(reader.clone(), vec![conv(1, 10, Some("from-turn"), 100)]).await;
    let first = in_time(&source, false).await;
    assert!(first.plan_pending);
    assert_eq!(
        first.plan.unwrap().status,
        "from-turn",
        "the reports meanwhile"
    );

    open(&reader.gate).await;
    let next = in_time(&source, false).await;
    assert!(!next.plan_pending, "a failure, as before");
    assert_eq!(next.plan.unwrap().status, "from-turn");
    in_time(&source, false).await;
    assert_eq!(reader.runs(), 1, "not retried at once");
}

#[tokio::test(start_paused = true)]
async fn a_panicked_reading_does_not_stay_pending() {
    let reader = Gated::new(Some(usage_plan()), true);
    let source = over(reader.clone(), Vec::new()).await;
    assert!(in_time(&source, false).await.plan_pending);

    open(&reader.gate).await;
    let next = in_time(&source, false).await;
    assert!(!next.plan_pending);
    assert_eq!(next.plan, None);
    assert_eq!(reader.runs(), 1);
}

#[tokio::test(start_paused = true)]
async fn callers_asking_while_it_runs_share_one_reading() {
    let reader = Gated::new(Some(usage_plan()), false);
    let source = Arc::new(over(reader.clone(), Vec::new()).await);
    let asked: Vec<_> = (0..5)
        .map(|_| {
            let source = source.clone();
            tokio::spawn(async move { source.status(false).await })
        })
        .collect();
    reader.started.notified().await;
    // Opened while they all wait on it, within the budget: each gets the plan it read.
    tokio::time::sleep(STATUS_BUDGET - Duration::from_secs(1)).await;
    reader.gate.add_permits(OPEN);
    for one in asked {
        let status = one.await.unwrap().unwrap();
        assert!(!status.plan_pending);
        assert!(status.plan.is_some());
    }
    assert_eq!(reader.runs(), 1, "every caller joined the one reading");
}

/// A Detect slower than the budget: the detection held answers in time, pending; the Detect
/// goes on and applies its result, which a later request gets.
#[tokio::test(start_paused = true)]
async fn a_slow_detect_answers_the_held_detection_in_time_then_its_result() {
    let reader = Gated::new(Some(usage_plan()), false);
    reader.gate.add_permits(OPEN);
    let detector = Arc::new(SlowDetect {
        counting: Counting::default(),
        gate: Semaphore::new(0),
    });
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let source = source_of(store, detector.clone(), reader.clone()).await;

    let first = in_time(&source, true).await;
    assert!(first.plan_pending);
    assert_eq!(first.cli.version.as_deref(), Some("2.1.1"), "the held one");

    open(&detector.gate).await;
    // A refresh now would run another Detect, REFRESH_EVERY having passed.
    let next = in_time(&source, false).await;
    assert_eq!(next.cli.version.as_deref(), Some("2.1.2"), "the refresh's");
    assert!(!next.plan_pending);
    assert!(next.plan.is_some());
    assert_eq!(detector.counting.0.load(Ordering::SeqCst), 2, "one refresh");
    assert_eq!(reader.runs(), 1);
}

/// Asks once with `refresh`, then once without, one after the other as a plugin's queued
/// handler calls are: both answer within [`STATUS_BUDGET`] of the first's start, pending.
async fn two_in_a_row_in_time(source: &ServerClaudeStatus, refresh: bool) {
    let asked = Instant::now();
    let first = source.status(refresh).await.unwrap();
    let second = source.status(false).await.unwrap();
    assert!(asked.elapsed() <= STATUS_BUDGET, "{:?}", asked.elapsed());
    assert!(first.plan_pending && second.plan_pending);
}

#[tokio::test(start_paused = true)]
async fn requests_one_after_the_other_wait_for_one_reading_one_budget_in_total() {
    let reader = Gated::new(Some(usage_plan()), false);
    let source = over(reader.clone(), Vec::new()).await;
    two_in_a_row_in_time(&source, false).await;
    assert_eq!(reader.runs(), 1, "the second joined the first's reading");

    open(&reader.gate).await;
    let next = in_time(&source, false).await;
    assert!(!next.plan_pending);
    assert_eq!(next.plan.unwrap().seven_day, Some(window(0.19)));
}

#[tokio::test(start_paused = true)]
async fn a_late_refresh_and_the_request_after_it_share_one_budget() {
    let reader = Gated::new(Some(usage_plan()), false);
    let detector = Arc::new(SlowDetect {
        counting: Counting::default(),
        gate: Semaphore::new(0),
    });
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let source = source_of(store, detector, reader).await;
    two_in_a_row_in_time(&source, true).await;
}

#[tokio::test(start_paused = true)]
async fn a_refresh_reading_slowly_and_the_request_after_it_share_one_budget() {
    let reader = Gated::new(Some(usage_plan()), false);
    let source = over(reader.clone(), Vec::new()).await;
    two_in_a_row_in_time(&source, true).await;
    assert_eq!(reader.runs(), 1, "the refresh's reading, joined");
}

/// Readings that give no plan, and none reported: each reading is waited for, and a new one
/// a whole budget again, not what is left of the last one's.
#[tokio::test(start_paused = true)]
async fn a_new_reading_gets_a_whole_wait_again() {
    let reader = Gated::new(None, false);
    let source = Arc::new(over(reader.clone(), Vec::new()).await);
    assert!(in_time(&source, false).await.plan_pending);
    reader.gate.add_permits(1);
    settle().await;
    assert!(
        !in_time(&source, false).await.plan_pending,
        "the late one ended"
    );
    tokio::time::sleep(USAGE_EVERY).await;

    // Due again, still no plan known: the next reading waits for its gate, opened well into
    // a whole budget.
    let status = asking(&source, false);
    reader.started.notified().await;
    tokio::time::sleep(STATUS_BUDGET - Duration::from_secs(1)).await;
    reader.gate.add_permits(OPEN);
    let status = status.await.unwrap();
    assert!(!status.plan_pending, "it waited for the new reading");
    assert_eq!(reader.runs(), 2);
}

/// A due reading with a `/usage` plan known: answered at once with that plan, pending; the
/// next request after it ends gets the new one.
#[tokio::test(start_paused = true)]
async fn a_due_reading_with_a_known_plan_answers_the_old_plan_at_once() {
    let reader = Gated::new(Some(usage_plan()), false);
    let source = over(reader.clone(), Vec::new()).await;
    reader.gate.add_permits(1);
    assert!(
        !in_time(&source, false).await.plan_pending,
        "the first read"
    );
    tokio::time::sleep(USAGE_EVERY).await;
    reader.set_plan(Some(newer_plan()));

    let asked = Instant::now();
    let stale = source.status(false).await.unwrap();
    assert_eq!(asked.elapsed(), Duration::ZERO, "not waited for");
    assert!(stale.plan_pending);
    assert_eq!(stale.plan.unwrap().seven_day, Some(window(0.19)), "the old");

    open(&reader.gate).await;
    let next = in_time(&source, false).await;
    assert!(!next.plan_pending);
    assert_eq!(next.plan.unwrap().seven_day, Some(window(0.42)), "the new");
    assert_eq!(reader.runs(), 2);
}

/// Only the conversations' report known: the first reading is not waited for either.
#[tokio::test(start_paused = true)]
async fn a_reported_plan_answers_at_once_while_the_first_reading_runs() {
    let reader = Gated::new(Some(usage_plan()), false);
    let source = over(reader.clone(), vec![conv(1, 10, Some("from-turn"), 100)]).await;
    let asked = Instant::now();
    let first = source.status(false).await.unwrap();
    assert_eq!(asked.elapsed(), Duration::ZERO, "not waited for");
    assert!(first.plan_pending);
    assert_eq!(first.plan.unwrap().status, "from-turn");

    open(&reader.gate).await;
    let next = in_time(&source, false).await;
    assert!(!next.plan_pending);
    let plan = next.plan.unwrap();
    assert_eq!(plan.status, "allowed", "from /usage");
    assert_eq!(plan.seven_day, Some(window(0.19)));
    assert_eq!(reader.runs(), 1);
}

/// No plan known at all: the request waits for the reading, as long as it takes within the
/// budget, and answers its plan.
#[tokio::test(start_paused = true)]
async fn with_no_plan_known_the_request_waits_for_the_reading() {
    let reader = Gated::new(Some(usage_plan()), false);
    let source = Arc::new(over(reader.clone(), Vec::new()).await);
    let asked = Instant::now();
    let status = asking(&source, false);
    reader.started.notified().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    reader.gate.add_permits(1);
    let status = status.await.unwrap();
    assert_eq!(asked.elapsed(), Duration::from_secs(2), "until it ended");
    assert!(!status.plan_pending);
    assert_eq!(status.plan.unwrap().seven_day, Some(window(0.19)));
}

/// A refresh with a plan known: waits for its Detect, not for the reading after it.
#[tokio::test(start_paused = true)]
async fn a_refresh_with_a_known_plan_waits_for_its_detect_only() {
    let reader = Gated::new(Some(usage_plan()), false);
    reader.gate.add_permits(1);
    let detector = Arc::new(SlowDetect {
        counting: Counting::default(),
        gate: Semaphore::new(0),
    });
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let source = Arc::new(source_of(store, detector.clone(), reader.clone()).await);
    assert!(
        !in_time(&source, false).await.plan_pending,
        "the first read"
    );
    reader.set_plan(Some(newer_plan()));
    // A refresh reads again a reading older than it: not one of the same instant.
    tokio::time::sleep(Duration::from_secs(1)).await;

    let asked = Instant::now();
    let status = asking(&source, true);
    tokio::time::sleep(Duration::from_secs(2)).await;
    detector.gate.add_permits(OPEN);
    let status = status.await.unwrap();
    assert_eq!(asked.elapsed(), Duration::from_secs(2), "the Detect's time");
    assert_eq!(
        status.cli.version.as_deref(),
        Some("2.1.2"),
        "the refresh's"
    );
    assert!(status.plan_pending, "its reading not waited for");
    assert_eq!(
        status.plan.unwrap().seven_day,
        Some(window(0.19)),
        "the old"
    );

    open(&reader.gate).await;
    let next = in_time(&source, false).await;
    assert!(!next.plan_pending);
    assert_eq!(next.plan.unwrap().seven_day, Some(window(0.42)), "the new");
    assert_eq!(reader.runs(), 2, "the refresh's reading");
}
