use super::*;
use crate::ids::ConversationId;

const S: StreamId = StreamId(7);

fn mouse(kind: MouseKind, x: f64, y: f64) -> ScreencastMouseParams {
    ScreencastMouseParams {
        stream: S,
        kind,
        x,
        y,
        button: None,
        buttons: 0,
        click_count: None,
        modifiers: Vec::new(),
        delta_x: None,
        delta_y: None,
    }
}

fn wheel(x: f64, y: f64, dy: f64) -> RelayInput {
    let mut p = mouse(MouseKind::Wheel, x, y);
    p.delta_y = Some(dy);
    RelayInput::mouse(p).expect("a valid wheel")
}

fn moved(x: f64, y: f64) -> RelayInput {
    RelayInput::mouse(mouse(MouseKind::Move, x, y)).expect("a valid move")
}

fn key(kind: KeyKind, key: &str, text: Option<&str>) -> ScreencastKeyParams {
    ScreencastKeyParams {
        stream: S,
        kind,
        key: key.into(),
        code: String::new(),
        text: text.map(str::to_owned),
        key_code: None,
        location: 0,
        repeat: false,
        modifiers: Vec::new(),
    }
}

fn point(input: &RelayInput) -> (f64, f64) {
    match input {
        RelayInput::Mouse(m) => (m.x, m.y),
        other => panic!("not a mouse event: {other:?}"),
    }
}

#[test]
fn the_wire_shape_is_camel_case_with_its_defaults() {
    let p: ScreencastMouseParams = serde_json::from_value(serde_json::json!({
        "stream": 3, "kind": "down", "x": 10.5, "y": 20, "button": "left", "buttons": 1,
        "clickCount": 2, "modifiers": ["Shift"],
    }))
    .expect("parses");
    assert_eq!(p.click_count, Some(2));
    assert_eq!(p.button, Some(RelayButton::Left));
    assert_eq!(p.modifiers, vec![Modifier::Shift]);
    let k: ScreencastKeyParams = serde_json::from_value(serde_json::json!({
        "stream": 3, "kind": "down", "key": "a", "code": "KeyA", "text": "a", "keyCode": 65,
        "repeat": true,
    }))
    .expect("parses");
    assert_eq!(k.key_code, Some(65));
    assert!(k.repeat);
    let unknown = serde_json::from_value::<ScreencastTextParams>(
        serde_json::json!({ "stream": 3, "text": "x", "owner": "person" }),
    );
    assert!(unknown.is_err());
}

#[test]
fn a_mouse_event_is_checked() {
    assert!(RelayInput::mouse(mouse(MouseKind::Down, 10.0, 10.0)).is_ok());
    for (x, y) in [
        (-1.0, 0.0),
        (0.0, f64::NAN),
        (f64::INFINITY, 0.0),
        (0.0, 1e9),
    ] {
        assert!(
            matches!(
                RelayInput::mouse(mouse(MouseKind::Move, x, y)),
                Err(BrowserFailure::Invalid(_))
            ),
            "({x}, {y})"
        );
    }
    let mut p = mouse(MouseKind::Down, 1.0, 1.0);
    p.click_count = Some(4);
    assert!(RelayInput::mouse(p).is_err());
    let mut p = mouse(MouseKind::Down, 1.0, 1.0);
    p.buttons = 32;
    assert!(RelayInput::mouse(p).is_err());
    let mut p = mouse(MouseKind::Down, 1.0, 1.0);
    p.modifiers = vec![Modifier::Shift, Modifier::Shift];
    assert!(RelayInput::mouse(p).is_err());
    // A wheel turns; nothing else carries a turn.
    assert!(RelayInput::mouse(mouse(MouseKind::Wheel, 1.0, 1.0)).is_err());
    let mut p = mouse(MouseKind::Move, 1.0, 1.0);
    p.delta_y = Some(3.0);
    assert!(RelayInput::mouse(p).is_err());
}

#[test]
fn a_key_event_is_checked() {
    assert!(RelayInput::key(key(KeyKind::Down, "a", Some("a"))).is_ok());
    assert!(RelayInput::key(key(KeyKind::Down, "Shift", None)).is_ok());
    assert!(RelayInput::key(key(KeyKind::Down, "", None)).is_err());
    assert!(RelayInput::key(key(KeyKind::Up, "a", Some("a"))).is_err());
    assert!(RelayInput::key(key(KeyKind::Char, "a", None)).is_err());
    assert!(RelayInput::key(key(KeyKind::Char, "é", Some("é"))).is_ok());
    let long = "x".repeat(MAX_KEY_TEXT + 1);
    assert!(RelayInput::key(key(KeyKind::Down, "a", Some(&long))).is_err());
    let mut k = key(KeyKind::Down, "a", None);
    k.location = 4;
    assert!(RelayInput::key(k).is_err());
}

#[test]
fn text_is_one_to_the_most_characters() {
    let text = |t: &str| ScreencastTextParams {
        stream: S,
        text: t.into(),
    };
    assert_eq!(
        RelayInput::text(text("日本語")),
        Ok(RelayInput::Text("日本語".into()))
    );
    assert!(RelayInput::text(text("")).is_err());
    assert!(RelayInput::text(text(&"a".repeat(MAX_RELAY_TEXT + 1))).is_err());
}

#[test]
fn only_the_persons_page_takes_input_until_take_over() {
    let conversation = PageOwner::Conversation(
        ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("an id"),
    );
    assert_eq!(may_relay(&PageOwner::Person, false), Ok(()));
    let refused = may_relay(&conversation, false).expect_err("read-only");
    assert!(refused.0.contains("takes it over"), "{refused}");
    // The hook piece 13 fills in: a page the person took over takes input.
    assert_eq!(may_relay(&conversation, true), Ok(()));
}

#[test]
fn a_flood_of_moves_keeps_the_last() {
    let mut q = RelayQueue::default();
    for i in 0..10_000 {
        q.push(moved(f64::from(i % 500), 5.0))
            .expect("a move always fits");
    }
    assert_eq!(q.len(), 1);
    assert_eq!(point(&q.pop().expect("one")), (499.0, 5.0));
    assert!(q.is_empty());
}

#[test]
fn moves_fold_only_into_a_move_of_the_same_buttons() {
    let mut q = RelayQueue::default();
    q.push(moved(1.0, 1.0)).unwrap();
    let mut down = mouse(MouseKind::Down, 1.0, 1.0);
    down.button = Some(RelayButton::Left);
    down.buttons = 1;
    q.push(RelayInput::mouse(down.clone()).unwrap()).unwrap();
    // A drag: moves with the left button held.
    let mut drag = mouse(MouseKind::Move, 2.0, 2.0);
    drag.button = Some(RelayButton::Left);
    drag.buttons = 1;
    q.push(RelayInput::mouse(drag.clone()).unwrap()).unwrap();
    drag.x = 30.0;
    q.push(RelayInput::mouse(drag).unwrap()).unwrap();
    let mut up = down;
    up.kind = MouseKind::Up;
    up.buttons = 0;
    q.push(RelayInput::mouse(up).unwrap()).unwrap();
    q.push(moved(40.0, 1.0)).unwrap();
    let kinds: Vec<(MouseKind, f64)> = std::iter::from_fn(|| q.pop())
        .map(|i| match i {
            RelayInput::Mouse(m) => (m.kind, m.x),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        vec![
            (MouseKind::Move, 1.0),
            (MouseKind::Down, 1.0),
            (MouseKind::Move, 30.0),
            (MouseKind::Up, 1.0),
            (MouseKind::Move, 40.0),
        ]
    );
}

#[test]
fn wheel_turns_add_up_and_stay_bounded() {
    let mut q = RelayQueue::default();
    q.push(wheel(10.0, 10.0, 100.0)).unwrap();
    q.push(wheel(12.0, 10.0, 250.0)).unwrap();
    let Some(RelayInput::Mouse(m)) = q.pop() else {
        panic!("a wheel");
    };
    assert_eq!((m.x, m.delta_y, m.delta_x), (12.0, Some(350.0), Some(0.0)));
    for _ in 0..10 {
        q.push(wheel(1.0, 1.0, MAX_WHEEL_DELTA)).unwrap();
    }
    let Some(RelayInput::Mouse(m)) = q.pop() else {
        panic!("a wheel");
    };
    assert_eq!(m.delta_y, Some(MAX_WHEEL_DELTA));
}

#[test]
fn keys_are_never_folded_and_are_bounded() {
    let mut q = RelayQueue::default();
    let down = || RelayInput::key(key(KeyKind::Down, "a", Some("a"))).unwrap();
    for _ in 0..MAX_QUEUED {
        q.push(down()).unwrap();
    }
    assert!(matches!(q.push(down()), Err(BrowserFailure::Failed(_))));
    // A move after them still folds into nothing and is refused the same way.
    assert!(q.push(moved(1.0, 1.0)).is_err());
    q.pop();
    q.push(moved(1.0, 1.0)).unwrap();
    q.push(moved(2.0, 1.0)).unwrap();
    assert_eq!(q.len(), MAX_QUEUED);
    q.clear();
    assert!(q.is_empty());
}

#[test]
fn wheel_turns_over_two_points_stay_apart() {
    let mut q = RelayQueue::default();
    q.push(wheel(10.0, 10.0, 100.0)).unwrap();
    q.push(wheel(400.0, 300.0, 100.0)).unwrap();
    assert_eq!(q.len(), 2, "two scrollers, two turns");
    let Some(RelayInput::Mouse(first)) = q.pop() else {
        panic!("a wheel");
    };
    assert_eq!((first.x, first.y, first.delta_y), (10.0, 10.0, Some(100.0)));
    let Some(RelayInput::Mouse(second)) = q.pop() else {
        panic!("a wheel");
    };
    assert_eq!(
        (second.x, second.y, second.delta_y),
        (400.0, 300.0, Some(100.0))
    );
}

#[test]
fn wheel_turns_that_cancel_out_send_nothing() {
    let mut q = RelayQueue::default();
    q.push(moved(5.0, 5.0)).unwrap();
    q.push(wheel(10.0, 10.0, 120.0)).unwrap();
    q.push(wheel(10.0, 10.0, -120.0)).unwrap();
    assert_eq!(q.len(), 1, "only the move is left");
    assert_eq!(q.pop().map(|m| point(&m)), Some((5.0, 5.0)));
    // A turn after the dropped run starts a run of its own.
    q.push(wheel(10.0, 10.0, 40.0)).unwrap();
    let Some(RelayInput::Mouse(m)) = q.pop() else {
        panic!("a wheel");
    };
    assert_eq!(m.delta_y, Some(40.0));
}

#[test]
fn a_modifier_named_twice_is_refused_naming_it() {
    let mut p = mouse(MouseKind::Down, 1.0, 1.0);
    p.modifiers = vec![Modifier::Shift, Modifier::Alt, Modifier::Shift];
    let Err(BrowserFailure::Invalid(why)) = RelayInput::mouse(p) else {
        panic!("refused");
    };
    assert!(why.contains("Shift") && why.contains("twice"), "{why}");
}
