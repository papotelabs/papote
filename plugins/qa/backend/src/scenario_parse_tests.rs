// Hand-edited scenario files, the round trip, the slug rules and the input limits. A child of
// plugin_tests.rs, beside scenario_tests.rs.
use crate::scenario::*;
use serde_json::{Value, json};

fn base() -> Scenario {
    Scenario {
        id: "a".into(),
        name: "Sign in".into(),
        script: "dev".into(),
        tags: vec!["auth".into(), "smoke test".into()],
        goal: "A user signs in.".into(),
        steps: vec!["Open the app".into(), "Click Sign in".into()],
        expected: "The home page opens.".into(),
        proposed: false,
    }
}

fn parse(text: &str) -> Scenario {
    Scenario::parse("a", text).unwrap()
}

#[test]
fn crlf_line_ends_are_read_like_lf() {
    let lf = base().render();
    let crlf = lf.replace('\n', "\r\n");
    assert_eq!(parse(&crlf), parse(&lf));
    assert_eq!(parse(&crlf).steps, base().steps);
}

#[test]
fn a_byte_order_mark_is_ignored() {
    let text = format!("\u{feff}{}", base().render());
    assert_eq!(parse(&text).name, "Sign in");
    let error = Scenario::parse("a", "\u{feff}name: A\n").unwrap_err();
    assert!(error.contains("no front matter"), "{error}");
}

#[test]
fn tags_are_a_flow_list_a_block_list_or_one_scalar() {
    let with = |tags: &str| parse(&format!("---\nname: A\nscript: s\n{tags}\n---\n"));
    assert_eq!(with("tags: [a, \"b c\", 'd']").tags, ["a", "b c", "d"]);
    assert_eq!(with("tags: []").tags, Vec::<String>::new());
    assert_eq!(with("tags: [a,,b, ]").tags, ["a", "b"]);
    assert_eq!(with("tags: [a, b # note").tags, ["a", "b"]);
    assert_eq!(
        with("tags:\n  - a\n  - 'b c' # note\n  -\n  - d").tags,
        ["a", "b c", "d"]
    );
    assert_eq!(with("tags:\n- a\n- b").tags, ["a", "b"]);
    assert_eq!(with("tags: solo").tags, ["solo"]);
    assert_eq!(with("tags:").tags, Vec::<String>::new());
    assert_eq!(with("").tags, Vec::<String>::new());
}

#[test]
fn a_block_list_ends_at_the_next_key() {
    let s = parse("---\nname: A\ntags:\n  - x\nscript: s\n  - ignored\nproposedBy: agent\n---\n");
    assert_eq!(s.tags, ["x"]);
    assert_eq!(s.script, "s");
    assert!(s.proposed);
}

#[test]
fn unknown_front_matter_keys_comments_and_blank_lines_are_ignored() {
    let s =
        parse("---\n# a comment\n\nname: A\ncolour: red\nscript: s\nnoise without a colon\n---\n");
    assert_eq!((s.name.as_str(), s.script.as_str()), ("A", "s"));
    assert!(!s.proposed);
    let s = parse("---\nname: A\nscript: s\nproposedBy: human\n---\n");
    assert!(!s.proposed);
}

#[test]
fn a_value_may_hold_a_colon_and_quotes() {
    let s = parse("---\nname: Pay: step 1\nscript: \"dev # x\"\n---\n");
    assert_eq!(s.name, "Pay: step 1");
    assert_eq!(s.script, "dev # x");
    let s = parse("---\nname: \"say \\\"hi\\\"\"\nscript: s\n---\n");
    assert_eq!(s.name, "say \"hi\"");
    let s = parse("---\nname: \"unclosed\nscript: s\n---\n");
    assert_eq!(s.name, "\"unclosed");
}

#[test]
fn a_closing_line_may_have_trailing_spaces() {
    let s = parse("---  \nname: A\nscript: s\n---   \n## Goal\nG\n");
    assert_eq!(s.goal, "G");
}

#[test]
fn a_file_with_nothing_or_a_bare_front_matter_is_refused() {
    for (text, why) in [
        ("", "no front matter"),
        ("\n---\nname: A\nscript: s\n---\n", "no front matter"),
        ("---\n", "never closed"),
        ("---\n---\n", "no name"),
        ("---\nname:   \nscript: s\n---\n", "no name"),
        ("---\nname: A\nscript:\n---\n", "no script"),
    ] {
        let error = Scenario::parse("a", text).unwrap_err();
        assert!(error.contains(why), "{text:?}: {error}");
    }
}

#[test]
fn missing_sections_are_empty_in_any_combination() {
    let head = "---\nname: A\nscript: s\n---\n";
    let steps = parse(&format!("{head}## Steps\n1. One\n"));
    assert_eq!((steps.goal.as_str(), steps.expected.as_str()), ("", ""));
    assert_eq!(steps.steps, ["One"]);
    let expected = parse(&format!("{head}## Expected\nDone\n"));
    assert_eq!(expected.expected, "Done");
    assert!(expected.goal.is_empty() && expected.steps.is_empty());
    let nothing = parse(head);
    assert_eq!(
        (
            nothing.goal.as_str(),
            nothing.steps.len(),
            nothing.expected.as_str()
        ),
        ("", 0, "")
    );
}

#[test]
fn a_body_with_no_sections_is_the_goal_whatever_it_holds() {
    let s = parse("---\nname: A\nscript: s\n---\n1. not a step\n\n### Goal\nstill text\n");
    assert_eq!(s.goal, "1. not a step\n\n### Goal\nstill text");
    assert!(s.steps.is_empty());
}

#[test]
fn section_headings_ignore_case_and_spacing_and_may_repeat() {
    let s = parse(
        "---\nname: A\nscript: s\n---\n##goal\nOne\n##   EXPECTED  \nE\n## Steps\nx\n## Goal\nTwo\n",
    );
    assert_eq!(s.goal, "One\nTwo");
    assert_eq!(s.expected, "E");
    assert_eq!(s.steps, ["x"]);
}

#[test]
fn steps_are_numbered_or_bulleted_and_a_plain_line_continues_the_item() {
    let s = parse(
        "---\nname: A\nscript: s\n---\n## Steps\n1. a\n2) b\n+ c\n10. d\n  more\n-e\n1.5 meters\n",
    );
    assert_eq!(s.steps, ["a", "b", "c", "d more -e 1.5 meters"]);
    let plain = parse("---\nname: A\nscript: s\n---\n## Steps\nOpen it\n\nClick it\n");
    assert_eq!(plain.steps, ["Open it", "Click it"]);
    let empty_items = parse("---\nname: A\nscript: s\n---\n## Steps\n-\n1.\n- x\n");
    assert_eq!(empty_items.steps, ["x"]);
}

#[test]
fn what_is_rendered_is_read_back_for_odd_values() {
    let names = [
        "Été & Co",
        "日本語 test",
        "[bracket] name",
        "'single' name",
        "\"double\" name",
        "Pay: step 1",
        "name # not a comment",
        "back\\slash",
        "---",
    ];
    for name in names {
        let mut s = base();
        s.name = name.into();
        s.script = format!("{name} script");
        s.proposed = true;
        assert_eq!(parse(&s.render()), s, "{name}");
    }
    let mut s = base();
    s.goal = "Line one\n\n- a bullet\n---\n1. looks like a step\n### Goal".into();
    s.steps = vec![
        "- dash first".into(),
        "2. number first".into(),
        "x".repeat(500),
    ];
    s.expected = "a\r\nb".replace("\r\n", "\n");
    assert_eq!(parse(&s.render()), s);
}

// Bug found: a tag with ` #` was rendered plain and read back cut at the `#`, and a script with
// ` #` was quoted by `render` but cut before it was unquoted. Fixed in scenario.rs.
#[test]
fn a_tag_that_would_start_a_comment_is_refused_and_a_hash_inside_a_word_survives() {
    let with = |tags: Value| json!({ "name": "N", "script": "s", "tags": tags, "goal": "", "steps": [], "expected": "" });
    for bad in ["a #b", "#e"] {
        let error = Input::from_args(&with(json!([bad])), false).unwrap_err();
        assert!(error.contains("starts a comment"), "{error}");
    }
    let s = Input::from_args(&with(json!(["c#d", "e#"])), false)
        .unwrap()
        .into_scenario(false)
        .unwrap();
    assert_eq!(parse(&s.render()).tags, ["c#d", "e#"]);
}

#[test]
fn the_slug_follows_its_rules() {
    assert_eq!(slug("Sign in"), "sign-in");
    assert_eq!(slug("UPPER lower 123"), "upper-lower-123");
    assert_eq!(slug("a---b___c"), "a-b-c");
    assert_eq!(slug("日本語"), "");
    assert_eq!(slug(""), "");
    assert_eq!(slug("   "), "");
    assert_eq!(slug("Crème brûlée"), "cr-me-br-l-e");
    assert_eq!(slug("-- x --"), "x");
    assert_eq!(slug("a".repeat(60).as_str()).len(), 60);
    assert_eq!(slug("a".repeat(61).as_str()).len(), 60);
    let cut_on_a_dash = slug(&format!("{} {}", "a".repeat(59), "b".repeat(10)));
    assert_eq!(cut_on_a_dash, "a".repeat(59));
    for name in ["Été", "x/y", "..", "A  B", &"ab ".repeat(40)] {
        let id = slug(name);
        assert!(id.is_empty() || check_id(&id).is_ok(), "{name} -> {id}");
    }
}

#[test]
fn an_id_check_refuses_anything_that_is_not_a_slug() {
    for bad in [
        "", "-", "a--", "é", "a_b", "a.b", "a\\b", "a\0", "A1", "a/../b",
    ] {
        let error = check_id(bad).unwrap_err();
        assert!(error.contains("not a scenario id"), "{bad}: {error}");
    }
    assert!(check_id(&"a".repeat(60)).is_ok());
    assert!(check_id("a--b").is_ok());
}

fn args() -> Value {
    json!({ "name": "N", "script": "dev", "goal": "G", "steps": ["s"], "expected": "E" })
}

fn with(key: &str, value: Value) -> Value {
    let mut a = args();
    a[key] = value;
    a
}

#[test]
fn the_limits_are_inclusive_and_counted_in_characters() {
    for ok in [
        with("name", json!("é".repeat(120))),
        with("script", json!("é".repeat(60))),
        with(
            "tags",
            json!((0..10).map(|i| format!("t{i}")).collect::<Vec<_>>()),
        ),
        with("tags", json!(["é".repeat(30)])),
        with("goal", json!("é".repeat(4000))),
        with("expected", json!("é".repeat(4000))),
        with("steps", json!(vec!["s".repeat(500); 50])),
        with("goal", json!("")),
        with("expected", json!("")),
        with("steps", json!([])),
        with("steps", json!(["", "  "])),
        with("tags", json!([])),
    ] {
        assert!(Input::from_args(&ok, true).is_ok(), "{ok}");
    }
}

#[test]
fn what_is_over_a_limit_or_malformed_is_refused() {
    let mut no_tags = args();
    no_tags.as_object_mut().unwrap().remove("tags");
    assert!(Input::from_args(&no_tags, true).unwrap().tags.is_empty());
    for (key, why) in [
        ("name", "name"),
        ("script", "script"),
        ("goal", "goal"),
        ("steps", "steps"),
        ("expected", "expected"),
    ] {
        let mut a = args();
        a.as_object_mut().unwrap().remove(key);
        let error = Input::from_args(&a, true).unwrap_err();
        assert!(error.contains(why), "{key}: {error}");
    }
    let cases = [
        (with("name", json!("a\tb")), "one line"),
        (with("script", json!("a\nb")), "one line"),
        (
            with("name", json!("é".repeat(121))),
            "name must be 1 to 120",
        ),
        (with("tags", json!([5])), "list of texts"),
        (with("tags", json!("a")), "list of texts"),
        (with("tags", json!(["[x]"])), "comma, a bracket or a quote"),
        (with("tags", json!(["it's"])), "comma, a bracket or a quote"),
        (with("tags", json!(["a\nb"])), "one line"),
        (with("goal", json!("é".repeat(4001))), "goal is longer"),
        (with("goal", json!("x\n## goal\ny")), "section heading"),
        (
            with("goal", json!("x\r\n##  Expected \r\ny")),
            "section heading",
        ),
        (with("goal", json!(5)), "goal"),
        (with("steps", json!([1])), "list of texts"),
        (with("steps", json!(["é".repeat(501)])), "longer than 500"),
        (with("steps", json!(vec!["s"; 51])), "more than 50"),
        (json!("not an object"), ""),
    ];
    for (a, why) in cases {
        let error = Input::from_args(&a, true).unwrap_err();
        assert!(error.contains(why), "{a}: {error}");
    }
    // `###` is not a section heading: it is allowed in a text.
    assert!(Input::from_args(&with("goal", json!("x\n### Goal")), true).is_ok());
}

#[test]
fn a_duplicate_tag_is_kept_once_and_over_ten_is_refused_after_that() {
    let eleven_with_dupes: Vec<String> = (0..10)
        .map(|i| format!("t{i}"))
        .chain(["t0".into(), "  t1 ".into()])
        .collect();
    let input = Input::from_args(&with("tags", json!(eleven_with_dupes)), true).unwrap();
    assert_eq!(input.tags.len(), 10);
}

#[test]
fn an_input_becomes_a_scenario_whose_id_is_its_slug_and_whose_flag_is_given() {
    let input = Input::from_args(&with("name", json!("  Été ! Pay  ")), true).unwrap();
    let s = input.clone().into_scenario(true).unwrap();
    assert_eq!(
        (s.id.as_str(), s.name.as_str(), s.proposed),
        ("t-pay", "Été ! Pay", true)
    );
    assert!(!input.into_scenario(false).unwrap().proposed);
    let long = Input::from_args(&with("name", json!("word ".repeat(24))), true).unwrap();
    assert!(check_id(&long.into_scenario(false).unwrap().id).is_ok());
    let none = Input::from_args(&with("name", json!("日本語")), true).unwrap();
    assert!(
        none.into_scenario(false)
            .unwrap_err()
            .contains("letter or digit")
    );
}
