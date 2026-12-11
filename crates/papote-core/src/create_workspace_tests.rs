//! `papote.create_workspace`'s checks and folder plan.

use super::*;

/// An absolute path on this OS.
fn abs(rest: &str) -> String {
    if cfg!(windows) {
        format!(r"C:\{rest}")
    } else {
        format!("/{rest}")
    }
}

fn slug(text: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(text).unwrap()
}

#[test]
fn a_call_reads_each_kind_and_trims_the_name() {
    let call = parse_create_workspace(&json!({
        "name": "  Diet plan ", "folder": { "kind": "new" }
    }))
    .unwrap();
    assert_eq!(call.name, "Diet plan");
    assert_eq!(call.folder, FolderChoice::New { path: None });

    let call = parse_create_workspace(&json!({
        "name": "Site", "folder": { "kind": "open", "path": abs("site") }
    }))
    .unwrap();
    assert_eq!(call.folder, FolderChoice::Open { path: abs("site") });

    let call = parse_create_workspace(&json!({
        "name": "Papote", "folder": { "kind": "clone", "url": " https://github.com/a/b.git " }
    }))
    .unwrap();
    assert_eq!(
        call.folder,
        FolderChoice::Clone {
            url: "https://github.com/a/b.git".into(),
            path: None
        }
    );
}

#[test]
fn a_bad_call_is_invalid_params() {
    for input in [
        json!({ "name": "x" }),
        json!({ "name": "   ", "folder": { "kind": "new" } }),
        json!({ "name": "a\nb", "folder": { "kind": "new" } }),
        json!({ "name": "a\rb", "folder": { "kind": "new" } }),
        json!({ "name": "\u{202E}nalp", "folder": { "kind": "new" } }),
        json!({ "name": "x".repeat(NAME_MAX + 1), "folder": { "kind": "new" } }),
        json!({ "name": "x", "folder": { "kind": "open" } }),
        json!({ "name": "x", "folder": { "kind": "new", "url": "https://h/r" } }),
        json!({ "name": "x", "folder": { "kind": "elsewhere" } }),
        json!({ "name": "x", "folder": { "kind": "clone" } }),
        json!({ "name": "x", "folder": { "kind": "new" }, "plugins": [] }),
    ] {
        let err = parse_create_workspace(&input).unwrap_err();
        assert!(err.starts_with("invalid params"), "{input}: {err}");
    }
}

#[test]
fn only_remote_repository_urls_reach_git() {
    for ok in [
        "https://github.com/a/b.git",
        "http://host/r",
        "ssh://git@host/r.git",
        "git://host/r",
        "git@github.com:a/b.git",
    ] {
        assert_eq!(check_url(ok), Ok(()), "{ok}");
    }
    for bad in [
        "",
        "--upload-pack=evil",
        "-c",
        "ext::sh -c evil",
        "ext::sh",
        "file:///etc",
        "/home/me/repo",
        r"C:\repo",
        "./repo",
        "https://",
        "https://host/a b",
        "https://host/\u{7}",
        "a/b@host:path",
        "@host:path",
        "user@:path",
        // ssh reads a host or user that starts with '-' as an option.
        "x@-oProxyCommand=calc:repo",
        "ssh://-oProxyCommand=calc/r",
        "ssh://git@-oProxyCommand=calc/r",
        "https://-host/r",
    ] {
        assert!(check_url(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn new_and_clone_default_to_the_root_and_the_slug() {
    let root = abs("Users/me/Papote");
    let s = slug("diet-plan");
    let expected = Path::new(&root).join("diet-plan").display().to_string();
    assert_eq!(
        plan_folder(&FolderChoice::New { path: None }, Some(&root), &s),
        Ok(FolderPlan::New {
            path: expected.clone()
        })
    );
    let clone = FolderChoice::Clone {
        url: "https://h/r".into(),
        path: None,
    };
    assert_eq!(
        plan_folder(&clone, Some(&root), &s),
        Ok(FolderPlan::Clone {
            url: "https://h/r".into(),
            path: expected
        })
    );
    assert!(clone.needs_root());
    assert!(!FolderChoice::Open { path: root.clone() }.needs_root());
}

#[test]
fn a_given_path_overrides_the_root_and_must_be_absolute() {
    let s = slug("x");
    let given = abs("work/x");
    let new = FolderChoice::New {
        path: Some(given.clone()),
    };
    assert!(!new.needs_root());
    assert_eq!(
        plan_folder(&new, None, &s),
        Ok(FolderPlan::New { path: given })
    );
    let root = abs("");
    let climbs = abs("..");
    let up = abs("a/../..");
    for path in ["relative/x", "  ", r"\\host\share\x", &root, &climbs, &up] {
        let open = FolderChoice::Open { path: path.into() };
        assert!(plan_folder(&open, Some(&abs("r")), &s).is_err(), "{path}");
    }
    let err = plan_folder(&FolderChoice::New { path: None }, None, &s).unwrap_err();
    assert!(err.contains("folder.path"), "{err}");
    let err = plan_folder(&FolderChoice::New { path: None }, Some("Papote"), &s).unwrap_err();
    assert!(err.contains("not an absolute path"), "{err}");
}

#[test]
fn the_schema_is_closed_and_the_result_names_the_workspace() {
    let schema = create_workspace_schema();
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(
        schema["properties"]["folder"]["additionalProperties"],
        false
    );
    let text = created("Diet plan", &slug("diet-plan"), &abs("d"), None);
    assert!(text.contains("\"Diet plan\""), "{text}");
    assert!(text.contains("slug diet-plan"), "{text}");
    assert!(text.contains(&abs("d")), "{text}");
    assert!(
        text.contains("papote__search_plugins") && text.contains("never guess"),
        "it sends the agent to the search before proposing: {text}"
    );
    assert!(
        text.contains("Dashboard") && text.contains("first dashboard") && text.contains("declin"),
        "it proposes the Dashboard once and sets it up when added: {text}"
    );
    assert!(
        text.contains("power plugin") && text.contains("\"power\": true"),
        "it sets up the workspace's own power plugin: {text}"
    );
    assert!(
        text.contains(
            "Read papote__guide with plugin `papote` before writing or changing a plugin"
        ),
        "it sends the agent to the guide to writing plugins first: {text}"
    );
    let text = created("R", &slug("r"), &abs("r"), Some("https://h/r"));
    assert!(text.contains("Cloned https://h/r"), "{text}");
}
