//! The dice themselves: reading `{ count?, sides? }` and rolling.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// One roll: what `roll` answers and the "dice" card's `data` (`Roll` in shared/types.ts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roll {
    pub count: u32,
    pub sides: u32,
    pub rolls: Vec<u32>,
    pub total: u32,
    /// The picture of each die, lent by dice-faces (faces.rs); `None` inside: it has none for that die.
    pub faces: Option<Vec<Option<String>>>,
    /// Why `faces` is `None` when the lookup failed; absent for a roll made before faces existed.
    pub faces_why: Option<String>,
}

impl Roll {
    pub fn to_json(&self) -> Value {
        let mut json = json!({ "count": self.count, "sides": self.sides, "rolls": self.rolls, "total": self.total });
        if let Some(faces) = &self.faces {
            json["faces"] = json!(faces);
        }
        if let Some(why) = &self.faces_why {
            json["facesWhy"] = json!(why);
        }
        json
    }

    /// Reads a roll back from its JSON (a line of the journal), checking it.
    pub fn from_json(value: &Value) -> Option<Roll> {
        let count = u32::try_from(value["count"].as_u64()?).ok()?;
        let sides = u32::try_from(value["sides"].as_u64()?).ok()?;
        let rolls = value["rolls"]
            .as_array()?
            .iter()
            .map(|r| r.as_u64().and_then(|r| u32::try_from(r).ok()))
            .collect::<Option<Vec<u32>>>()?;
        let total = u32::try_from(value["total"].as_u64()?).ok()?;
        // A journal line from before faces, or with odd ones, simply has none.
        let faces = value["faces"].as_array().and_then(|f| {
            f.iter()
                .map(|f| if f.is_null() { Some(None) } else { f.as_str().map(|s| Some(s.to_owned())) })
                .collect()
        });
        let faces_why = value["facesWhy"].as_str().map(str::to_owned);
        (rolls.len() == count as usize).then_some(Roll {
            count,
            sides,
            rolls,
            total,
            faces,
            faces_why,
        })
    }

    /// `2d6`.
    pub fn dice(&self) -> String {
        format!("{}d{}", self.count, self.sides)
    }

    /// `3, 5`.
    pub fn faces(&self) -> String {
        self.rolls.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
    }
}

/// Reads `{ count?, sides? }`: 1 to 10 dice of 2 to 100 sides; 1d6 by default. Any other key is
/// refused, as the tool's schema (`additionalProperties: false`) says.
pub fn read_dice(args: &Value) -> Result<(u32, u32), String> {
    let args = Args::new(args);
    args.only(&["count", "sides"])?;
    let count = args.opt_int("count", 1..=10)?.unwrap_or(1);
    let sides = args.opt_int("sides", 2..=100)?.unwrap_or(6);
    // Within the ranges just checked.
    Ok((count as u32, sides as u32))
}

/// Rolls `count` dice of `sides` sides with `random`, a source of random 64-bit numbers
/// (`papote_plugin_sdk::ids::random_u64` in the component; the modulo's bias is below 1 in 10^17).
pub fn roll(count: u32, sides: u32, mut random: impl FnMut() -> u64) -> Roll {
    let rolls: Vec<u32> = (0..count).map(|_| 1 + (random() % u64::from(sides)) as u32).collect();
    let total = rolls.iter().sum();
    Roll {
        count,
        sides,
        rolls,
        total,
        faces: None,
        faces_why: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_defaults_and_bounds() {
        assert_eq!(read_dice(&json!({})), Ok((1, 6)));
        assert_eq!(read_dice(&json!({ "count": 3, "sides": 20 })), Ok((3, 20)));
        assert_eq!(read_dice(&json!({ "count": null })), Ok((1, 6)));
        for bad in [
            json!({ "count": 11 }),
            json!({ "count": 0 }),
            json!({ "sides": 1 }),
            json!({ "count": 2.5 }),
            json!({ "sides": "6" }),
            json!({ "count": 2, "colour": "red" }),
        ] {
            assert!(read_dice(&bad).is_err(), "{bad}");
        }
        assert_eq!(read_dice(&json!({ "count": 99 })).unwrap_err(), "count must be a whole number from 1 to 10");
    }

    #[test]
    fn rolls_within_the_faces() {
        let mut n = 0u64;
        let r = roll(4, 6, || {
            n += 5;
            n
        });
        assert_eq!(r.rolls, [6, 5, 4, 3]); // 5, 10, 15, 20 mod 6, plus one
        assert_eq!(r.total, 18);
        assert_eq!(r.dice(), "4d6");
        assert_eq!(r.faces(), "6, 5, 4, 3");
    }

    #[test]
    fn a_roll_goes_to_json_and_back() {
        let r = roll(2, 8, || 3);
        assert_eq!(Roll::from_json(&r.to_json()), Some(r));
        assert_eq!(Roll::from_json(&json!({ "count": 2, "sides": 6, "rolls": [1], "total": 1 })), None);
        assert_eq!(Roll::from_json(&json!("x")), None);
    }
}
