//! Whether a grant is in force for the copy of its plugin found now: the one question every
//! reader of the grants that makes a plugin act, or gives it something, asks
//! ([`InForce::held_back`]). The rule is [`super::grant_place::fits`]; the host says where the
//! copy lives ([`PluginHost::place_of`]).

use super::added::PluginGrant;
use super::grant_place::held_back;
use super::{PluginError, PluginHost};

/// The question asked of the host for each grant read from the store.
pub trait InForce {
    /// Why `grant` is held back: its copy is not the one found now ([`held_back`]); `None`
    /// when it is in force.
    fn held_back(&self, grant: &PluginGrant) -> Option<String>;

    /// `grants` without those held back: what may act.
    fn in_force(&self, grants: Vec<PluginGrant>) -> Vec<PluginGrant> {
        grants
            .into_iter()
            .filter(|g| self.held_back(g).is_none())
            .collect()
    }

    /// Refuses to give `grant` anything more (a permission, an account, an allowed tool, a
    /// program) while it is held back, saying why and what to do ([`PluginError::Unavailable`]).
    fn check_in_force(&self, grant: &PluginGrant) -> Result<(), PluginError> {
        match self.held_back(grant) {
            None => Ok(()),
            Some(why) => Err(PluginError::Unavailable(format!(
                "{} is held back in this workspace: {why}",
                grant.plugin
            ))),
        }
    }
}

impl<H: PluginHost + ?Sized> InForce for H {
    fn held_back(&self, grant: &PluginGrant) -> Option<String> {
        held_back(grant, self.place_of(grant.plugin.as_str()).as_ref())
    }
}
