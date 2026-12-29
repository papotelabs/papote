//! Each way a grant records a program, as the runner's programs and Blocked items read it: at
//! start ([`super::super::start_config`] lists them as [`programs`] does) and in a live update
//! ([`LiveGrant::of`]).

#![allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test

use super::*;
use crate::plugin::live_grant::LiveGrant;
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::{Permissions, ProgramPermissions};
use crate::time::Timestamp;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

/// Security as added: `git` required, `semgrep`, `trivy` and `gemini` optional; `git` and
/// `semgrep` were found, `trivy` and `gemini` were not.
fn added() -> PluginGrant {
    let found = [("git", "/usr/bin/git"), ("semgrep", "/usr/bin/semgrep")];
    PluginGrant {
        plugin: PluginId::parse("security").unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions {
            programs: ProgramPermissions {
                always: vec!["git".into()],
                detect: vec!["semgrep".into(), "trivy".into(), "gemini".into()],
                homes: None,
            },
            ..Default::default()
        },
        items: Default::default(),
        program_paths: found
            .iter()
            .map(|(n, p)| ((*n).to_owned(), PathBuf::from(p)))
            .collect::<BTreeMap<_, _>>(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        power: false,
        place: None,
    }
}

/// A listed program: its name, recorded path and whether it is optional.
type Row = (String, Option<PathBuf>, bool);

/// The runner's view of `grant`, the same at start and in a live update.
fn seen(grant: &PluginGrant) -> (Vec<Row>, Vec<Item>) {
    let listed = programs(grant).unwrap();
    let live = LiveGrant::of(grant).unwrap();
    assert_eq!(
        live.programs, listed,
        "a live update lists what a start lists"
    );
    assert_eq!(live.blocked_programs, blocked_programs(grant));
    let rows = listed.into_iter().map(|p| (p.name, p.path, p.optional));
    (rows.collect(), live.blocked_programs)
}

fn row(name: &str, path: Option<&str>, optional: bool) -> Row {
    (name.to_owned(), path.map(PathBuf::from), optional)
}

#[test]
fn an_optional_program_granted_but_never_found_is_listed_with_no_path() {
    let (listed, blocked) = seen(&added());
    assert_eq!(
        listed,
        [
            row("git", Some("/usr/bin/git"), false),
            row("semgrep", Some("/usr/bin/semgrep"), true),
            row("trivy", None, true),
            row("gemini", None, true),
        ]
    );
    assert!(blocked.is_empty());
}

#[test]
fn unticked_removed_and_blocked_programs_leave_the_list_and_only_the_blocked_one_is_named() {
    let mut grant = added();
    // Left unticked on the add card, as `PluginGateway::add` records it.
    assert!(grant.remove_granted(&item("program:gemini")));
    // Removed from the plugin's page.
    assert!(grant.remove_granted(&item("program:semgrep")));
    // Blocked from the plugin's page: it leaves Granted and joins Blocked.
    assert!(grant.remove_granted(&item("program:trivy")));
    assert!(grant.block_item(item("program:trivy")));
    let (listed, blocked) = seen(&grant);
    assert_eq!(listed, [row("git", Some("/usr/bin/git"), false)]);
    assert_eq!(blocked, [item("program:trivy")]);
    assert!(program_blocked(&blocked, "trivy"));
    for not_blocked in ["gemini", "semgrep", "git", "", "a/b"] {
        assert!(!program_blocked(&blocked, not_blocked), "{not_blocked}");
    }
    // Unblocked, then **Grant again**: back in the list, optional, still with no path.
    assert!(grant.unblock(&item("program:trivy")));
    assert!(grant.grant_item_declared(item("program:trivy"), &added().permissions));
    let (listed, blocked) = seen(&grant);
    assert!(blocked.is_empty());
    assert!(listed.contains(&row("trivy", None, true)), "{listed:?}");
}

#[test]
fn a_blocked_glob_names_every_other_program_and_a_granted_value_wins_over_it() {
    let mut grant = added();
    grant.block_item(item("program:*"));
    grant.block_item(item("network:https://evil.example"));
    let (listed, blocked) = seen(&grant);
    assert_eq!(listed.len(), 4, "a value granted is more precise than `*`");
    assert_eq!(blocked, [item("program:*")], "only the program items");
    assert!(program_blocked(&blocked, "curl"));
    // Blocked by the same value it is granted by: the tie is Blocked's, so it is not listed.
    grant.block_item(item("program:git"));
    let (listed, _) = seen(&grant);
    assert!(!listed.iter().any(|(name, ..)| name == "git"), "{listed:?}");
}
