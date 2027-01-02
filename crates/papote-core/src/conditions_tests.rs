use super::{Condition, Setup, all_hold, render, render_with};

fn setup() -> Setup {
    Setup {
        tools: ["files.read", "git.push", "papote.request_tool"]
            .map(String::from)
            .into(),
        plugins: ["git".to_owned()].into(),
        git: true,
    }
}

#[test]
fn a_tool_condition_holds_for_an_offered_name_or_a_glob_that_matches_one() {
    let s = setup();
    assert!(Condition::Tool("files.read".into()).holds(&s));
    assert!(Condition::Tool("git.*".into()).holds(&s));
    assert!(Condition::Tool("papote.request_*".into()).holds(&s));
    assert!(!Condition::Tool("files.write".into()).holds(&s));
    assert!(!Condition::Tool("files.read_more".into()).holds(&s));
    assert!(!Condition::Tool("wiki.*".into()).holds(&Setup::default()));
}

#[test]
fn a_plugin_condition_holds_only_for_a_plugin_added() {
    let s = setup();
    assert!(Condition::Plugin("git".into()).holds(&s));
    assert!(!Condition::Plugin("wiki".into()).holds(&s));
    // A tool of that name offered is not the plugin added.
    let tools_only = Setup::offering(["wiki.read"]);
    assert!(!Condition::Plugin("wiki".into()).holds(&tools_only));
}

#[test]
fn the_git_condition_follows_the_workspace_folder() {
    assert!(Condition::Git.holds(&setup()));
    assert!(!Condition::Git.holds(&Setup::default()));
}

#[test]
fn several_conditions_must_all_hold() {
    let s = setup();
    let both = [Condition::Git, Condition::Tool("git.push".into())];
    assert!(all_hold(&both, &s));
    let one_fails = [Condition::Git, Condition::Plugin("wiki".into())];
    assert!(!all_hold(&one_fails, &s));
    assert!(all_hold(&[], &Setup::default()), "none always holds");
}

#[test]
fn terms_are_read_as_written() {
    assert_eq!(Condition::parse("git"), Some(Condition::Git));
    assert_eq!(
        Condition::parse("tool:files.*"),
        Some(Condition::Tool("files.*".into()))
    );
    assert_eq!(
        Condition::parse("plugin:wiki"),
        Some(Condition::Plugin("wiki".into()))
    );
    for unknown in ["tool:", "gits", "level:autonomous", "file:x", "plugin"] {
        assert_eq!(Condition::parse(unknown), None, "{unknown}");
    }
}

const TEXT: &str = "<!-- A note for whoever edits this file. -->\n\nFirst.\n\n\
<!-- when tool:papote.request_tool -->\nAsk for tools.\n<!-- end -->\n\n\
<!-- when plugin:wiki git -->\nWrite pages.\nTwo lines.\n<!-- end -->\n\nLast.\n";

#[test]
fn a_block_is_written_when_its_conditions_hold_and_the_markers_never_are() {
    let mut s = setup();
    s.plugins.insert("wiki".into());
    assert_eq!(
        render(TEXT, &s),
        "First.\n\nAsk for tools.\n\nWrite pages.\nTwo lines.\n\nLast.\n"
    );
}

#[test]
fn a_block_left_out_takes_its_blank_line_with_it() {
    assert_eq!(
        render(TEXT, &setup()),
        "First.\n\nAsk for tools.\n\nLast.\n"
    );
    assert_eq!(render(TEXT, &Setup::default()), "First.\n\nLast.\n");
}

#[test]
fn a_text_without_markers_is_written_unchanged() {
    let text = "One.\n\n\n\nTwo.\r\n\r\n  Three.\n";
    assert_eq!(render(text, &Setup::default()), text);
}

#[test]
fn an_unknown_term_holds_so_a_typo_hides_nothing() {
    let text = "<!-- when tol:files.write -->\nKept.\n<!-- end -->";
    assert_eq!(render(text, &Setup::default()), "Kept.");
    // Known terms still count beside it.
    let text = "<!-- when tol:x git -->\nGone.\n<!-- end -->\nAfter.";
    assert_eq!(render(text, &Setup::default()), "After.");
}

#[test]
fn an_open_block_runs_to_the_end_and_a_when_starts_the_next_one() {
    let text = "A.\n<!-- when git -->\nB.\n<!-- when tool:files.read -->\nC.";
    assert_eq!(render(text, &Setup::offering(["files.read"])), "A.\nC.");
    assert_eq!(render(text, &Setup::default()), "A.");
}

#[test]
fn crlf_markers_are_read_too() {
    let text = "A.\r\n<!-- when git -->\r\nB.\r\n<!-- end -->\r\nC.";
    assert_eq!(render(text, &Setup::default()), "A.\r\nC.");
}

#[test]
fn other_terms_are_answered_by_the_caller_before_they_count_as_unknown() {
    let text = "<!-- when level:autonomous -->\nOn your own.\n<!-- end -->\nAlways.";
    let answer = |yes: bool| move |t: &str| (t == "level:autonomous").then_some(yes);
    let s = Setup::default();
    assert_eq!(
        render_with(text, &s, &answer(true)),
        "On your own.\nAlways."
    );
    assert_eq!(render_with(text, &s, &answer(false)), "Always.");
}

#[test]
fn the_same_setup_gives_the_same_text() {
    let s = setup();
    assert_eq!(render(TEXT, &s), render(TEXT, &s.clone()));
}
