//! The gate card of a `papote.set_security_settings` plan says plainly what widens and what
//! narrows, and the results say what changed, what was refused and what was not tried.

use super::*;
use crate::security_settings_plan::tests::{now, planned};
use serde_json::{Value, json};

#[test]
fn the_card_says_plainly_what_widens_and_what_narrows() {
    let input = json!({
        "approvalLevels": { "levels": [ { "id": "never", "everythingElse": "ask" } ],
            "alwaysDeny": ["program:docker"] },
        "riskSizes": { "rows": [ { "item": "program:bash", "size": "small" } ] },
        "secrets": { "remove": [ { "plugin": "github", "id": "token" } ] }
    });
    let plan = planned(&now(), input).unwrap();
    assert_eq!(plan.areas(), Area::ALL);
    let data = confirmation(&plan);
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert_eq!(data.tool.as_deref(), Some("papote.set_security_settings"));
    assert_eq!(
        data.action,
        "Change security settings: widens and narrows what agents may do"
    );
    assert_eq!(
        data.details,
        "**Widens**: agents and plugins do more without asking the person. **Narrows**: they \
         do less, or are asked more.\n\
         \n**Approval level Never ask (`never`), in this workspace only**\n\n\
         - **Narrows**: Everything else: allow → ask\n\
         - **Narrows**: a row asks again: giving a plugin a large permission, adding a large \
         tool, deleting a workspace and the person's own cards ask again\n\
         \n**Always deny, in this workspace only**\n\n\
         - **Narrows**: `program:docker`: always denied, with no card, whatever the level says\n\
         \n**Risk sizes**\n\n\
         - **Widens**: `program:bash`: large → small; Ask for shells: ask, once a turn → allow\n\
         - **Widens**: `program:bash`: large → small; `plugin.grant:*:program:bash`, large → \
         small: Only most important: ask → allow, Mine: ask → allow\n\
         \n**Secret `secret:github/token` (Token) of GitHub**\n\n\
         - **Narrows**: its value is removed, and cannot be put back: GitHub reads it as not \
         set until the person types it again in Settings\n"
    );

    // One way only is said in the action; a secret removed alone is "hard to undo".
    let only = |input: Value| confirmation(&planned(&now(), input).unwrap());
    let widened =
        only(json!({ "riskSizes": { "rows": [ { "item": "program:bash", "size": "small" } ] } }));
    assert_eq!(
        widened.action,
        "Change security settings: widens what agents may do"
    );
    let removed =
        only(json!({ "secrets": { "remove": [ { "plugin": "github", "id": "token" } ] } }));
    assert_eq!(
        removed.action,
        "Change security settings: narrows what agents may do"
    );
    assert_eq!(removed.why, ConfirmWhy::HardToUndo);
    // Acts the card cannot classify are said as "may widen", and read as widening.
    let mut mine = now();
    let rows = json!([ { "item": "program:*b", "state": "deny" },
        { "item": "program:a*", "state": "allow" } ]);
    mine.levels[4].rules = serde_json::from_value(rows).unwrap();
    let swap = json!({ "approvalLevels": { "levels": [ { "id": "mine", "rules": [
        { "item": "program:a*", "state": "allow" }, { "item": "program:*b", "state": "deny" } ] }
        ] } });
    let swapped = confirmation(&planned(&mine, swap).unwrap());
    assert_eq!(
        swapped.action,
        "Change security settings: may widen what agents may do"
    );
    assert!(
        swapped.details.contains("- **May widen**: acts that both"),
        "{}",
        swapped.details
    );
    assert!(
        swapped
            .details
            .contains(" **May widen**: the card cannot tell")
    );
    assert_eq!(swapped.why, ConfirmWhy::GrantsReach);

    // A long list is cut, and counted.
    // Deny rows only: Never ask still never asks, so every line is a row that narrows.
    let rules: Vec<Value> = (0..40)
        .map(|i| json!({ "item": format!("program:p{i}"), "state": "deny" }))
        .collect();
    let long =
        only(json!({ "approvalLevels": { "levels": [ { "id": "never", "rules": rules } ] } }));
    assert_eq!(long.details.matches("- **Narrows**").count(), 30);
    assert!(
        long.details.ends_with("- … and 10 more\n"),
        "{}",
        long.details
    );
}

#[test]
fn the_results_say_what_changed_what_was_refused_and_what_was_not_tried() {
    let input = json!({
        "approvalLevels": { "levels": [ { "id": "never", "everythingElse": "ask" } ],
            "alwaysDeny": ["program:docker"] },
        "secrets": { "remove": [ { "plugin": "github", "id": "token" } ] }
    });
    let plan = planned(&now(), input).unwrap();
    assert_eq!(
        changed_text(&plan, true),
        "Security settings changed, confirmed by the person. Approval level Never ask \
         (`never`), in this workspace only: Everything else: allow → ask (narrows); a row asks \
         again: giving a plugin a large permission, adding a large tool, deleting a workspace \
         and the person's own cards ask again (narrows). Always \
         deny, in this workspace only: `program:docker`: always denied, with no card, whatever \
         the level says (narrows). Secret `secret:github/token` (Token) of GitHub: its value \
         is removed, and cannot be put back: GitHub reads it as not set until the person types \
         it again in Settings (narrows). A turn running now in another conversation keeps the \
         level and the sizes it started with."
    );
    assert_eq!(
        failed_text(&plan, 1, "the store is read-only."),
        "Always deny, in this workspace only was not changed: the store is read-only. Changed \
         before it: Approval level Never ask (`never`), in this workspace only: Everything \
         else: allow → ask (narrows); a row asks again: giving a plugin a large permission, \
         adding a large tool, deleting a workspace and the person's own cards ask again \
         (narrows). Not tried: Secret `secret:github/token` (Token) of GitHub."
    );
    // Applied on a level that never asks: said, never "confirmed".
    assert!(
        changed_text(&plan, false)
            .starts_with("Security settings changed, not asked: this conversation's approval")
    );
    assert!(failed_text(&plan, 0, "no").contains("Nothing was changed."));
    assert_eq!(
        denied_text(&[Area::ApprovalLevels, Area::Secrets]),
        "refused by the agent's approval level: it may not change the approvalLevels and \
         secrets security settings. Only the person can change them, in Settings."
    );
    assert!(UNCHANGED.starts_with("Nothing to change"));
}
