//! What the SDK's `Args` does not read: a panel's height, and whole numbers that fit a `u32`.

use crate::model::Height;
use papote_plugin_sdk::Args;
use serde_json::Value;
use std::ops::RangeInclusive;

/// `"fit"` or 1 to 8 rows; a number given as text (`"3"`) is read too.
pub fn opt_height(args: Args, key: &str) -> Result<Option<Height>, String> {
    match args.get(key) {
        None => Ok(None),
        Some(Value::String(s)) if s != "fit" => s
            .parse::<u64>()
            .map_err(|_| format!("{key} is \"fit\" or 1 to 8"))
            .and_then(|n| Height::parse(&Value::from(n)).map(Some)),
        Some(v) => Height::parse(v).map(Some).map_err(|e| format!("{key}: {e}")),
    }
}

/// A whole number in `range`, as the model holds it.
pub fn opt_u32(args: Args, key: &str, range: RangeInclusive<u32>) -> Result<Option<u32>, String> {
    let wide = u64::from(*range.start())..=u64::from(*range.end());
    // `range` is of u32s, so what `opt_int` accepts fits.
    Ok(args.opt_int(key, wide)?.map(|n| n as u32))
}

/// A required whole number in `range`.
pub fn int_u32(args: Args, key: &str, range: RangeInclusive<u32>) -> Result<u32, String> {
    opt_u32(args, key, range)?.ok_or_else(|| format!("{key} is required"))
}
