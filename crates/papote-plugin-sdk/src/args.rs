//! A handler's or tool's arguments, checked as its schema says. The core does not validate them
//! against the input schema, so a plugin refuses a missing, unknown or mistyped one by name; the
//! messages here are those sentences, for the model or the view to read.

use serde_json::{Map, Value};
use std::ops::RangeInclusive;

/// The key MCP reserves for metadata beside the arguments, never an argument itself.
const META: &str = "_meta";

/// The arguments of one call, borrowed: an object, or none (params that are not an object read
/// as no argument; [`Args::object`] refuses them).
#[derive(Debug, Clone, Copy)]
pub struct Args<'a>(Option<&'a Map<String, Value>>, &'a Value);

impl<'a> Args<'a> {
    /// Reads `params`.
    pub fn new(params: &'a Value) -> Args<'a> {
        Args(params.as_object(), params)
    }

    /// Refuses params that are neither an object nor absent.
    pub fn object(&self) -> Result<(), String> {
        match self.1 {
            Value::Null | Value::Object(_) => Ok(()),
            _ => Err("the arguments must be an object".into()),
        }
    }

    /// Refuses params that are not an object, or that hold a key not in `known`
    /// (`additionalProperties: false`); the message says "this takes …". `_meta` is never an
    /// argument: MCP reserves it, and the host sets it on a handler call the person made
    /// (`papote/actsForPerson`), so it is let through whatever `known` says.
    pub fn only(&self, known: &[&str]) -> Result<(), String> {
        self.only_for(known, "this")
    }

    /// [`Args::only`], the message naming what takes the arguments: `taker` "this tool" says
    /// "unknown argument "x": this tool takes a, b". The noun is given per call rather than
    /// kept in `Args`, which costs a component that never uses it nothing.
    pub fn only_for(&self, known: &[&str], taker: &str) -> Result<(), String> {
        self.object()?;
        match self
            .0
            .into_iter()
            .flat_map(Map::keys)
            .find(|k| k.as_str() != META && !known.contains(&k.as_str()))
        {
            Some(k) if known.is_empty() => {
                Err(format!("unknown argument {k:?}: {taker} takes none"))
            }
            Some(k) => Err(format!(
                "unknown argument {k:?}: {taker} takes {}",
                known.join(", ")
            )),
            None => Ok(()),
        }
    }

    /// The value of `key`; `None` when absent or `null`.
    pub fn get(&self, key: &str) -> Option<&'a Value> {
        self.0?.get(key).filter(|v| !v.is_null())
    }

    /// A required string.
    pub fn string(&self, key: &str) -> Result<&'a str, String> {
        self.opt_string(key)?
            .ok_or_else(|| format!("{key} is required"))
    }

    /// An optional string.
    pub fn opt_string(&self, key: &str) -> Result<Option<&'a str>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(format!("{key} must be a string")),
        }
    }

    /// An optional boolean.
    pub fn opt_bool(&self, key: &str) -> Result<Option<bool>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            Some(_) => Err(format!("{key} must be true or false")),
        }
    }

    /// An optional boolean, false when absent.
    pub fn flag(&self, key: &str) -> Result<bool, String> {
        Ok(self.opt_bool(key)?.unwrap_or(false))
    }

    /// An optional whole number in `range`.
    pub fn opt_int(&self, key: &str, range: RangeInclusive<u64>) -> Result<Option<u64>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => match v.as_u64() {
                Some(n) if range.contains(&n) => Ok(Some(n)),
                _ => Err(format!(
                    "{key} must be a whole number from {} to {}",
                    range.start(),
                    range.end()
                )),
            },
        }
    }

    /// An optional whole number of at least `min`, with no upper bound.
    pub fn opt_int_at_least(&self, key: &str, min: u64) -> Result<Option<u64>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => match v.as_u64() {
                Some(n) if n >= min => Ok(Some(n)),
                _ => Err(format!("{key} must be a whole number of at least {min}")),
            },
        }
    }

    /// A required whole number in `range`.
    pub fn int(&self, key: &str, range: RangeInclusive<u64>) -> Result<u64, String> {
        self.opt_int(key, range)?
            .ok_or_else(|| format!("{key} is required"))
    }

    /// [`Args::opt_int`] for a model that holds a `u32`: the same check and message, and what
    /// it accepts fits, since `range` is of `u32`s.
    pub fn opt_int_u32(
        &self,
        key: &str,
        range: RangeInclusive<u32>,
    ) -> Result<Option<u32>, String> {
        let wide = u64::from(*range.start())..=u64::from(*range.end());
        self.opt_int(key, wide)?
            .map(|n| u32::try_from(n).map_err(|_| format!("{key} is out of range")))
            .transpose()
    }

    /// A required whole number in `range`, as a `u32`.
    pub fn int_u32(&self, key: &str, range: RangeInclusive<u32>) -> Result<u32, String> {
        self.opt_int_u32(key, range)?
            .ok_or_else(|| format!("{key} is required"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn refuses_unknown_keys_and_params_that_are_no_object() {
        let v = json!({ "a": 1, "b": null });
        assert_eq!(Args::new(&v).only(&["a", "b"]), Ok(()));
        assert_eq!(
            Args::new(&v).only(&["a"]).unwrap_err(),
            r#"unknown argument "b": this takes a"#
        );
        assert_eq!(
            Args::new(&v).only(&[]).unwrap_err(),
            r#"unknown argument "a": this takes none"#
        );
        assert_eq!(Args::new(&Value::Null).only(&[]), Ok(()));
        // The host's `_meta` on a call the person made is not an argument.
        let person = json!({ "a": 1, "_meta": { "papote/actsForPerson": true } });
        assert_eq!(Args::new(&person).only(&["a"]), Ok(()));
        assert_eq!(Args::new(&json!({ "_meta": {} })).only(&[]), Ok(()));
        assert_eq!(
            Args::new(&v).only_for(&["a"], "this tool").unwrap_err(),
            r#"unknown argument "b": this tool takes a"#
        );
        assert_eq!(
            Args::new(&v).only_for(&[], "this tool").unwrap_err(),
            r#"unknown argument "a": this tool takes none"#
        );
        assert_eq!(
            Args::new(&json!([1])).only(&["a"]).unwrap_err(),
            "the arguments must be an object"
        );
    }

    #[test]
    fn reads_typed_values_and_says_what_is_wrong() {
        let v = json!({ "s": "x", "b": true, "n": 3, "z": null, "f": 2.5 });
        let a = Args::new(&v);
        assert_eq!(
            (
                a.string("s"),
                a.opt_string("z"),
                a.flag("b"),
                a.flag("none")
            ),
            (Ok("x"), Ok(None), Ok(true), Ok(false))
        );
        assert_eq!(a.string("z").unwrap_err(), "z is required");
        assert_eq!(a.string("n").unwrap_err(), "n must be a string");
        assert_eq!(a.opt_bool("s").unwrap_err(), "s must be true or false");
        assert_eq!(a.int("n", 1..=10), Ok(3));
        assert_eq!(a.opt_int("z", 1..=10), Ok(None));
        for key in ["n", "f", "s"] {
            assert_eq!(
                a.opt_int(key, 4..=10).unwrap_err(),
                format!("{key} must be a whole number from 4 to 10")
            );
        }
        assert_eq!(Args::new(&json!("x")).get("s"), None);
        assert_eq!(a.opt_int_at_least("n", 3), Ok(Some(3)));
        assert_eq!(a.opt_int_at_least("z", 3), Ok(None));
        for key in ["n", "f", "s"] {
            assert_eq!(
                a.opt_int_at_least(key, 4).unwrap_err(),
                format!("{key} must be a whole number of at least 4")
            );
        }
        assert_eq!(a.opt_int_u32("n", 1..=4), Ok(Some(3)));
        assert_eq!(a.opt_int_u32("z", 1..=4), Ok(None));
        assert_eq!(a.int_u32("n", 3..=3), Ok(3));
        assert_eq!(a.int_u32("z", 1..=4).unwrap_err(), "z is required");
        assert_eq!(
            a.opt_int_u32("n", 4..=u32::MAX).unwrap_err(),
            format!("n must be a whole number from 4 to {}", u32::MAX)
        );
    }
}
