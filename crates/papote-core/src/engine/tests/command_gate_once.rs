//! A card of a level that asks once a turn covers the later runs of the same program with the
//! same first argument for the rest of the turn, and says so; a run with another first argument
//! asks again.

use super::command::cmd_world;
use super::command_gate::gate_answer;
use crate::choice::ApprovalMode;
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use serde_json::json;

#[test]
fn a_once_a_turn_card_says_what_it_covers_and_covers_only_the_same_subcommand() {
    let c = cmd_world();
    c.on_path(&["bash"]);
    c.mode(ApprovalMode::AskLarge);
    c.call("t1", json!({ "argv": ["bash", "-c", "ls"] }));
    c.call("t2", json!({ "argv": ["bash", "-c", "pwd"] }));
    c.call("t3", json!({ "argv": ["bash", "evil.sh"] }));
    c.w.provider.push_text("Done.");
    let run = c.w.send("Go.");
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting);
    let wire = serde_json::to_value(c.w.pending_card()).unwrap();
    let details = wire["data"]["details"].as_str().unwrap();
    assert!(
        details.contains("every later run of ` bash -c `") && details.contains("rest of this turn"),
        "{details}"
    );

    gate_answer(&c, ConfirmChoice::Confirm, None);
    // `bash -c pwd` went through on the first card; `bash evil.sh` asks again.
    assert_eq!(c.w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(c.fake.requests().len(), 2);
    gate_answer(&c, ConfirmChoice::Confirm, None);
    assert_eq!(c.w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(c.fake.requests().len(), 3);
}
