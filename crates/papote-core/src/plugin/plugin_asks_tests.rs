use super::*;
use serde_json::json;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// An absolute path on this OS: `C:\w\dev\<rest>` or `/w/dev/<rest>`.
fn abs(rest: &str) -> String {
    let root = if cfg!(windows) { r"C:\w\dev" } else { "/w/dev" };
    let sep = if cfg!(windows) { '\\' } else { '/' };
    if rest.is_empty() {
        root.to_owned()
    } else {
        format!("{root}{sep}{}", rest.replace('/', &sep.to_string()))
    }
}

#[test]
fn a_proposal_is_checked() {
    let p = Proposal::parse(&json!({ "agent": " merger ", "task": "  Merge PR 12\n" })).unwrap();
    assert_eq!(
        (p.agent.as_str(), p.task.as_str()),
        ("merger", "Merge PR 12")
    );
    assert_eq!((p.title, p.working_folder), (None, None));
    let full = Proposal::parse(&json!({ "agent": "a", "task": "t",
        "title": " Fix\n CI ", "workingFolder": abs("wt") }))
    .unwrap();
    assert_eq!(full.title.as_deref(), Some("Fix CI"));
    assert_eq!(full.working_folder, Some(abs("wt")));

    for bad in [
        json!({ "task": "t" }),
        json!({ "agent": "a" }),
        json!({ "agent": " ", "task": "t" }),
        json!({ "agent": "a", "task": "  " }),
        json!({ "agent": "a", "task": "x".repeat(TASK_MAX + 1) }),
        json!({ "agent": "a", "task": "t", "title": "x".repeat(TITLE_MAX + 1) }),
        json!({ "agent": "a", "task": "t", "workingFolder": "relative/path" }),
        json!({ "agent": "a", "task": "t", "send": true }),
    ] {
        let refused = Proposal::parse(&bad).unwrap_err();
        assert!(refused.is_invalid(), "{bad}: {refused}");
    }
    // The longest task is taken.
    let longest = json!({ "agent": "a", "task": "x".repeat(TASK_MAX) });
    assert!(Proposal::parse(&longest).is_ok());
}

#[test]
fn a_folder_is_the_workspace_folder_or_inside_it() {
    let root = abs("");
    assert_eq!(folder_within(&root, &root), Ok(None));
    assert_eq!(
        folder_within(&root, &abs(".papote/worktrees/fix-ci")),
        Ok(Some(".papote/worktrees/fix-ci".into()))
    );
    for outside in [
        if cfg!(windows) {
            r"C:\w\devx"
        } else {
            "/w/devx"
        }
        .to_owned(),
        if cfg!(windows) { r"C:\w" } else { "/w" }.to_owned(),
        if cfg!(windows) {
            r"D:\w\dev"
        } else {
            "/x/w/dev"
        }
        .to_owned(),
        abs("a/../../other"),
        abs("a/.."),
    ] {
        let refused = folder_within(&root, &outside).unwrap_err();
        assert!(
            matches!(refused, AskRefusal::Refused(_)),
            "{outside}: {refused}"
        );
    }
    if cfg!(windows) {
        // Windows folders ignore letter case, and either separator.
        assert_eq!(
            folder_within(r"C:\W\Dev", "c:/w/dev/sub"),
            Ok(Some("sub".into()))
        );
    }
}

#[test]
fn a_proposed_folder_reuses_a_known_one() {
    let known = WorkingFolder {
        plugin: "worktrees".into(),
        path: ".papote/worktrees/fix-ci".into(),
        label: "fix-ci (branch)".into(),
        details: Some("A worktree".into()),
    };
    let same = proposed_folder(".papote/worktrees/fix-ci", "ci", [&known]);
    assert_eq!(same, known);
    let fresh = proposed_folder("tools/release", "ci", [&known]);
    assert_eq!(
        (fresh.plugin.as_str(), fresh.label.as_str()),
        ("ci", "release")
    );
}

#[test]
fn a_note_takes_only_a_link_of_its_own_workspace() {
    let ok = PluginNote::parse(
        &ws(),
        &json!({ "title": "CI failed", "body": "3 jobs",
            "action": { "label": "Open", "link": "/w/dev?c=c_1" } }),
    )
    .unwrap();
    assert_eq!(ok.title, "CI failed");
    assert!(matches!(ok.action, Some(NotifyAction::Link { .. })));
    assert!(PluginNote::parse(&ws(), &json!({ "title": "t" })).is_ok());

    let refused = |params: Value| PluginNote::parse(&ws(), &params).unwrap_err();
    for link in [
        "/w/other?c=c_1",
        "/w/other",
        "/settings/plugins/plugin/git?ws=other",
        "show:/settings/agents?ws=other",
        "https://example.com",
        "//example.com",
    ] {
        let r = refused(json!({ "title": "t", "action": { "label": "Open", "link": link } }));
        assert!(!r.is_invalid() || link.contains("//"), "{link}: {r}");
    }
    let command = refused(json!({ "title": "t",
        "action": { "label": "Run", "command": "runner.restart" } }));
    assert!(command.to_string().contains("never a command"), "{command}");
    let app = refused(json!({ "title": "t", "action": { "label": "a", "app": "dev-restart" } }));
    assert!(app.is_invalid(), "{app}");
    assert!(refused(json!({ "body": "no title" })).is_invalid());
}

#[test]
fn own_workspace_links() {
    for ok in [
        "/w/dev",
        "/w/dev/files?c=c_1",
        "/settings/plugins/plugin/git?ws=dev",
        "/settings/notifications",
        "show:/settings/agents?ws=dev#approval-levels",
        "show:/conversations",
    ] {
        assert!(own_workspace_link(ok, &ws()), "{ok}");
    }
    for bad in [
        "/w/devx",
        "/w/other/files",
        "/settings/plugins/plugin/git?x=1&ws=other",
        "https://dev",
        "",
    ] {
        assert!(!own_workspace_link(bad, &ws()), "{bad}");
    }
}

#[test]
fn the_rate_book_counts_per_key_within_a_minute() {
    let book = RateBook::new(2);
    assert!(book.take(&"a", Timestamp(0)));
    assert!(book.take(&"a", Timestamp(1)));
    assert!(!book.take(&"a", Timestamp(2)), "the third in a minute");
    assert!(book.take(&"b", Timestamp(2)), "another key has its own");
    assert_eq!(book.sent.lock().unwrap().len(), 2);
    assert!(book.take(&"a", Timestamp(RATE_WINDOW_MS)), "the first left");
    assert!(
        !book.take(&"a", Timestamp(RATE_WINDOW_MS)),
        "the second is still in"
    );
    assert!(
        book.take(&"a", Timestamp(RATE_WINDOW_MS + 1)),
        "the second left"
    );
    assert!(!book.take(&"a", Timestamp(RATE_WINDOW_MS + 1)));
    // `b` used nothing for a minute: it is forgotten.
    assert!(!book.take(&"a", Timestamp(RATE_WINDOW_MS + 2)));
    assert_eq!(book.sent.lock().unwrap().len(), 1, "b's minute passed");
}
