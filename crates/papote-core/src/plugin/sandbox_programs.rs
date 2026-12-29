//! The programs of a runner's start configuration and live grant ([`super::StartConfig`],
//! [`crate::plugin::live_grant::LiveGrant`]): what the plugin may run, and what the person
//! blocked, so that `process.program-status-of` tells the four states apart (wiki: Plugin
//! sandbox › Programs).
//!
//! How each case of a program reads, from the grant as recorded:
//! - an `always` entry, or a `detect` (optional) one the person left ticked on the add card: in
//!   Granted, so listed, with its recorded path or none (the last detection did not find it);
//!   the runner answers `ready` or `missing`;
//! - a `detect` entry left unticked on the add card, or one the person removed: out of Granted,
//!   so not listed; the runner answers `not-granted`;
//! - one the person blocked: out of Granted (**Block** takes it out) and covered by a Blocked
//!   item, which [`blocked_programs`] hands the runner; the runner answers `blocked`.

use super::GrantError;
use super::GrantedProgram;
use crate::permission_items::{Act, Decision, Item, Kind};
use crate::plugin::added::PluginGrant;
use crate::plugin::permissions::parse_program;

/// The granted programs, with the paths the grant recorded: every `always` entry, then every
/// `detect` entry the grant holds, marked optional. A `detect` entry with no recorded path is
/// listed too, with none: granted but not found, which the runner answers as `missing` and, being
/// optional, with no **Detect again** notice. A name the grant's own lists decide as Blocked (a
/// Blocked item as precise as the granted one) is left out, as a run of it would be refused.
pub(crate) fn programs(grant: &PluginGrant) -> Result<Vec<GrantedProgram>, GrantError> {
    let recorded = &grant.program_paths;
    let lists = grant.item_lists();
    let mut out: Vec<GrantedProgram> = Vec::new();
    let entries = [
        (&grant.permissions.programs.always, true),
        (&grant.permissions.programs.detect, false),
    ];
    for (list, always) in entries {
        for text in list {
            let name = parse_program(text).map_err(GrantError::Program)?.name;
            let blocked = program_act(&name).is_some_and(|a| lists.decide(&a) == Decision::Blocked);
            if blocked || out.iter().any(|p| p.name == name) {
                continue;
            }
            out.push(GrantedProgram {
                path: recorded.get(&name).cloned(),
                name,
                optional: !always,
            });
        }
    }
    Ok(out)
}

/// The program items of the grant's Blocked list, globs included (`program:*`), for the runner
/// to answer `blocked` without asking the core ([`program_blocked`]).
pub fn blocked_programs(grant: &PluginGrant) -> Vec<Item> {
    let blocked = grant.blocked_items().iter();
    blocked
        .filter(|i| i.kind() == Kind::Program)
        .cloned()
        .collect()
}

/// Whether one of `blocked` ([`blocked_programs`]) covers the program `name`. Read by the
/// runner only for a name its granted programs do not list, so a granted program that a Blocked
/// glob also covers stays granted, as the lists decide it. `false` for a name that is no program
/// item (empty, a path).
pub fn program_blocked(blocked: &[Item], name: &str) -> bool {
    program_act(name).is_some_and(|act| blocked.iter().any(|b| b.covers(act.item())))
}

/// The act of running `name`, when it reads as one.
fn program_act(name: &str) -> Option<Act> {
    Act::parse(&format!("program:{name}")).ok()
}

#[cfg(test)]
#[path = "sandbox_programs_tests.rs"]
mod tests;
