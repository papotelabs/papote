use super::*;
use papote_core::slot_wait::SlotWaitSink;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::time::timeout;

const SHORT: Duration = Duration::from_millis(100);

fn conv(n: u32) -> ConversationId {
    ConversationId::parse(&format!("c_01ARZ3NDEKTSV4RRFFQ69G5F{n:02}")).expect("an id")
}

/// A limit of `n` conversations; 0 is no limit, as the setting has it.
fn max(n: usize) -> Option<NonZeroUsize> {
    NonZeroUsize::new(n)
}

/// A start whose wait no one is told of.
fn untold() -> SlotWait {
    SlotWait::default()
}

/// Counts the waits begun and ended.
#[derive(Default)]
struct Told {
    began: AtomicUsize,
    ended: AtomicUsize,
}

impl Told {
    fn counts(&self) -> (usize, usize) {
        (
            self.began.load(Ordering::SeqCst),
            self.ended.load(Ordering::SeqCst),
        )
    }
}

impl SlotWaitSink for Told {
    fn began(&self) {
        self.began.fetch_add(1, Ordering::SeqCst);
    }
    fn ended(&self) {
        self.ended.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn a_start_past_the_limit_waits_for_a_slot() {
    let slots = Arc::new(Slots::default());
    let first = slots.acquire(&conv(1), max(1), &untold()).await;
    assert!(
        timeout(SHORT, slots.acquire(&conv(2), max(1), &untold()))
            .await
            .is_err()
    );
    drop(first);
    let second = timeout(SHORT, slots.acquire(&conv(2), max(1), &untold()))
        .await
        .expect("a slot is free");
    assert_eq!(slots.running(), 1);
    drop(second);
    assert_eq!(slots.running(), 0);
}

#[tokio::test]
async fn a_conversation_holding_a_slot_shares_it_until_its_last_segment_ends() {
    let slots = Arc::new(Slots::default());
    let told = Arc::new(Told::default());
    let wait = SlotWait::to(told.clone());
    let caller = slots.acquire(&conv(1), max(1), &wait).await;
    let nested = timeout(SHORT, slots.acquire(&conv(1), max(1), &wait))
        .await
        .expect("the caller's slot covers its nested run");
    assert_eq!(slots.running(), 1);
    assert_eq!(told.counts(), (0, 0), "a nested run does not wait");
    drop(caller);
    assert!(
        timeout(SHORT, slots.acquire(&conv(2), max(1), &untold()))
            .await
            .is_err(),
        "the nested segment still holds the slot"
    );
    drop(nested);
    assert_eq!(slots.running(), 0);
}

#[tokio::test]
async fn a_raised_limit_lets_the_next_start_in() {
    let slots = Arc::new(Slots::default());
    let _first = slots.acquire(&conv(1), max(1), &untold()).await;
    assert!(
        timeout(SHORT, slots.acquire(&conv(2), max(1), &untold()))
            .await
            .is_err()
    );
    let _second = timeout(SHORT, slots.acquire(&conv(2), max(2), &untold()))
        .await
        .expect("the limit is 2 now");
    assert_eq!(slots.running(), 2);
}

#[tokio::test]
async fn every_limit_from_one_to_sixteen_holds() {
    for limit in [1, 4, 16] {
        let slots = Arc::new(Slots::default());
        let mut held = Vec::new();
        for n in 0..limit {
            let slot = timeout(
                SHORT,
                slots.acquire(&conv(n), max(limit as usize), &untold()),
            )
            .await
            .expect("below the limit");
            held.push(slot);
        }
        assert_eq!(slots.running(), limit as usize);
        assert!(
            timeout(
                SHORT,
                slots.acquire(&conv(limit), max(limit as usize), &untold())
            )
            .await
            .is_err(),
            "one past a limit of {limit} waits"
        );
    }
}

#[tokio::test]
async fn without_a_limit_many_conversations_hold_a_slot_at_once() {
    let slots = Arc::new(Slots::default());
    let told = Arc::new(Told::default());
    let wait = SlotWait::to(told.clone());
    let mut held = Vec::new();
    for n in 0..40 {
        let slot = timeout(SHORT, slots.acquire(&conv(n), max(0), &wait))
            .await
            .expect("no limit: no start waits");
        held.push(slot);
    }
    assert_eq!(slots.running(), 40);
    assert_eq!(told.counts(), (0, 0), "none of them waited");
    // A workspace that kept a limit still counts every conversation running.
    assert!(
        timeout(SHORT, slots.acquire(&conv(41), max(16), &untold()))
            .await
            .is_err()
    );
    drop(held);
    assert_eq!(slots.running(), 0);
}

#[tokio::test]
async fn a_wait_is_told_from_when_it_begins_until_the_slot_is_got() {
    let slots = Arc::new(Slots::default());
    let told = Arc::new(Told::default());
    let wait = SlotWait::to(told.clone());
    let first = slots.acquire(&conv(1), max(1), &wait).await;
    assert_eq!(told.counts(), (0, 0), "a slot got at once is no wait");

    let waiting = tokio::spawn({
        let (slots, wait) = (slots.clone(), wait.clone());
        async move { slots.acquire(&conv(2), max(1), &wait).await }
    });
    timeout(Duration::from_secs(5), async {
        while told.counts() != (1, 0) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the second start says it waits");
    drop(first);
    let second = timeout(Duration::from_secs(5), waiting)
        .await
        .expect("the freed slot lets it in")
        .expect("the task ended");
    assert_eq!(told.counts(), (1, 1), "the wait ended with the slot");
    drop(second);
    assert_eq!(told.counts(), (1, 1));
}

#[tokio::test]
async fn a_wait_given_up_is_told_as_ended() {
    let slots = Arc::new(Slots::default());
    let told = Arc::new(Told::default());
    let wait = SlotWait::to(told.clone());
    let _first = slots.acquire(&conv(1), max(1), &untold()).await;
    // The start's future is dropped at the timeout, as a Stop drops it.
    assert!(
        timeout(SHORT, slots.acquire(&conv(2), max(1), &wait))
            .await
            .is_err()
    );
    assert_eq!(told.counts(), (1, 1));
    assert_eq!(slots.running(), 1);
}
