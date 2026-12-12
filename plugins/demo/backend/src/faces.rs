//! The faces of the dice, lent by another plugin. The demo `requires` `dice-faces` and offers it
//! a slot, `demo.face` (plugin.json, `offer`): after each roll it asks the core to call the
//! slot's contributors (`slot.call`, allowed for the slot's owner only) with the values rolled,
//! and dice-faces answers the picture of each die. The demo never talks to dice-faces itself.
//!
//! `requires` only guarantees dice-faces is *added*; it can still be switched off, fail or answer
//! badly. So a lookup never fails the roll: it answers either the faces or why there are none,
//! and the views then draw plain numbers and say why.

use crate::dice::Roll;
use serde_json::{Value, json};

/// The slot the demo offers: `offer.face` in plugin.json, `demo.face` to the core.
pub const SLOT: &str = "demo.face";

/// The longest face kept, in characters. Another plugin's answer is untrusted input: bound it
/// before it goes into the card (256 KiB at most), the `rolled` event (64 KiB) and the journal.
pub const MAX_FACE: usize = 8;
/// The longest reason kept, in characters, for the same reason.
pub const MAX_WHY: usize = 200;

/// The core's `slot.call` as the logic uses it: the params as JSON, the answer as JSON, an error
/// as its message. The component's import in the entry, a fake in tests.
pub type SlotCall = Box<dyn FnMut(&Value) -> Result<Value, String>>;

/// The picture of each die of `roll` (`None`: dice-faces has none for it), or why none came.
pub fn lookup(call: &mut SlotCall, roll: &Roll) -> Result<Vec<Option<String>>, String> {
    let params = json!({ "slot": SLOT, "args": { "values": roll.rolls, "sides": roll.sides } });
    let answer = call(&params).map_err(|why| format!("slot.call failed: {why}"))?;
    let Some(first) = answer["results"].as_array().and_then(|r| r.first()) else {
        // No contributor answered: say what the core reported, else that nobody fills the slot.
        return Err(match answer["errors"].as_array().and_then(|e| e.first()) {
            Some(e) => format!("{}: {}", e["plugin"].as_str().unwrap_or("a plugin"), e["message"].as_str().unwrap_or("failed")),
            None => format!("no plugin fills the slot {SLOT} (dice-faces is off or not added)"),
        });
    };
    read(&first["result"], roll.rolls.len()).ok_or_else(|| "dice-faces answered something unexpected".to_owned())
}

/// `{ faces: [string | null] }` with one entry per die, each at most [`MAX_FACE`] characters.
fn read(result: &Value, count: usize) -> Option<Vec<Option<String>>> {
    let faces: Option<Vec<Option<String>>> = result["faces"]
        .as_array()?
        .iter()
        .map(|f| match f {
            Value::Null => Some(None),
            Value::String(s) if s.chars().count() <= MAX_FACE => Some(Some(s.clone())),
            _ => None,
        })
        .collect();
    faces.filter(|f| f.len() == count)
}

/// `why` cut to [`MAX_WHY`] characters, with `…` when cut.
fn bounded(why: String) -> String {
    if why.chars().count() <= MAX_WHY {
        return why;
    }
    let mut cut: String = why.chars().take(MAX_WHY - 1).collect();
    cut.push('…');
    cut
}

/// Gives `roll` its faces, or the reason it has none (never both).
pub fn attach(call: &mut SlotCall, roll: &mut Roll) {
    match lookup(call, roll) {
        Ok(faces) => (roll.faces, roll.faces_why) = (Some(faces), None),
        Err(why) => {
            let why = bounded(why);
            eprintln!("demo: no dice faces: {why}");
            (roll.faces, roll.faces_why) = (None, Some(why));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::roll;

    fn answering(answer: Result<Value, String>) -> SlotCall {
        Box::new(move |_| answer.clone())
    }

    #[test]
    fn asks_the_slot_with_the_values_and_keeps_what_comes_back() {
        let mut call: SlotCall = Box::new(|p| {
            assert_eq!(*p, json!({ "slot": "demo.face", "args": { "values": [4, 1], "sides": 6 } }));
            Ok(json!({ "results": [{ "plugin": "dice-faces", "result": { "faces": ["⚃", null] } }], "errors": [] }))
        });
        let mut n = 0;
        let mut r = roll(2, 6, move || {
            n += 3;
            n
        });
        assert_eq!(r.rolls, [4, 1]);
        attach(&mut call, &mut r);
        assert_eq!(r.faces, Some(vec![Some("⚃".to_owned()), None]));
        assert_eq!(r.faces_why, None);
    }

    #[test]
    fn a_missing_failed_or_odd_dice_faces_leaves_numbers_and_a_reason() {
        let cases = [
            (Err("boom".to_owned()), "slot.call failed: boom"),
            (
                Ok(json!({ "results": [], "errors": [] })),
                "no plugin fills the slot demo.face (dice-faces is off or not added)",
            ),
            (
                Ok(json!({ "results": [], "errors": [{ "plugin": "dice-faces", "message": "timed out" }] })),
                "dice-faces: timed out",
            ),
            (
                Ok(json!({ "results": [{ "result": { "faces": ["⚀"] } }] })),
                "dice-faces answered something unexpected",
            ),
            (
                Ok(json!({ "results": [{ "result": { "faces": [1, 2] } }] })),
                "dice-faces answered something unexpected",
            ),
        ];
        for (answer, why) in cases {
            let mut r = roll(2, 6, || 0);
            attach(&mut answering(answer), &mut r);
            assert_eq!((r.faces, r.faces_why.as_deref()), (None, Some(why)));
        }
    }

    #[test]
    fn an_oversized_face_or_reason_from_another_plugin_is_bounded() {
        let mut r = roll(1, 6, || 0);
        let long = "⚀".repeat(MAX_FACE + 1);
        attach(&mut answering(Ok(json!({ "results": [{ "result": { "faces": [long] } }] }))), &mut r);
        assert_eq!((r.faces, r.faces_why.as_deref()), (None, Some("dice-faces answered something unexpected")));

        let mut r = roll(1, 6, || 0);
        let fits = "⚀".repeat(MAX_FACE);
        attach(&mut answering(Ok(json!({ "results": [{ "result": { "faces": [fits] } }] }))), &mut r);
        assert_eq!(r.faces, Some(vec![Some(fits)]));

        let mut r = roll(1, 6, || 0);
        let message = "x".repeat(100_000);
        attach(
            &mut answering(Ok(json!({ "results": [], "errors": [{ "plugin": "dice-faces", "message": message }] }))),
            &mut r,
        );
        let why = r.faces_why.unwrap();
        assert_eq!(why.chars().count(), MAX_WHY);
        assert!(why.starts_with("dice-faces: xxx") && why.ends_with('…'), "{why}");
    }
}
