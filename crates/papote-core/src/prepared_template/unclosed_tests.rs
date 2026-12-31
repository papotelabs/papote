//! The error of a template that leaves a block open (wiki: mockup 3b): the block named, with
//! the line it opens on and its end tag, only when the engine parses the template once that
//! tag is added; the engine's own words, as a sentence, otherwise.

use super::check;

fn message(template: &str) -> (Option<usize>, String) {
    let e = check(template).unwrap_err();
    (e.line, e.message)
}

fn named(tag: &str, line: usize, end: &str) -> String {
    format!(
        "Unexpected end of template: the {tag} block opened on line {line} is never closed. \
         Add {end}."
    )
}

#[test]
fn each_kind_of_block_left_open_is_named_with_its_end_tag() {
    let cases = [
        (
            "{% for f in input.files %}- {{ f }}",
            "{% for f in input.files %}",
            "{% endfor %}",
        ),
        (
            "a {% if input.a %}x{% else %}y",
            "{% if input.a %}",
            "{% endif %}",
        ),
        ("{% set x %}hi", "{% set x %}", "{% endset %}"),
        ("{% raw %}{{ not a value", "{% raw %}", "{% endraw %}"),
        ("{%- if input.a -%}x", "{%- if input.a -%}", "{% endif %}"),
    ];
    for (template, tag, end) in cases {
        assert_eq!(
            message(template),
            (Some(1), named(tag, 1, end)),
            "{template}"
        );
    }
}

#[test]
fn the_block_left_open_is_found_past_closed_ones_comments_and_raw_text() {
    let template = "{% if input.a %}\n{% for f in input.files %}{{ f }}{% endfor %}\n\
                    {# {% if input.z %} #}{% raw %}{% if %}{% endraw %}\n{% if input.b %}x{% endif %}";
    assert_eq!(
        message(template),
        (Some(1), named("{% if input.a %}", 1, "{% endif %}"))
    );
    let template = "{# {% for x in y %} #}\n\n{% if input.a %}x";
    assert_eq!(
        message(template),
        (Some(3), named("{% if input.a %}", 3, "{% endif %}"))
    );
}

#[test]
fn a_block_is_named_only_when_its_end_tag_is_enough() {
    // Two blocks open: adding one end tag does not make the template parse.
    for template in [
        "{% if input.a %}{% for f in input.files %}",
        "{% if input.a %}{% endfor %}",
        "{{ input.a",
        "{% if input.a %}{{ 1 + }}",
        "{% if input.a",
    ] {
        let (_, message) = message(template);
        assert!(
            !message.contains("block opened on line"),
            "{template}: {message}"
        );
        assert!(!message.contains("syntax error"), "{template}: {message}");
        assert!(
            message.starts_with(char::is_uppercase),
            "{template}: {message}"
        );
        assert!(message.ends_with('.'), "{template}: {message}");
    }
}

#[test]
fn a_long_tag_is_cut_and_kept_on_one_line() {
    let template = format!("{{% if input.a ==\n \"{}\" %}}x", "y".repeat(100));
    let (line, message) = message(&template);
    assert_eq!(line, Some(1));
    let tag = message
        .strip_prefix("Unexpected end of template: the ")
        .and_then(|rest| rest.split(" block opened").next())
        .unwrap();
    assert!(tag.ends_with('…'), "{tag}");
    assert_eq!(tag.chars().count(), 80, "{tag}");
    assert!(!tag.contains('\n'), "{tag}");
    assert!(message.ends_with("Add {% endif %}."), "{message}");
}
