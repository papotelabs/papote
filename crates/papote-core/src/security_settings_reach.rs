//! The two steps of a `papote.set_security_settings` plan ([`crate::security_settings_plan`])
//! about what is reached rather than what is asked: Papote's own permissions in the workspace
//! (the programs and hosts `papote.run_trimmed` may reach) and the secrets whose value is
//! removed. Each name is checked against what is there: a program to take back that is not
//! granted, a secret no plugin declares, are refused with the valid ones.

use crate::agent_defaults_plan::{list, named};
use crate::command::grant::{CoreGrantChange, check_program_name};
use crate::permission_items::Item;
use crate::security_settings::{NO_SECRET_STORE, SecurityNow};
use crate::security_settings_effects::{Effect, Line};
use crate::security_settings_plan::{Op, Step};
use crate::security_settings_tool::{Area, SecretRef};
use std::collections::BTreeMap;

/// Why Papote's own permissions cannot be changed where the command tools are not served.
pub const NO_COMMANDS: &str = "Papote's own permissions are not available here: \
papote.run_trimmed is not served";

/// Why no secret is removed while the store is locked.
pub const STORE_LOCKED: &str = "the secret store is locked: nothing can be removed until the \
person unlocks it in Settings › Secrets";

fn item(text: &str) -> Result<Item, String> {
    Item::parse(text).map_err(|e| e.to_string())
}

fn both(what: &str, name: &str) -> String {
    format!("invalid params: papotePermissions names {what} {name:?} to add and to take back")
}

/// The step that changes Papote's own permissions, with only the entries that change
/// something, unless there is none. Checked as `settings.changeCoreGrant` checks them.
pub(crate) fn permission_step(
    now: &SecurityNow,
    wanted: &CoreGrantChange,
) -> Result<Option<Step>, String> {
    if *wanted == CoreGrantChange::default() {
        return Ok(None);
    }
    let grant = now.grant.as_ref().ok_or(NO_COMMANDS)?;
    if let Some(name) = wanted
        .add_programs
        .iter()
        .find(|n| wanted.remove_programs.contains(n))
    {
        return Err(both("the program", name));
    }
    if let Some(host) = wanted
        .add_network
        .iter()
        .find(|h| wanted.remove_network.contains(h))
    {
        return Err(both("the host", host));
    }
    let mut change = CoreGrantChange::default();
    let mut lines = Vec::new();
    // What is blocked once the change is applied: an addition it still blocks is refused.
    let mut blocked = grant.blocked.clone();
    for text in &wanted.unblock {
        let lifted = item(text)?;
        if !blocked.contains(&lifted) {
            return Err(format!(
                "{lifted} is not blocked here; what is blocked: {}",
                list(grant.blocked.iter().map(Item::to_string))
            ));
        }
        blocked.retain(|b| *b != lifted);
        lines.push(Line::new(
            Effect::Widens,
            format!(
                "`{lifted}` is no longer blocked: a command that names it asks, instead of \
                 being refused at once"
            ),
        ));
        change.unblock.push(lifted.to_string());
    }
    for name in &wanted.remove_programs {
        if !grant.grants_program(name) {
            return Err(format!(
                "program {name:?} is not granted here; the granted programs: {}",
                list(grant.programs.iter().cloned())
            ));
        }
        lines.push(Line::new(
            Effect::Narrows,
            format!("papote.run_trimmed no longer runs `{name}` without asking"),
        ));
        change.remove_programs.push(name.clone());
    }
    for host in &wanted.remove_network {
        if !grant.network.contains(host) {
            return Err(format!(
                "host {host:?} is not allowed here; the allowed hosts: {}",
                list(grant.network.iter().cloned())
            ));
        }
        lines.push(Line::new(
            Effect::Narrows,
            format!("its commands no longer reach `{host}`"),
        ));
        change.remove_network.push(host.clone());
    }
    for text in &wanted.block {
        let refused = item(text)?;
        if blocked.contains(&refused) {
            continue;
        }
        lines.push(Line::new(
            Effect::Narrows,
            format!("`{refused}` is blocked: refused at once, with no card"),
        ));
        change.block.push(refused.to_string());
        blocked.push(refused);
    }
    let still_blocked = |added: &Item| -> Result<(), String> {
        if blocked.contains(added) {
            return Err(format!(
                "{added} is blocked here: name it in unblock too, to lift the block"
            ));
        }
        Ok(())
    };
    for name in &wanted.add_programs {
        check_program_name(name)?;
        let added = item(&format!("program:{name}"))?;
        still_blocked(&added)?;
        if grant.grants_program(name) {
            continue;
        }
        let size = now.sizes.size_of(&added);
        lines.push(Line::new(
            Effect::Widens,
            format!("papote.run_trimmed may run `{name}` as the person ({size} permission)"),
        ));
        change.add_programs.push(name.clone());
    }
    for host in &wanted.add_network {
        if !grant.clone().add_host(host)? {
            continue;
        }
        if let Ok(added) = item(&format!("network:{host}")) {
            still_blocked(&added)?;
        }
        lines.push(Line::new(
            Effect::Widens,
            format!("its commands may reach `{host}`"),
        ));
        change.add_network.push(host.clone());
    }
    if change == CoreGrantChange::default() {
        return Ok(None);
    }
    // The grant's own checks, once more over the whole change: no card for one it refuses.
    grant.apply(&change, &BTreeMap::new())?;
    Ok(Some(Step {
        area: Area::PapotePermissions,
        title: "Papote's own permissions, in this workspace".to_owned(),
        lines,
        op: Op::CoreGrant(change),
    }))
}

/// One step per secret to remove that holds a value. A locked store is refused: what holds a
/// value is not known then, and nothing could be removed.
pub(crate) fn secret_steps(
    now: &SecurityNow,
    remove: &[SecretRef],
    steps: &mut Vec<Step>,
) -> Result<(), String> {
    if remove.is_empty() {
        return Ok(());
    }
    let secrets = now.secrets.as_ref().ok_or(NO_SECRET_STORE)?;
    for wanted in remove {
        let owner = secrets
            .plugins
            .iter()
            .find(|p| p.plugin == wanted.plugin)
            .ok_or_else(|| {
                format!(
                    "no plugin {:?} declares a secret; the plugins that do: {}",
                    wanted.plugin,
                    list(secrets.plugins.iter().map(|p| named(&p.plugin, &p.name)))
                )
            })?;
        let secret = owner
            .secrets
            .iter()
            .find(|s| s.id == wanted.id)
            .ok_or_else(|| {
                format!(
                    "{} declares no secret {:?}; its secrets: {}",
                    owner.plugin,
                    wanted.id,
                    list(owner.secrets.iter().map(|s| named(&s.id, &s.label)))
                )
            })?;
        match secret.set {
            // Unknown: a failed read of the keys is no proof that the value is gone.
            None => {
                return Err(match &secrets.unread {
                    Some(why) => format!(
                        "which secrets hold a value cannot be read now ({why}): nothing is \
                         removed; try again once the secret store reads"
                    ),
                    None => STORE_LOCKED.to_owned(),
                });
            }
            Some(false) => {}
            Some(true) => steps.push(Step {
                area: Area::Secrets,
                title: format!(
                    "Secret `secret:{}/{}` ({}) of {}",
                    owner.plugin, secret.id, secret.label, owner.name
                ),
                lines: vec![Line::new(
                    Effect::Narrows,
                    format!(
                        "its value is removed, and cannot be put back: {} reads it as not set \
                         until the person types it again in Settings",
                        owner.name
                    ),
                )],
                op: Op::RemoveSecret {
                    plugin: owner.plugin.clone(),
                    id: secret.id.clone(),
                },
            }),
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "security_settings_reach_tests.rs"]
mod tests;
