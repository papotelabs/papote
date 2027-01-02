//! The provider whose id is the plugin's own id, asked of the core through
//! `papote:plugin/provider`: [`detect`] has Papote check it again after the plugin changed what it
//! offers (a model downloaded or deleted), so every window's model lists follow with no press of
//! **Detect** in Settings. It needs `capability:provider.detect` in the manifest (small), and
//! works from any message, a timer's tick included:
//!
//! ```ignore
//! // After a download ended (a timer saw it), from the plugin's own code:
//! match papote_plugin_sdk::provider::detect() {
//!     Ok(done) if done.pending => {} // checked when the 10 s gap ends
//!     Ok(_) => {}                     // checked and applied
//!     Err(why) => eprintln!("the models were not detected again: {why}"),
//! }
//! ```
//!
//! Ask once after each change rather than poll: a check starts at most once per 10 s, and a
//! request while one runs or sooner than that after the last start is merged into one more
//! check at the end of the gap. A native backend sends the same `provider.detect` on its channel.

use serde_json::Value;

/// What `provider.detect` answered: the provider checked and whether that is done. Never a key,
/// a path or the model list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    /// The provider checked: the plugin's own id.
    pub provider: String,
    /// `true`: its check is still to come or still runs (asked while one ran, less than 10 s
    /// after the last start, or it outlasted the wait) and is applied then; `false`: the check
    /// this request started ran and is applied.
    pub pending: bool,
}

impl Detected {
    /// `provider.detect`'s answer (`{ "provider", "pending" }`) read; `None` for another shape.
    pub fn from_value(answer: &Value) -> Option<Self> {
        Some(Self {
            provider: answer.get("provider")?.as_str()?.to_owned(),
            pending: answer.get("pending")?.as_bool()?,
        })
    }
}

/// Has Papote check again the provider whose id is this plugin's, alone, as **Detect** does for
/// it. `Err`: not granted `capability:provider.detect`, the plugin's id is no provider Papote
/// runs, or the check could not be applied, in the core's words.
#[cfg(target_arch = "wasm32")]
pub fn detect() -> Result<Detected, String> {
    let answer = crate::component::provider::detect("{}")?;
    let answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
    Detected::from_value(&answer).ok_or_else(|| format!("provider.detect answered {answer}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_answer_is_read_and_another_shape_is_not() {
        assert_eq!(
            Detected::from_value(&json!({ "provider": "x", "pending": true })),
            Some(Detected {
                provider: "x".into(),
                pending: true
            })
        );
        assert_eq!(Detected::from_value(&json!({ "provider": "x" })), None);
        assert_eq!(
            Detected::from_value(&json!({ "provider": 1, "pending": false })),
            None
        );
    }
}
