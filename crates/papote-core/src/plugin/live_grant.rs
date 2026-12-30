//! What a running runner honours beyond its start configuration (wiki: Plugin sandbox ›
//! Refusals and the card: "Network, program and secret grants apply at once").
//!
//! A runner is started from the recorded grant ([`super::sandbox::start_config`]). Two answers
//! to a `permission-refused` card widen what it may reach while it runs:
//! - **Always allow** writes the grant; the host then sends the running runner the network,
//!   programs and secrets of the new grant;
//! - **Allow once** lends a host, a program or a secret for the rest of one turn
//!   ([`Allowances`]); the host adds the lent ones to what it sends, and to each start's
//!   configuration while the turn lasts, and withdraws them when the turn ends.
//!
//! Either way the host sends one notification, [`GRANT_UPDATE`], whose params are a whole
//! [`LiveGrant`]: the runner replaces its three lists with it. Files are not in it: the
//! component's folders are fixed when it is instantiated, so a file grant waits for the next
//! start.

use super::added::PluginGrant;
use super::refused::Addition;
use super::sandbox::{
    GrantError, GrantedProgram, NetworkEntry, blocked_programs, network_entries, programs,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The notification the host sends a runner with what it may reach now (params:
/// [`LiveGrant`]). Read by the runner's router, never relayed to the component.
pub const GRANT_UPDATE: &str = "grant.update";

/// The network, programs and secrets a runner honours from now on, replacing those it had.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LiveGrant {
    /// The hosts and addresses it may reach.
    pub network: Vec<NetworkEntry>,
    /// The programs it may run, with their recorded paths.
    pub programs: Vec<GrantedProgram>,
    /// The program items of its Blocked list, as [`super::sandbox::StartConfig`] has them: a
    /// program blocked or unblocked while it runs changes the state the runner answers at once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_programs: Vec<crate::permission_items::Item>,
    /// The ids of the secrets it may read.
    pub secrets: Vec<String>,
}

impl LiveGrant {
    /// What `grant` allows, as the start configuration would say it.
    pub fn of(grant: &PluginGrant) -> Result<Self, GrantError> {
        Ok(Self {
            network: network_entries(grant)?,
            programs: programs(grant)?,
            blocked_programs: blocked_programs(grant),
            secrets: grant
                .permissions
                .secrets
                .iter()
                .map(|s| s.id.clone())
                .collect(),
        })
    }
}

/// What **Allow once** lent a plugin in one workspace for the turns still running: hosts,
/// programs (with where each was found, or `None`) and secret ids. Never written to the store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allowances {
    /// `network` entries.
    pub network: Vec<String>,
    /// Program names, with the path found when the person allowed it.
    pub programs: BTreeMap<String, Option<PathBuf>>,
    /// Secret ids.
    pub secrets: Vec<String>,
}

impl Allowances {
    /// Whether nothing is lent.
    pub fn is_empty(&self) -> bool {
        self.network.is_empty() && self.programs.is_empty() && self.secrets.is_empty()
    }

    /// Lends `addition` too; a file is never lent (it would apply only at the next start).
    /// `path` is where a program was found: a program lent again keeps the path found before
    /// when it was not found this time.
    pub fn lend(&mut self, addition: &Addition, path: Option<PathBuf>) {
        match addition {
            Addition::Network(entry) if !self.network.contains(entry) => {
                self.network.push(entry.clone());
            }
            Addition::Program(name) => {
                let found = self.programs.entry(name.clone()).or_default();
                if path.is_some() {
                    *found = path;
                }
            }
            Addition::Secret(id) if !self.secrets.contains(id) => self.secrets.push(id.clone()),
            _ => {}
        }
    }
}

impl PluginGrant {
    /// This grant with `lent` added, for a start or a [`LiveGrant`] while a turn lends it.
    /// What cannot be added (it would not read as a grant entry) is left out.
    pub fn widened(&self, lent: &Allowances) -> PluginGrant {
        let mut grant = self.clone();
        let additions = lent
            .network
            .iter()
            .map(|n| Addition::Network(n.clone()))
            .chain(lent.programs.keys().map(|p| Addition::Program(p.clone())))
            .chain(lent.secrets.iter().map(|s| Addition::Secret(s.clone())));
        for addition in additions {
            let mut next = grant.permissions.clone();
            if addition.add_to(&mut next).is_err() {
                continue;
            }
            grant.replace_permissions(next);
            if let Addition::Program(name) = &addition
                && let Some(Some(path)) = lent.programs.get(name)
            {
                grant
                    .program_paths
                    .entry(name.clone())
                    .or_insert_with(|| path.clone());
            }
        }
        grant
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::manifest::BackendKind;
    use crate::plugin::names::PluginId;
    use crate::plugin::permissions::Permissions;
    use crate::plugin::sandbox::NetworkScheme;
    use crate::time::Timestamp;

    fn grant() -> PluginGrant {
        PluginGrant {
            plugin: PluginId::parse("git").unwrap(),
            version: "1.0.0".into(),
            permissions: Permissions {
                network: vec!["https://example.org".into()],
                ..Default::default()
            },
            program_paths: BTreeMap::new(),
            program_checks: Vec::new(),
            backend: BackendKind::Wasm,
            component_sha256: Some("00".into()),
            pins_updates: true,
            added_at: Timestamp(0),
            allowed_tools: Default::default(),
            items: Default::default(),
            power: false,
            place: None,
        }
    }

    #[test]
    fn a_lent_host_program_and_secret_are_honoured_with_the_grant() {
        let mut lent = Allowances::default();
        assert!(lent.is_empty());
        lent.lend(&Addition::Network("tcp://db.local:5432".into()), None);
        lent.lend(
            &Addition::Program("git".into()),
            Some(PathBuf::from("/usr/bin/git")),
        );
        lent.lend(&Addition::Secret("token".into()), None);
        // A file is never lent.
        lent.lend(
            &Addition::Files {
                folder: "/w".into(),
                access: crate::plugin::activity::FileAccess::Write,
            },
            None,
        );
        let live = LiveGrant::of(&grant().widened(&lent)).unwrap();
        assert_eq!(live.network.len(), 2);
        assert_eq!(live.network[1].scheme, NetworkScheme::Tcp);
        assert_eq!(
            live.programs,
            vec![GrantedProgram {
                name: "git".into(),
                path: Some(PathBuf::from("/usr/bin/git")),
                optional: false,
            }]
        );
        assert_eq!(live.secrets, vec!["token".to_owned()]);
        // The recorded grant itself is unchanged, and has no file root added.
        assert!(grant().widened(&lent).permissions.files.write.is_empty());
        assert_eq!(LiveGrant::of(&grant()).unwrap().network.len(), 1);
    }

    #[test]
    fn a_program_lent_again_unfound_keeps_the_path_found_first() {
        let git = Addition::Program("git".into());
        let mut lent = Allowances::default();
        lent.lend(&git, None);
        assert_eq!(lent.programs["git"], None);
        lent.lend(&git, Some(PathBuf::from("/usr/bin/git")));
        lent.lend(&git, None);
        assert_eq!(lent.programs["git"], Some(PathBuf::from("/usr/bin/git")));
        let widened = grant().widened(&lent);
        assert_eq!(
            widened.program_paths.get("git"),
            Some(&PathBuf::from("/usr/bin/git"))
        );
    }
}
