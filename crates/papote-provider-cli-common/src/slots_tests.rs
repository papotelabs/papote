use super::*;
use std::time::Duration;
use tokio::time::timeout;

const SHORT: Duration = Duration::from_millis(100);

fn conv(last: char) -> ConversationId {
    ConversationId::parse(&format!("c_01ARZ3NDEKTSV4RRFFQ69G5FA{last}")).expect("an id")
}

#[tokio::test]
async fn a_start_past_the_limit_waits_for_a_slot() {
    let slots = Arc::new(Slots::default());
    let first = slots.acquire(&conv('1'), 1).await;
    assert!(timeout(SHORT, slots.acquire(&conv('2'), 1)).await.is_err());
    drop(first);
    let second = timeout(SHORT, slots.acquire(&conv('2'), 1))
        .await
        .expect("a slot is free");
    assert_eq!(slots.running(), 1);
    drop(second);
    assert_eq!(slots.running(), 0);
}

#[tokio::test]
async fn a_conversation_holding_a_slot_shares_it_until_its_last_segment_ends() {
    let slots = Arc::new(Slots::default());
    let caller = slots.acquire(&conv('1'), 1).await;
    let nested = timeout(SHORT, slots.acquire(&conv('1'), 1))
        .await
        .expect("the caller's slot covers its nested run");
    assert_eq!(slots.running(), 1);
    drop(caller);
    assert!(
        timeout(SHORT, slots.acquire(&conv('2'), 1)).await.is_err(),
        "the nested segment still holds the slot"
    );
    drop(nested);
    assert_eq!(slots.running(), 0);
}

#[tokio::test]
async fn a_raised_limit_lets_the_next_start_in() {
    let slots = Arc::new(Slots::default());
    let _first = slots.acquire(&conv('1'), 1).await;
    assert!(timeout(SHORT, slots.acquire(&conv('2'), 1)).await.is_err());
    let _second = timeout(SHORT, slots.acquire(&conv('2'), 2))
        .await
        .expect("the limit is 2 now");
    assert_eq!(slots.running(), 2);
}

#[tokio::test]
async fn a_limit_of_zero_still_lets_one_run() {
    let slots = Arc::new(Slots::default());
    let _one = timeout(SHORT, slots.acquire(&conv('1'), 0))
        .await
        .expect("one always runs");
}
