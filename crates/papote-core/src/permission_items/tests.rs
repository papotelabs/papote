//! Tests of the permission items: parsing, normalising, matching, lists, items in serde. Sizes
//! and levels are in `level_tests`, words in `words_tests`.

use super::*;
use crate::plugin::permissions::HostOs;

pub(super) const UNIX: HostOs = HostOs::Unix;
const WIN: HostOs = HostOs::Windows;

pub(super) fn it(text: &str) -> Item {
    Item::parse_for(text, UNIX).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn act(text: &str) -> Act {
    Act::parse_for(text, UNIX).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn refused(text: &str) -> String {
    match Item::parse_for(text, UNIX) {
        Ok(i) => panic!("{text} was accepted as {i}"),
        Err(e) => e.to_string(),
    }
}

fn covers(pattern: &str, other: &str) -> bool {
    it(pattern).covers(&it(other))
}

// ---- parsing ----

#[test]
fn every_row_of_the_table_parses_and_writes_back() {
    for text in [
        "program:cargo",
        "program:*",
        "files.write:${workspace}/.papote/runner",
        "files.write:${workspace}/**",
        "files.read:${home}/.cargo",
        "files.cache:${cache}/x",
        "network:https://crates.io",
        "network:https://*.github.com",
        "network:*",
        "page:https://github.com",
        "page:*",
        "embed:http://localhost:5173",
        "embed:http://localhost:*",
        "secret:git/token",
        "capability:terminal",
        "tool:git.push",
        "tool:git.*",
        "tool:*",
        "agent.call:handoff:rust.writer",
        "agent.call:nested:*",
        "settings.change:maxCostPerTurn",
        "settings.change:*",
        "plugin.add:docker",
        "plugin.add:*",
        "plugin.grant:docker:network:https://ghcr.io",
        "plugin.grant:docker:network:*",
        "plugin.grant:papote:program:cargo",
        "plugin.grant:*",
        "workspace.delete:diet-plan",
        "workspace.delete:*",
    ] {
        let item = it(text);
        assert_eq!(item.to_string(), text, "{text}");
        assert_eq!(it(&item.to_string()), item);
    }
}

#[test]
fn a_glob_is_told_from_a_value() {
    assert!(it("program:*").is_glob());
    assert!(!it("program:cargo").is_glob());
    assert!(it("plugin.grant:docker:*").is_glob());
    assert!(!it("plugin.grant:docker:program:bash").is_glob());
}

#[test]
fn refused_texts_say_why() {
    assert!(refused("cargo").contains("kind:target"));
    assert!(refused("prog:cargo").contains("unknown kind"));
    assert!(refused("program:").contains("empty"));
    assert!(refused("program:two words").contains("space"));
    assert!(refused("secret:git/*").contains("glob is not allowed"));
    assert!(refused("capability:*").contains("glob is not allowed"));
    assert!(refused("capability:telepathy").contains("not a capability"));
    assert!(refused("program:/usr/bin/git").contains("not a path"));
    assert!(refused("secret:../x").contains("`..`"));
    assert!(refused("agent.call:call:x").contains("not a way"));
    assert!(refused("agent.call:handoff").contains("handoff:<agent>"));
    assert!(refused("agent.call:handoff:").contains("empty"));
    assert!(refused("agent.call:nested:").contains("empty"));
    assert!(refused("plugin.grant::program:git").contains("empty"));
    assert!(refused("plugin.grant:docker").contains("<plugin>:<item>"));
    assert!(refused("plugin.grant:docker:plugin.grant:x:program:y").contains("not an item"));
    assert!(refused("plugin.grant:docker:capability:*").contains("glob is not allowed"));
}

#[test]
fn a_category_or_class_is_not_a_target() {
    for text in [
        "program:large",
        "program:shells",
        "tool:medium",
        "settings.change:any",
        "plugin.add:everything",
        "workspace.delete:all",
        "plugin.grant:docker:program:interpreters",
    ] {
        assert!(refused(text).contains("category"), "{text}");
    }
}

#[test]
fn file_roots_must_be_rooted_and_without_dots() {
    assert!(refused("files.write:${workspace}/../x").contains("`..`"));
    assert!(refused("files.read:/a/../b").contains("`..`"));
    assert!(refused("files.write:src/x").contains("path variable"));
    assert!(refused("files.write:**").contains("path variable"));
    assert!(refused("files.write:*").contains("path variable"));
    assert!(refused("files.write:${workspace}x/y").contains("path variable"));
    assert!(refused("files.write:${workspace}/a**").contains("whole folder"));
    assert!(refused("files.write:${workspace}/a?b").contains("misread"));
    assert!(refused("files.write:C:/x").contains("path variable"));
    assert!(Item::parse_for("files.write:/x", WIN).is_err());
    assert!(Item::parse_for("files.write:C:/x", WIN).is_ok());
}

#[test]
fn origins_are_origins() {
    assert!(refused("network:crates.io").contains("origin"));
    assert!(refused("network:https://crates.io/x").contains("no path"));
    assert!(refused("network:https://u@crates.io").contains("no path"));
    assert!(refused("network:https://").contains("host is empty"));
    assert!(refused("network:https://x:0").contains("port"));
    assert!(refused("network:https://x:99999").contains("not a port"));
    assert!(refused("network:https://x:").contains("port is empty"));
    assert!(refused("network:https://a:b:c").contains("IPv6"));
    assert_eq!(
        it("network:https://[::1]:8443").to_string(),
        "network:https://[::1]:8443"
    );
}

// ---- normalising ----

#[test]
fn a_program_is_lower_case_on_windows_only() {
    assert_eq!(
        Item::parse_for("program:Cargo", WIN).map(|i| i.to_string()),
        Ok("program:cargo".to_owned())
    );
    assert_eq!(it("program:Cargo").target(), "Cargo");
    assert_eq!(
        Item::parse_for("program:PWSH", WIN),
        Item::parse_for("program:pwsh", WIN)
    );
}

#[test]
fn a_host_is_lower_case_with_its_default_port_dropped() {
    assert_eq!(
        it("network:HTTPS://Crates.IO").to_string(),
        "network:https://crates.io"
    );
    assert_eq!(
        it("network:https://crates.io:443"),
        it("network:https://crates.io")
    );
    assert_eq!(it("network:http://x:80/"), it("network:http://x"));
    assert_eq!(it("network:wss://x:443"), it("network:wss://x"));
    assert_eq!(
        it("network:https://x:0443").to_string(),
        "network:https://x"
    );
    assert_ne!(it("network:https://x:8443"), it("network:https://x"));
    assert_eq!(
        it("network:http://x:443").to_string(),
        "network:http://x:443"
    );
    assert_eq!(
        it("embed:http://LocalHost:5173").to_string(),
        "embed:http://localhost:5173"
    );
}

#[test]
fn a_folder_path_is_normalised() {
    assert_eq!(
        it("files.write:${workspace}\\.papote\\\\runner/./").to_string(),
        "files.write:${workspace}/.papote/runner"
    );
    assert_eq!(it("files.read:${home}/").to_string(), "files.read:${home}");
    assert_eq!(it("files.read:/opt//x/").to_string(), "files.read:/opt/x");
    assert_eq!(
        Item::parse_for("files.read:C:\\Users\\Me", WIN).map(|i| i.to_string()),
        Ok("files.read:c:/users/me".to_owned())
    );
    assert_eq!(it("files.read:/Opt/X").target(), "/Opt/X");
}

// ---- matching ----

#[test]
fn a_value_covers_only_itself() {
    assert!(covers("program:cargo", "program:cargo"));
    assert!(!covers("program:cargo", "program:cargos"));
    assert!(!covers("program:cargo", "tool:cargo"));
    assert!(!covers("tool:git.push", "tool:git.pull"));
}

#[test]
fn a_glob_covers_values_and_narrower_globs() {
    assert!(covers("program:*", "program:bash"));
    assert!(covers("program:py*", "program:python3"));
    assert!(!covers("program:py*", "program:node"));
    assert!(covers("tool:git.*", "tool:git.push"));
    assert!(!covers("tool:git.*", "tool:svn.push"));
    assert!(covers("tool:*", "tool:git.*"));
    assert!(!covers("tool:git.*", "tool:*"));
    assert!(covers("tool:g*", "tool:git.*"));
    assert!(!covers("tool:git.*", "tool:g*"));
    assert!(covers("tool:a*c", "tool:a*bc"));
    assert!(!covers("tool:a*c", "tool:a*b"));
    assert!(covers(
        "agent.call:nested:*",
        "agent.call:nested:rust.writer"
    ));
    assert!(!covers(
        "agent.call:nested:*",
        "agent.call:handoff:rust.writer"
    ));
    assert!(covers("agent.call:*", "agent.call:handoff:x"));
    assert!(covers(
        "settings.change:*",
        "settings.change:maxCostPerTurn"
    ));
}

#[test]
fn origins_match_by_scheme_host_and_port() {
    assert!(covers("network:*", "network:https://quay.io"));
    assert!(covers(
        "network:https://*.github.com",
        "network:https://api.github.com"
    ));
    assert!(covers(
        "network:https://*.github.com",
        "network:https://a.b.github.com"
    ));
    assert!(!covers(
        "network:https://*.github.com",
        "network:https://github.com"
    ));
    assert!(!covers(
        "network:https://*.github.com",
        "network:http://api.github.com"
    ));
    assert!(!covers(
        "network:https://*.github.com",
        "network:https://evilgithub.com"
    ));
    assert!(!covers(
        "network:https://crates.io",
        "network:https://crates.io:8443"
    ));
    assert!(covers(
        "network:https://crates.io",
        "network:https://crates.io:443"
    ));
    assert!(covers(
        "embed:http://localhost:*",
        "embed:http://localhost:5173"
    ));
    assert!(covers("embed:http://localhost:*", "embed:http://localhost"));
    assert!(!covers(
        "embed:http://localhost:*",
        "embed:http://localhost.evil.com"
    ));
    assert!(!covers(
        "embed:http://localhost:5173",
        "embed:http://localhost:5174"
    ));
    assert!(!covers("network:https://x", "network:*"));
    assert!(covers("page:*", "page:https://github.com"));
    assert!(!covers("page:*", "network:https://github.com"));
}

#[test]
fn a_folder_covers_what_lies_inside_it() {
    let w = "files.write:${workspace}";
    assert!(covers(
        &format!("{w}/.papote/runner"),
        &format!("{w}/.papote/runner/logs/a.txt")
    ));
    assert!(covers(
        &format!("{w}/.papote/runner"),
        &format!("{w}/.papote/runner")
    ));
    assert!(!covers(
        &format!("{w}/.papote/runner"),
        &format!("{w}/.papote")
    ));
    assert!(!covers(&format!("{w}/a"), &format!("{w}/ab")));
    assert!(covers(&format!("{w}/**"), &format!("{w}/a/b/c")));
    assert!(covers(&format!("{w}/**"), w));
    assert!(covers(&format!("{w}/*/src"), &format!("{w}/x/src/main.rs")));
    assert!(!covers(&format!("{w}/*/src"), &format!("{w}/x/y/src")));
    assert!(covers(&format!("{w}/**/src"), &format!("{w}/x/y/src/z")));
    assert!(covers(&format!("{w}/a*"), &format!("{w}/abc/d")));
    assert!(covers(&format!("{w}/**"), &format!("{w}/a/**")));
    assert!(!covers(&format!("{w}/a/**"), &format!("{w}/**")));
    assert!(!covers(&format!("{w}/**"), "files.write:${home}/x"));
    assert!(!covers(
        "files.write:${workspace}/**",
        "files.read:${workspace}/x"
    ));
    assert!(!covers("files.write:/**", "files.write:${workspace}/x"));
    assert!(covers("files.write:/**", "files.write:/opt/x"));
}

#[test]
fn a_windows_path_matches_whatever_its_case() {
    let a = Item::parse_for("files.write:C:/Users/Me/**", WIN).unwrap();
    let b = Item::parse_for("files.write:c:\\USERS\\me\\Docs", WIN).unwrap();
    assert!(a.covers(&b));
}

#[test]
fn a_grant_matches_its_plugin_and_its_item() {
    assert!(covers(
        "plugin.grant:*",
        "plugin.grant:docker:network:https://ghcr.io"
    ));
    assert!(covers(
        "plugin.grant:docker:*",
        "plugin.grant:docker:program:bash"
    ));
    assert!(!covers(
        "plugin.grant:docker:*",
        "plugin.grant:git:program:bash"
    ));
    assert!(covers(
        "plugin.grant:docker:network:*",
        "plugin.grant:docker:network:https://ghcr.io"
    ));
    assert!(!covers(
        "plugin.grant:docker:network:*",
        "plugin.grant:docker:page:https://ghcr.io"
    ));
    assert!(covers(
        "plugin.grant:*:network:*",
        "plugin.grant:docker:network:https://x"
    ));
    assert!(!covers(
        "plugin.grant:docker:network:*",
        "plugin.grant:docker:*"
    ));
    assert!(covers(
        "plugin.grant:docker:*",
        "plugin.grant:docker:network:*"
    ));
}

#[test]
fn an_act_is_a_value() {
    assert!(Act::parse("program:*").is_err());
    assert!(Act::parse("plugin.grant:docker:*").is_err());
    let grant = Act::grant("docker", &act("network:https://ghcr.io")).unwrap();
    assert_eq!(
        grant.to_string(),
        "plugin.grant:docker:network:https://ghcr.io"
    );
    assert!(Act::grant("*", &act("program:bash")).is_err());
}

#[test]
fn precision_orders_value_then_depth_then_literals() {
    let p = |t: &str| it(t).precision();
    assert!(p("network:https://x") > p("network:*"));
    assert!(p("tool:git.*") > p("tool:g*"));
    assert!(p("tool:g*") > p("tool:*"));
    let w = "files.write:${workspace}";
    assert!(p(&format!("{w}/a/b")) > p(&format!("{w}/a")));
    assert!(p(&format!("{w}/a")) > p(&format!("{w}/**")));
    assert!(p(&format!("{w}/a/**")) > p(&format!("{w}/**")));
    assert!(p(&format!("{w}/a/**")) < p(&format!("{w}/a")));
    assert!(p("plugin.grant:docker:network:https://x") > p("plugin.grant:docker:network:*"));
}

// ---- a plugin's permissions ----

fn perms(granted: &[&str], blocked: &[&str]) -> Permissions {
    Permissions {
        granted: granted.iter().map(|t| it(t)).collect(),
        blocked: blocked.iter().map(|t| it(t)).collect(),
    }
}

#[test]
fn blocked_everything_with_one_granted_host_reaches_that_host_only() {
    let p = perms(&["network:https://quay.io"], &["network:*"]);
    assert_eq!(p.decide(&act("network:https://quay.io")), Decision::Granted);
    assert_eq!(p.decide(&act("network:https://ghcr.io")), Decision::Blocked);
    assert_eq!(p.decide(&act("program:git")), Decision::NotListed);
}

#[test]
fn a_tie_goes_to_blocked() {
    let p = perms(
        &["program:cargo", "tool:git.*"],
        &["program:cargo", "tool:git.*"],
    );
    assert_eq!(p.decide(&act("program:cargo")), Decision::Blocked);
    assert_eq!(p.decide(&act("tool:git.push")), Decision::Blocked);
}

#[test]
fn globs_are_judged_by_literal_characters() {
    let p = perms(&["tool:git.*"], &["tool:*"]);
    assert_eq!(p.decide(&act("tool:git.push")), Decision::Granted);
    assert_eq!(p.decide(&act("tool:svn.push")), Decision::Blocked);
    let p = perms(&["tool:*"], &["tool:git.p*"]);
    assert_eq!(p.decide(&act("tool:git.push")), Decision::Blocked);
    assert_eq!(p.decide(&act("tool:git.pull")), Decision::Blocked);
    assert_eq!(p.decide(&act("tool:git.status")), Decision::Granted);
}

#[test]
fn the_deepest_folder_wins() {
    let p = perms(
        &[
            "files.write:${workspace}/**",
            "files.write:${workspace}/.papote/runner",
        ],
        &[
            "files.write:${workspace}/.papote/**",
            "files.write:${workspace}/.papote/runner/secret",
        ],
    );
    assert_eq!(
        p.decide(&act("files.write:${workspace}/src/a")),
        Decision::Granted
    );
    assert_eq!(
        p.decide(&act("files.write:${workspace}/.papote/x")),
        Decision::Blocked
    );
    assert_eq!(
        p.decide(&act("files.write:${workspace}/.papote/runner/logs")),
        Decision::Granted
    );
    assert_eq!(
        p.decide(&act("files.write:${workspace}/.papote/runner/secret/k")),
        Decision::Blocked
    );
}

#[test]
fn permissions_round_trip_as_two_lists_of_strings() {
    let p = perms(&["program:git", "network:*"], &["tool:git.push"]);
    let json = serde_json::to_value(&p).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"granted": ["program:git", "network:*"], "blocked": ["tool:git.push"]})
    );
    let back: Permissions = serde_json::from_value(json).unwrap();
    assert_eq!(back, p);
    let empty: Permissions = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, Permissions::default());
    assert!(serde_json::from_str::<Permissions>(r#"{"granted":["bogus"]}"#).is_err());
}

// ---- items in serde ----

#[test]
fn an_item_is_its_string_in_json() {
    let i = it("network:https://Crates.io:443");
    assert_eq!(
        serde_json::to_string(&i).unwrap(),
        "\"network:https://crates.io\""
    );
    let back: Item = serde_json::from_str("\"program:cargo\"").unwrap();
    assert_eq!(back.kind(), Kind::Program);
    let err = serde_json::from_str::<Item>("\"secret:*\"").unwrap_err();
    assert!(err.to_string().contains("glob is not allowed"));
}

#[test]
fn hostile_globs_do_not_blow_up() {
    let pattern = format!("tool:{}", "a*".repeat(200));
    let text = format!("tool:{}", "a".repeat(400));
    assert!(Item::parse_for(&pattern, UNIX).is_ok());
    assert!(covers(&pattern, &text));
    assert!(!covers(&format!("{pattern}b"), &text));
    assert!(refused(&format!("tool:{}", "x".repeat(2000))).contains("over"));
}
