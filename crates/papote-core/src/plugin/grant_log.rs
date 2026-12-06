//! Grant changes as Activity entries (decided 2026-11-24): interface `grant`, outcome `allowed`
//! for an **Always allow** and `revoked` for a `plugin.revoke`, so the person can read in
//! Activity when what a plugin may touch grew or shrank, next to what it reached.
//!
//! One entry per entry changed. `target` names the entry (a folder, a host, a program as the
//! grant holds it, a secret's id, a host capability); `reason` names the grant field it was in
//! (`files.read`, `files.write`, `files.cache`, `programs.always`, `programs.detect`,
//! `network`, `embed`, `secrets`, `host`); `access` is set for a `files.read` or `files.write`
//! root. They are never counted as uses ([`super::usage`]) and never raise a card.

use super::activity::{Activity, ActivityInterface, ActivityOutcome, FileAccess};
use super::names::GrantOwner;
use super::permissions::Permissions;
use super::refused::Addition;
use crate::ids::WorkspaceSlug;

fn entry(
    workspace: &WorkspaceSlug,
    owner: &GrantOwner,
    outcome: ActivityOutcome,
    target: &str,
    field: &str,
    access: Option<FileAccess>,
) -> Activity {
    let mut a = Activity::one(
        workspace.clone(),
        owner.clone(),
        ActivityInterface::Grant,
        target.to_owned(),
        outcome,
        0,
        Some(field.to_owned()),
    );
    a.access = access;
    a
}

/// The entry of an **Always allow** of `addition` for `owner` (a plugin, or the core's own
/// grant) in `workspace`.
pub fn allowed(workspace: &WorkspaceSlug, owner: &GrantOwner, addition: &Addition) -> Activity {
    let (target, field, access) = match addition {
        Addition::Files { folder, access } => {
            let field = match access {
                FileAccess::Read => "files.read",
                FileAccess::Write => "files.write",
            };
            (folder, field, Some(*access))
        }
        Addition::Program(name) => (name, "programs.always", None),
        Addition::Network(host) => (host, "network", None),
        Addition::Secret(id) => (id, "secrets", None),
    };
    entry(
        workspace,
        owner,
        ActivityOutcome::Allowed,
        target,
        field,
        access,
    )
}

/// The entry of a program lent to a conversation that never asks (nothing is written to the
/// grant): `allowed`, reason `programs.never-ask`.
pub fn never_ask(workspace: &WorkspaceSlug, owner: &GrantOwner, program: &str) -> Activity {
    entry(
        workspace,
        owner,
        ActivityOutcome::Allowed,
        program,
        "programs.never-ask",
        None,
    )
}

/// One `revoked` entry for each entry of `entries` (the grant's own shape, as `plugin.revoke`
/// takes it), in the order of the grant's fields.
pub fn revoked(
    workspace: &WorkspaceSlug,
    owner: &GrantOwner,
    entries: &Permissions,
) -> Vec<Activity> {
    let mut out = Vec::new();
    let mut each = |list: &[String], field: &str, access: Option<FileAccess>| {
        for target in list {
            out.push(entry(
                workspace,
                owner,
                ActivityOutcome::Revoked,
                target,
                field,
                access,
            ));
        }
    };
    each(&entries.files.read, "files.read", Some(FileAccess::Read));
    each(&entries.files.write, "files.write", Some(FileAccess::Write));
    each(&entries.files.cache, "files.cache", None);
    each(&entries.programs.always, "programs.always", None);
    each(&entries.programs.detect, "programs.detect", None);
    each(&entries.network, "network", None);
    each(&entries.embed, "embed", None);
    let secrets: Vec<String> = entries.secrets.iter().map(|s| s.id.clone()).collect();
    each(&secrets, "secrets", None);
    let host: Vec<String> = entries.host.iter().map(|h| h.as_str().to_owned()).collect();
    each(&host, "host", None);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::permissions::SecretDecl;

    fn ws() -> WorkspaceSlug {
        WorkspaceSlug::parse("main").unwrap()
    }

    #[test]
    fn an_always_allow_is_one_allowed_grant_entry() {
        let owner = GrantOwner::parse("git").unwrap();
        let a = allowed(&ws(), &owner, &Addition::Program("git".into()));
        assert_eq!(a.interface, ActivityInterface::Grant);
        assert_eq!(a.outcome, ActivityOutcome::Allowed);
        assert_eq!(
            (a.target.as_str(), a.reason.as_deref()),
            ("git", Some("programs.always"))
        );
        let f = Addition::Files {
            folder: "C:\\proj".into(),
            access: FileAccess::Write,
        };
        let a = allowed(&ws(), &GrantOwner::core(), &f);
        assert_eq!(a.access, Some(FileAccess::Write));
        assert_eq!(
            a.to_string(),
            "plugin papote in main: grant C:\\proj write allowed: files.write"
        );
    }

    #[test]
    fn a_revoke_is_one_entry_per_entry() {
        let owner = GrantOwner::parse("tools").unwrap();
        let mut p = Permissions::default();
        p.files.read = vec!["C:\\a".into(), "C:\\b".into()];
        p.network = vec!["https://x.example".into()];
        p.secrets = vec![SecretDecl {
            id: "token".into(),
            label: "t".into(),
            description: "d".into(),
        }];
        let got = revoked(&ws(), &owner, &p);
        let seen: Vec<_> = got
            .iter()
            .map(|a| (a.target.as_str(), a.reason.as_deref().unwrap_or("")))
            .collect();
        assert_eq!(
            seen,
            [
                ("C:\\a", "files.read"),
                ("C:\\b", "files.read"),
                ("https://x.example", "network"),
                ("token", "secrets"),
            ]
        );
        assert!(
            got.iter().all(|a| a.outcome == ActivityOutcome::Revoked
                && a.interface == ActivityInterface::Grant)
        );
        assert_eq!(got[0].access, Some(FileAccess::Read));
        assert!(revoked(&ws(), &owner, &Permissions::default()).is_empty());
    }
}
