use super::*;

fn scenario() -> Scenario {
    Scenario {
        id: "sign-in".into(),
        name: "Sign in".into(),
        script: "dev".into(),
        tags: vec!["auth".into(), "smoke".into()],
        goal: "A user signs in.".into(),
        steps: vec!["Open the app".into(), "Click Sign in".into()],
        expected: "The home page opens.".into(),
        proposed: false,
    }
}

#[test]
fn a_scenario_is_rendered_in_the_documented_format() {
    assert_eq!(
        scenario().render(),
        "---\nname: Sign in\nscript: dev\ntags: [auth, smoke]\n---\n## Goal\nA user signs in.\n## Steps\n1. Open the app\n2. Click Sign in\n## Expected\nThe home page opens.\n"
    );
    let mut proposed = scenario();
    proposed.proposed = true;
    proposed.tags.clear();
    assert!(
        proposed
            .render()
            .starts_with("---\nname: Sign in\nscript: dev\ntags: []\nproposedBy: agent\n---\n")
    );
}

#[test]
fn what_is_rendered_is_read_back() {
    let mut odd = scenario();
    odd.name = "\"Quoted\" name # one".into();
    odd.goal = "Line one\n\nLine two".into();
    odd.proposed = true;
    for s in [scenario(), odd] {
        assert_eq!(Scenario::parse(&s.id, &s.render()).unwrap(), s);
    }
    let mut empty = scenario();
    (empty.goal, empty.steps, empty.expected) = Default::default();
    assert_eq!(Scenario::parse("sign-in", &empty.render()).unwrap(), empty);
}

#[test]
fn a_hand_edited_file_is_read_tolerantly() {
    let text = "\u{feff}---\r\nname: 'Hand made'\r\nscript: dev # the app\r\ntags:\r\n  - one\r\n  - \"two\"\r\nproposedBy: Agent  # note\r\nother: x\r\n---\r\nSome intro.\r\n## goal\r\nThe goal\r\n##  STEPS\r\n- First\r\n  continued\r\n* Second\r\n3) Third\r\n## Expected\r\nIt works\r\n";
    let s = Scenario::parse("hand-made", text).unwrap();
    assert_eq!(s.name, "Hand made");
    assert_eq!(s.script, "dev");
    assert_eq!(s.tags, ["one", "two"]);
    assert!(s.proposed);
    assert_eq!(s.goal, "Some intro.\n\nThe goal");
    assert_eq!(s.steps, ["First continued", "Second", "Third"]);
    assert_eq!(s.expected, "It works");
}

#[test]
fn a_missing_section_is_empty_and_a_body_without_sections_is_the_goal() {
    let only_goal = Scenario::parse(
        "a",
        "---\nname: A\nscript: s\ntags: a, b\n---\n## Goal\nG\n",
    )
    .unwrap();
    assert_eq!(
        (only_goal.steps.len(), only_goal.expected.as_str()),
        (0, "")
    );
    assert_eq!(only_goal.tags, ["a, b"]);
    let free = Scenario::parse("a", "---\nname: A\nscript: s\n---\nJust text\nmore\n").unwrap();
    assert_eq!(free.goal, "Just text\nmore");
    let plain = Scenario::parse("a", "---\nname: A\nscript: s\n---\n## Steps\nOne\nTwo\n").unwrap();
    assert_eq!(plain.steps, ["One", "Two"]);
}

#[test]
fn a_file_that_is_not_a_scenario_says_why() {
    let cases = [
        ("name: A\n", "no front matter"),
        ("---\nname: A\nscript: s\n", "never closed"),
        ("---\nscript: s\n---\n", "no name"),
        ("---\nname: A\n---\n", "no script"),
    ];
    for (text, why) in cases {
        let error = Scenario::parse("a", text).unwrap_err();
        assert!(error.contains(why), "{text:?}: {error}");
    }
}

#[test]
fn an_id_is_the_slug_of_the_name() {
    assert_eq!(slug("Sign in"), "sign-in");
    assert_eq!(slug("  --Hello,   World!! 2 "), "hello-world-2");
    assert_eq!(slug("Été"), "t");
    assert_eq!(slug("!!!"), "");
    let long = slug(&format!("{} b", "a".repeat(59)));
    assert_eq!(long, "a".repeat(59));
    assert_eq!(slug(&"x".repeat(100)).len(), 60);
    for good in ["a", "sign-in", "a1-b2"] {
        assert!(check_id(good).is_ok(), "{good}");
    }
    for bad in ["", "-a", "a-", "A", "a b", "a/b", "..", &"a".repeat(61)] {
        assert!(check_id(bad).is_err(), "{bad}");
    }
}

fn args() -> Value {
    json!({ "name": " Sign in ", "script": "dev", "tags": ["auth", " ", "auth", "x"], "goal": " G ", "steps": [" one \n two ", "", "three"], "expected": "E" })
}

#[test]
fn an_input_is_trimmed_and_checked() {
    let input = Input::from_args(&args(), true).unwrap();
    assert_eq!(input.id, None);
    assert_eq!(input.tags, ["auth", "x"]);
    assert_eq!(input.steps, ["one two", "three"]);
    let s = input.into_scenario(true).unwrap();
    assert_eq!(
        (s.id.as_str(), s.name.as_str(), s.goal.as_str()),
        ("sign-in", "Sign in", "G")
    );
    let mut edit = args();
    edit["id"] = json!("old");
    assert_eq!(
        Input::from_args(&edit, true).unwrap().id.as_deref(),
        Some("old")
    );
    assert!(
        Input::from_args(&edit, false)
            .unwrap_err()
            .contains("unknown argument")
    );
}

#[test]
fn the_limits_are_enforced() {
    let with = |key: &str, value: Value| {
        let mut a = args();
        a[key] = value;
        a
    };
    let cases = [
        (with("name", json!("")), "name must be 1 to 120"),
        (
            with("name", json!("x".repeat(121))),
            "name must be 1 to 120",
        ),
        (with("name", json!("a\nb")), "name must be one line"),
        (
            with("script", json!("x".repeat(61))),
            "script must be 1 to 60",
        ),
        (with("script", json!(" ")), "script must be 1 to 60"),
        (with("tags", json!(vec!["a"; 1])), ""),
        (
            with(
                "tags",
                json!((0..11).map(|i| format!("t{i}")).collect::<Vec<_>>()),
            ),
            "more than 10",
        ),
        (with("tags", json!(["x".repeat(31)])), "1 to 30"),
        (with("tags", json!(["a,b"])), "comma"),
        (
            with("goal", json!("x".repeat(4001))),
            "goal is longer than 4000",
        ),
        (with("expected", json!("a\n## Steps\nb")), "section heading"),
        (with("steps", json!(vec!["s"; 51])), "more than 50"),
        (with("steps", json!(["x".repeat(501)])), "longer than 500"),
        (with("steps", json!("one")), "list of texts"),
        (with("colour", json!(1)), "unknown argument"),
    ];
    for (a, why) in cases {
        if why.is_empty() {
            assert!(Input::from_args(&a, true).is_ok());
            continue;
        }
        let error = Input::from_args(&a, true).unwrap_err();
        assert!(error.contains(why), "{why}: {error}");
    }
    let mut at_most = args();
    at_most["steps"] = json!(vec!["s"; 50]);
    at_most["goal"] = json!("x".repeat(4000));
    assert!(Input::from_args(&at_most, true).is_ok());
    let mut nameless = args();
    nameless["name"] = json!("???");
    let input = Input::from_args(&nameless, true).unwrap();
    assert!(
        input
            .into_scenario(false)
            .unwrap_err()
            .contains("letter or digit")
    );
}
