use super::{plain_title, without_marks};

#[test]
fn the_titles_seen_lose_their_marks() {
    assert_eq!(
        without_marks("**Git PRs, cleanup & status report**"),
        "Git PRs, cleanup & status report"
    );
    assert_eq!(
        without_marks("Recovering *The Message* save progress analysis"),
        "Recovering The Message save progress analysis"
    );
}

#[test]
fn paired_emphasis_code_and_a_heading_go_the_words_stay() {
    for (marked, plain) in [
        ("__Fix the runner__", "Fix the runner"),
        ("Fix _the_ runner", "Fix the runner"),
        ("***Both***", "Both"),
        ("**Fix *the* runner**", "Fix the runner"),
        ("Fix `title_in` quotes", "Fix title_in quotes"),
        ("Fix `` a`b `` now", "Fix a`b now"),
        ("`**not emphasis**`", "**not emphasis**"),
        ("# Fix the runner", "Fix the runner"),
        ("### **Plan**", "Plan"),
        ("\"**Quoted**\"", "\"Quoted\""),
        ("**Done.**", "Done."),
    ] {
        assert_eq!(without_marks(marked), plain, "{marked:?}");
    }
}

#[test]
fn what_is_not_markup_stays() {
    for text in [
        "Fix snake_case names",
        "Why 2 * 3 is 6",
        "Rename *.rs files",
        "Rename *.rs and *.md files",
        "Learn C#",
        "C# and F#",
        "Edit __init__.py",
        "Edit __init__.py and _private_.rs",
        "Fix *the runner",
        "A 5* hotel",
        "#hashtag ideas",
        "####### seven",
        "Keep \\*escaped\\* marks",
        "A lone ` backtick",
    ] {
        assert_eq!(without_marks(text), text, "{text:?}");
    }
}

#[test]
fn marks_alone_are_no_title() {
    for text in ["**", "****", "* *", "# ", "#", "``", "__ __", "`*`"] {
        assert_eq!(without_marks(text), "", "{text:?}");
        assert!(plain_title(text).is_err(), "{text:?}");
    }
}

#[test]
fn a_plain_title_keeps_the_rules_of_rename() {
    assert_eq!(
        plain_title("**Fix the runner**"),
        Ok("Fix the runner".into())
    );
    assert!(plain_title("**Fix the runner.**").is_err());
    assert!(plain_title("**Two**\nlines").is_err());
}
