//! The step of a `papote.set_security_settings` plan ([`crate::security_settings_plan`]) about
//! what is reached rather than what is asked: the secrets whose value is removed. Each name is
//! checked against what is there: a secret no plugin declares is refused with the valid ones.
//! (Papote keeps no permissions of its own: the programs and hosts `papote.run_trimmed` reaches
//! are rules of the levels and items of Always deny, planned with them.)

use crate::agent_defaults_plan::{list, named};
use crate::security_settings::{NO_SECRET_STORE, SecurityNow};
use crate::security_settings_effects::{Effect, Line};
use crate::security_settings_plan::{Op, Step};
use crate::security_settings_tool::{Area, SecretRef};

/// Why no secret is removed while the store is locked.
pub const STORE_LOCKED: &str = "the secret store is locked: nothing can be removed until the \
person unlocks it in Settings › Secrets";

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
