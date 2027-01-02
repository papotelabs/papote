//! Permission items (wiki: Permissions and approval levels, build order step 1): one vocabulary
//! for what may be done in Papote, as pure logic.
//!
//! - [`Item`]: a kind and a target, `kind:target`, a value or a glob; [`Act`] is one that is a
//!   value, what is checked.
//! - Matching: [`Item::covers`] and [`Item::precision`].
//! - [`Permissions`]: a plugin's Granted and Blocked lists.
//! - [`RiskSizes`]: the table of sizes, and [`Size`].
//! - [`ApprovalLevel`]: rules, the locked rows, the [`Preset`]s.
//! - [`Item::words`]: the sentence for the person.
//! - [`account`]: the `account` kind's scopes, their sizes and words, and where a request with
//!   scopes stands.

pub mod account;
mod cover;
pub mod former;
mod item;
pub mod legacy;
mod level;
mod list;
pub mod request;
mod size;
mod target;
mod words;

#[cfg(test)]
mod deny_tests;
#[cfg(test)]
mod level_tests;
#[cfg(test)]
mod locked_own_tests;
#[cfg(test)]
mod never_ask_tests;
#[cfg(test)]
mod pathext_tests;
#[cfg(test)]
mod permissions_tests;
#[cfg(test)]
mod preset_tests;
#[cfg(test)]
mod size_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod words_tests;

pub use cover::{Precision, host_glob_covers, network_exceptions};
pub(crate) use cover::{globs_meet, text_covers};
pub use item::{Act, Item, ItemError, Kind};
pub(crate) use level::hides;
pub use level::{
    ApprovalLevel, Matched, NeverUsed, Preset, Rule, SizeCondition, State, Verdict, locked_rules,
};
pub use list::{Decision, Permissions};
pub(crate) use size::sized_core_tools;
pub use size::{ALWAYS_LARGE_SETTINGS, RiskSizes, Size, SizeRow};
pub(crate) use target::strip_pathext;
