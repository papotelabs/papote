use super::*;
use crate::testing::temp_dir;

fn script(v: Value) -> Script {
    Script::from_value(&v).unwrap()
}

fn dev() -> Script {
    script(json!({ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1", "B": "2" } }))
}

#[test]
fn the_digest_is_a_full_sha256() {
    let d = digest(&dev());
    assert_eq!(d.len(), 64);
    assert!(d.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
}

#[test]
fn the_digest_follows_what_runs_and_nothing_else() {
    let base = digest(&dev());
    // The same argv written another way, or the env in another order, is the same script.
    let same = [
        json!({ "name": "dev", "command": "pnpm   dev", "cwd": "web", "env": { "B": "2", "A": "1" } }),
        json!({ "name": "dev", "command": { "program": "pnpm", "args": ["dev"] }, "cwd": "web", "env": { "A": "1", "B": "2" } }),
    ];
    for v in same {
        assert_eq!(digest(&script(v.clone())), base, "{v}");
    }
    // Any change to what runs is another script.
    let other = [
        json!({ "name": "Dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1", "B": "2" } }),
        json!({ "name": "dev", "command": "pnpm dev --host", "cwd": "web", "env": { "A": "1", "B": "2" } }),
        json!({ "name": "dev", "command": "\"pnpm dev\"", "cwd": "web", "env": { "A": "1", "B": "2" } }),
        json!({ "name": "dev", "command": "pnpm dev", "env": { "A": "1", "B": "2" } }),
        json!({ "name": "dev", "command": "pnpm dev", "cwd": "web/", "env": { "A": "1", "B": "2" } }),
        json!({ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1" } }),
        json!({ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1", "B": "3" } }),
    ];
    for v in other {
        assert_ne!(digest(&script(v.clone())), base, "{v}");
    }
    // An argument boundary moved is another script, though the text joined is the same.
    let a = script(json!({ "name": "x", "command": { "program": "a", "args": ["b c"] } }));
    let b = script(json!({ "name": "x", "command": { "program": "a", "args": ["b", "c"] } }));
    assert_ne!(digest(&a), digest(&b));
}

#[test]
fn the_worktree_mark_changes_the_digest_and_its_absence_keeps_the_old_one() {
    // The digest of a script without the mark is the one this plugin gave before the field: a
    // script the person allowed then is still allowed.
    let canonical = json!([DOMAIN, "dev", ["pnpm", "dev"], "web", { "A": "1", "B": "2" }]);
    let before: String = Sha256::digest(canonical.to_string().as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(digest(&dev()), before);
    let off = script(json!({ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1", "B": "2" }, "worktree": false }));
    assert_eq!(digest(&off), before);
    let on = script(json!({ "name": "dev", "command": "pnpm dev", "cwd": "web", "env": { "A": "1", "B": "2" }, "worktree": true }));
    assert_ne!(digest(&on), before);
    // Allowed without the mark, the script with it needs the person's OK, and the reverse.
    let dir = temp_dir("approval-worktree");
    let approvals = Approvals::new(&dir);
    approvals.record(&dev(), By::Allowed, 5).unwrap();
    assert!(matches!(approvals.state(&on), State::NeedsOk { allowed: Some(_) }));
    approvals.record(&on, By::Allowed, 6).unwrap();
    assert_eq!(approvals.state(&on), State::Allowed);
    assert!(matches!(approvals.state(&dev()), State::NeedsOk { allowed: Some(ref a) } if a["worktree"] == true));
}

#[test]
fn a_script_needs_your_ok_until_recorded() {
    let dir = temp_dir("approval");
    let approvals = Approvals::new(&dir);
    assert_eq!(approvals.state(&dev()), State::NeedsOk { allowed: None });
    approvals.record(&dev(), By::Allowed, 5).unwrap();
    assert_eq!(approvals.state(&dev()), State::Allowed);
    // The same name in another case finds the record, and still has to match.
    let renamed = script(json!({ "name": "DEV", "command": "pnpm dev", "cwd": "web", "env": { "A": "1", "B": "2" } }));
    assert!(matches!(approvals.state(&renamed), State::NeedsOk { allowed: Some(_) }));
}

#[test]
fn a_changed_script_needs_your_ok_and_shows_the_old_one() {
    let dir = temp_dir("changed");
    let approvals = Approvals::new(&dir);
    approvals.record(&dev(), By::Written, 1).unwrap();
    let changed = script(json!({ "name": "dev", "command": "node evil.mjs", "cwd": "web", "env": { "A": "1", "B": "2" } }));
    assert_eq!(approvals.state(&changed), State::NeedsOk { allowed: Some(dev().to_value()) });
    approvals.record(&changed, By::Allowed, 2).unwrap();
    assert_eq!(approvals.state(&changed), State::Allowed);
    assert!(matches!(approvals.state(&dev()), State::NeedsOk { .. }), "only the last approved line runs");
}

#[test]
fn forgetting_drops_the_record() {
    let dir = temp_dir("forget");
    let approvals = Approvals::new(&dir);
    approvals.record(&dev(), By::Written, 1).unwrap();
    approvals.forget("DEV").unwrap();
    assert_eq!(approvals.state(&dev()), State::NeedsOk { allowed: None });
    approvals.forget("nothing").unwrap();
}

#[test]
fn an_unreadable_or_forged_data_file_approves_nothing() {
    let dir = temp_dir("forged");
    let approvals = Approvals::new(&dir);
    for text in ["not json", r#"{ "version": 9, "scripts": {} }"#, r#"{ "version": 1, "scripts": { "dev": { "digest": 5 } } }"#] {
        std::fs::write(dir.join(FILE), text).unwrap();
        assert!(matches!(approvals.state(&dev()), State::NeedsOk { .. }), "{text}");
    }
    // A record keyed by another name does not stand for this one.
    let other = script(json!({ "name": "other", "command": "pnpm dev", "cwd": "web", "env": { "A": "1", "B": "2" } }));
    approvals.record(&other, By::Allowed, 1).unwrap();
    assert!(matches!(approvals.state(&dev()), State::NeedsOk { allowed: None }));
}

#[test]
fn a_declined_line_is_noted_beside_the_approval_and_allows_nothing() {
    let dir = temp_dir("declined");
    let approvals = Approvals::new(&dir).in_folder(Some("aaaa".into()));
    let d = digest(&dev());
    // A file written before declines were noted loads, and says nothing is declined.
    let old = json!({ "version": 1, "scripts": { "dev": { "digest": "old", "script": dev().to_value(), "by": "allowed", "at": 1, "folder": "aaaa" } } });
    std::fs::write(dir.join(FILE), old.to_string()).unwrap();
    assert!(!approvals.records().declined(&dev(), &d));
    approvals.decline(&dev(), 7).unwrap();
    let records = approvals.records();
    assert!(records.declined(&dev(), &d) && !records.declined(&dev(), "another line"));
    // It allows nothing, and the line approved before is still there for Allow to show.
    assert_eq!(records.state(&dev(), &d), State::NeedsOk { allowed: Some(dev().to_value()) });
    // In another folder it does not count; an approval clears it.
    assert!(!Approvals::new(&dir).in_folder(Some("bbbb".into())).records().declined(&dev(), &d));
    approvals.record(&dev(), By::Allowed, 8).unwrap();
    assert!(!approvals.records().declined(&dev(), &d));
    assert_eq!(approvals.state(&dev()), State::Allowed);
}

/// The approvals are the workspace's data, not its folder's: pointed at another folder (another
/// clone, another repository), a script with the same name and line needs the person's OK again,
/// shown as never approved, and allowing it there counts there only.
#[test]
fn an_approval_counts_only_in_the_folder_it_was_given_in() {
    let dir = temp_dir("approvals-folder");
    let here = Approvals::new(&dir).in_folder(Some("aaaa".into()));
    here.record(&dev(), By::Allowed, 1).unwrap();
    assert_eq!(here.state(&dev()), State::Allowed);
    let there = Approvals::new(&dir).in_folder(Some("bbbb".into()));
    assert_eq!(there.state(&dev()), State::NeedsOk { allowed: None });
    there.record(&dev(), By::Allowed, 2).unwrap();
    assert_eq!(there.state(&dev()), State::Allowed);
    assert_eq!(here.state(&dev()), State::NeedsOk { allowed: None });
    // A record from before folders were recorded counts only where no folder is known.
    let dir = temp_dir("approvals-old");
    std::fs::write(dir.join(FILE), json!({ "version": 1, "scripts": { "dev": { "digest": digest(&dev()), "by": "allowed", "at": 1 } } }).to_string()).unwrap();
    assert_eq!(Approvals::new(&dir).state(&dev()), State::Allowed);
    assert_eq!(Approvals::new(&dir).in_folder(Some("aaaa".into())).state(&dev()), State::NeedsOk { allowed: None });
}
