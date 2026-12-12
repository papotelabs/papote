//! Revoking entries of a plugin's recorded grant in one workspace (`plugin.revoke`; the plugin
//! settings page's "What it may touch", decided 2026-11-24, settling "Revoking one grant (row
//! 170)" of the open questions).
//!
//! The person names the entries to take back, in the grant's own shape ([`Permissions`]), as
//! the page showed them. Nothing is taken unless every one is still in the grant: an entry
//! gone since (another window revoked it, the plugin was added again) refuses the whole call,
//! so one confirmation never takes other than what the person saw.
//!
//! Pure: the gateway writes the grant and tells the host ([`super::gateway`]), which sends a
//! running runner its reduced network, programs and secrets (`grant.update`,
//! [`super::live_grant`]). A file root is fixed when the component is instantiated, so the
//! gateway restarts a running plugin when one is revoked. The next time the plugin needs a
//! revoked entry it is refused like any entry never granted, and the `permission-refused`
//! card offers it again ([`super::refused`]).

use super::permissions::{Permissions, parse_program};
use super::reload::is_empty;

/// Why [`revoke`] took nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RevokeFault {
    /// No entry was named.
    #[error("nothing to revoke: name at least one entry of the grant")]
    Empty,
    /// An entry named is not in the grant (any more): `field: entry`.
    #[error("{0} is not in the grant")]
    NotGranted(String),
}

/// What [`revoke`] took out, beyond the grant it returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Revoked {
    /// A `files.read`, `files.write` or `files.cache` root was taken: it applies only once the
    /// plugin starts again, since its folders are fixed when the component is instantiated.
    pub files: bool,
}

/// `granted` without `entries`. Entries are matched as written (a program by its whole entry,
/// `git>=2.40`, in the list it is under), a secret by its id, a host capability by its value;
/// an entry named twice is taken once. Every entry must be in `granted`, else nothing is taken
/// ([`RevokeFault::NotGranted`]); naming none is [`RevokeFault::Empty`].
pub fn revoke(
    granted: &Permissions,
    entries: &Permissions,
) -> Result<(Permissions, Revoked), RevokeFault> {
    if is_empty(entries) {
        return Err(RevokeFault::Empty);
    }
    let mut next = granted.clone();
    take(&mut next.files.read, &entries.files.read, "files.read")?;
    take(&mut next.files.write, &entries.files.write, "files.write")?;
    take(&mut next.files.cache, &entries.files.cache, "files.cache")?;
    let programs = &entries.programs;
    take(
        &mut next.programs.always,
        &programs.always,
        "programs.always",
    )?;
    take(
        &mut next.programs.detect,
        &programs.detect,
        "programs.detect",
    )?;
    // A program no longer granted keeps no tool folder: a grant names homes only of its programs.
    let still = granted_program_names(&next);
    if let Some(homes) = &mut next.programs.homes {
        homes.retain(|program, _| still.contains(program));
        if homes.is_empty() {
            next.programs.homes = None;
        }
    }
    take(&mut next.network, &entries.network, "network")?;
    take(&mut next.embed, &entries.embed, "embed")?;
    for secret in &entries.secrets {
        if !next.secrets.iter().any(|s| s.id == secret.id) {
            return Err(RevokeFault::NotGranted(format!("secrets: {:?}", secret.id)));
        }
    }
    next.secrets
        .retain(|s| !entries.secrets.iter().any(|e| e.id == s.id));
    for host in &entries.host {
        if !next.host.contains(host) {
            return Err(RevokeFault::NotGranted(format!(
                "host: {:?}",
                host.as_str()
            )));
        }
    }
    next.host.retain(|h| !entries.host.contains(h));
    let files = &entries.files;
    let revoked = Revoked {
        files: !(files.read.is_empty() && files.write.is_empty() && files.cache.is_empty()),
    };
    Ok((next, revoked))
}

/// Takes `entries` out of `list`, or refuses when one is not there.
fn take(list: &mut Vec<String>, entries: &[String], field: &str) -> Result<(), RevokeFault> {
    if let Some(missing) = entries.iter().find(|e| !list.contains(e)) {
        return Err(RevokeFault::NotGranted(format!("{field}: {missing:?}")));
    }
    list.retain(|e| !entries.contains(e));
    Ok(())
}

/// The program names `permissions` still grants, under `always` or `detect`: a recorded path
/// or check of any other name is forgotten, so an **Always allow** of it later finds it anew.
pub fn granted_program_names(permissions: &Permissions) -> Vec<String> {
    (permissions.programs.always.iter())
        .chain(&permissions.programs.detect)
        .filter_map(|p| parse_program(p).ok().map(|p| p.name))
        .collect()
}

#[cfg(test)]
#[path = "revoke_tests.rs"]
mod tests;
