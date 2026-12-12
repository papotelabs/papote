//! `papote.request_restart`: offered and served only in the dev loop; a `notification` card
//! with the app action, its bell entry, and the rate limit it shares with `papote.notify`.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::CardBody;
use crate::conversation::TurnStatus;
use crate::notification::NotificationKind;
use crate::notify::{AppAction, NotifyAction, RATE_LIMITED};
use crate::request_restart::{ASKED, BUTTON, TITLE};
use serde_json::json;

/// A world whose engine runs in the dev loop.
fn in_dev_loop() -> World {
    let mut w = world();
    w.engine = w.restarted().with_dev_loop(true);
    w
}

fn offered(w: &World) -> bool {
    let requests = w.provider.requests();
    let last = requests.last().expect("a model call");
    last.tools
        .iter()
        .any(|t| t.name == "papote__request_restart")
}

fn restart_call(w: &World, id: &str) {
    w.provider.push_tool_call(
        id,
        "papote__request_restart",
        json!({ "reason": "Changed the notify tool in papote-core." }),
    );
}

#[test]
fn outside_the_dev_loop_it_is_neither_offered_nor_served() {
    let w = world();
    restart_call(&w, "toolu_1");
    w.provider.push_text("Done.");
    w.send("Restart.");
    assert!(!offered(&w));
    let (content, is_error) = result_of(&w, "toolu_1");
    assert!(is_error);
    assert!(content.contains("unknown tool"), "{content}");
    assert!(w.cards().is_empty());
}

#[test]
fn in_the_dev_loop_it_shows_a_notification_with_the_restart_button_and_rings_the_bell() {
    let w = in_dev_loop();
    restart_call(&w, "toolu_1");
    w.provider.push_text("Finished.");
    let run = w.send("Make the change.");

    assert!(offered(&w));
    assert_eq!(result_of(&w, "toolu_1"), (ASKED.into(), false));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let card = w.cards().into_iter().next().unwrap();
    assert_eq!(card.kind(), "notification");
    assert_eq!(card.status, None);
    let action = Some(NotifyAction::App {
        label: BUTTON.into(),
        app: AppAction::DevRestart,
    });
    match &card.body {
        CardBody::Notification(d) => {
            assert_eq!(d.title, TITLE);
            assert_eq!(
                d.body.as_deref(),
                Some("Changed the notify tool in papote-core.")
            );
            assert_eq!(d.action, action);
        }
        other => panic!("{other:?}"),
    }
    let wire = serde_json::to_value(&card).unwrap();
    assert_eq!(
        wire["data"]["action"],
        json!({ "label": "Rebuild and restart", "app": "dev-restart" })
    );

    let bell = w.sink.notifications();
    assert_eq!(bell[0].kind, NotificationKind::Notify);
    assert_eq!(bell[0].title, TITLE);
    assert_eq!(bell[0].card.as_ref(), Some(&card.id));
    assert_eq!(bell[0].action, action);
}

#[test]
fn it_shares_the_rate_limit_of_notify() {
    let w = in_dev_loop();
    for i in 0..5 {
        w.provider.push_tool_call(
            &format!("toolu_{i}"),
            "papote__notify",
            json!({ "title": format!("n{i}") }),
        );
    }
    restart_call(&w, "toolu_5");
    w.provider.push_text("Done.");
    w.send("Notify, then restart.");
    assert_eq!(result_of(&w, "toolu_5"), (RATE_LIMITED.into(), true));
    assert_eq!(w.cards().len(), 5);
}

#[test]
fn notify_cannot_raise_the_app_action() {
    let w = in_dev_loop();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__notify",
        json!({ "title": "Restart", "action": { "label": "Go", "app": "dev-restart" } }),
    );
    w.provider.push_text("Done.");
    w.send("Restart.");
    assert_eq!(
        result_of(&w, "toolu_1"),
        (crate::notify::APP_ACTION_REFUSED.into(), true)
    );
    assert!(w.cards().is_empty());
}
