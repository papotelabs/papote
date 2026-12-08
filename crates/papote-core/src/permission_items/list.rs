//! A plugin's permissions (wiki: Permissions and approval levels › 3): a Granted list and a
//! Blocked list, with the answer to "may its code reach this?".

use super::item::{Act, Item};
use serde::{Deserialize, Serialize};

/// What a plugin's permissions say about an act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    /// Its code may reach it, with no card.
    Granted,
    /// Refused at once, with no card.
    Blocked,
    /// Neither list covers it.
    NotListed,
}

/// The two plain lists of one plugin (or of Papote itself) in one workspace.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    /// What its code may reach.
    #[serde(default)]
    pub granted: Vec<Item>,
    /// What the person said **Never** to.
    #[serde(default)]
    pub blocked: Vec<Item>,
}

impl Permissions {
    /// Which list answers `act`: the item that covers it most precisely (a value beats a glob;
    /// between globs more literal characters win; the deepest folder wins for files). On a tie
    /// **Blocked** wins. An act neither list covers is [`Decision::NotListed`].
    pub fn decide(&self, act: &Act) -> Decision {
        let best = |list: &[Item]| {
            list.iter()
                .filter(|i| i.covers(act.item()))
                .map(Item::precision)
                .max()
        };
        match (best(&self.granted), best(&self.blocked)) {
            (None, None) => Decision::NotListed,
            (Some(_), None) => Decision::Granted,
            (None, Some(_)) => Decision::Blocked,
            (Some(g), Some(b)) if g > b => Decision::Granted,
            (Some(_), Some(_)) => Decision::Blocked,
        }
    }
}
