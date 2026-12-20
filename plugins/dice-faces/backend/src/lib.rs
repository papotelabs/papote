//! dice-faces' backend: it fills the demo plugin's slot `demo.face` (`kind: "one"`, data) with
//! the picture of a die. The demo calls it through the core's `slot.call` (it never reaches this
//! plugin directly) with `args` `{ values: [integer], sides: integer }`; the handler `face`
//! answers `{ faces: [string | null] }`, one entry per value, `null` where it has no picture.
//! No permission is needed: it reads and writes nothing.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

use papote_plugin_sdk::{Outbox, Plugin, RpcError};
use serde_json::{Value, json};

/// The six faces of a die, by value minus one.
const D6: [&str; 6] = ["⚀", "⚁", "⚂", "⚃", "⚄", "⚅"];

/// The picture of `value` on a die of `sides` sides: only a d6 has faces.
pub fn face(value: i64, sides: i64) -> Option<&'static str> {
    if sides != 6 {
        return None;
    }
    // `value` is the caller's: `i64::MIN - 1` would overflow.
    value.checked_sub(1).and_then(|i| usize::try_from(i).ok()).and_then(|i| D6.get(i)).copied()
}

/// Reads `{ values, sides }` and answers `{ faces }`.
pub fn faces(args: &Value) -> Result<Value, String> {
    let sides = args["sides"].as_i64().ok_or("sides must be a whole number")?;
    let values = args["values"].as_array().ok_or("values must be a list")?;
    let faces = values
        .iter()
        .map(|v| v.as_i64().ok_or("each value must be a whole number").map(|v| face(v, sides)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({ "faces": faces }))
}

pub struct DiceFaces;

impl Plugin for DiceFaces {
    const NAME: &'static str = "dice-faces";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    /// A slot contributor's handler gets `{ workspace, slot, args }`.
    fn handle(&mut self, method: &str, params: &Value, _out: &mut Outbox) -> Result<Value, RpcError> {
        match method {
            "face" => faces(&params["args"]).map_err(RpcError::invalid_params),
            _ => Err(RpcError::no_method(method)),
        }
    }
}

#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(DiceFaces => DiceFaces);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_d6_has_faces_and_other_dice_none() {
        assert_eq!(faces(&json!({ "sides": 6, "values": [1, 6] })).unwrap(), json!({ "faces": ["⚀", "⚅"] }));
        assert_eq!(faces(&json!({ "sides": 20, "values": [3] })).unwrap(), json!({ "faces": [null] }));
        assert_eq!(faces(&json!({ "sides": 6, "values": [7, 0] })).unwrap(), json!({ "faces": [null, null] }));
    }

    #[test]
    fn extreme_values_have_no_face_and_do_not_overflow() {
        assert_eq!(
            faces(&json!({ "sides": 6, "values": [i64::MIN, i64::MAX, -1] })).unwrap(),
            json!({ "faces": [null, null, null] })
        );
    }

    #[test]
    fn bad_args_are_refused_and_the_handler_answers_by_name() {
        assert!(faces(&json!({ "sides": "6", "values": [] })).is_err());
        assert!(faces(&json!({ "sides": 6, "values": ["1"] })).is_err());
        let mut out = Outbox::default();
        let args = json!({ "args": { "sides": 6, "values": [2] } });
        assert_eq!(DiceFaces.handle("face", &args, &mut out).unwrap(), json!({ "faces": ["⚁"] }));
        assert!(DiceFaces.handle("nope", &args, &mut out).is_err());
    }
}
