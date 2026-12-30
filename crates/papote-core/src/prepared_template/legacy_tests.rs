//! The conversion of `{fact}` templates: what it renders must be what today's expansion gives.

use super::legacy::legacy_to_jinja;
use super::{InputValue, RenderContext, TemplateSyntax, check, render, to_jinja};
use crate::plugin::prepared::placeholders;

/// Today's expansion (`expandPrompt` in the shell), without its length cuts: each `{name}` is
/// its fact, `{{` writes `{` and `}}` writes `}`.
fn expand(template: &str, facts: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let (brace, after) = (&rest[i..=i], &rest[i + 1..]);
        if let Some(escaped) = after.strip_prefix(brace) {
            out.push_str(brace);
            rest = escaped;
            continue;
        }
        let end = after.find('}').expect("a well-formed legacy template");
        let name = &after[..end];
        let (_, value) = facts.iter().find(|(n, _)| *n == name).expect(name);
        out.push_str(value);
        rest = &after[end + 1..];
    }
    out + rest
}

const FACTS: [(&str, &str); 6] = [
    ("workspace", "papote"),
    ("plugin", "files"),
    ("message", "{{ not a tag }} {% x %} {# y #}"),
    ("c-d", "hyphen"),
    ("2nd", "digit"),
    ("if", "word"),
];

fn ctx() -> RenderContext {
    let mut c = RenderContext::default();
    for (name, value) in FACTS {
        c.fact.insert(name.into(), value.into());
    }
    c.input.insert("unused".into(), InputValue::Flag(false));
    c
}

/// The template renders, through the conversion, exactly what the old expansion gives.
fn same(template: &str) {
    let jinja = legacy_to_jinja(template);
    let got = render(&jinja, &ctx()).unwrap_or_else(|e| panic!("{template:?} -> {jinja:?}: {e}"));
    assert_eq!(got, expand(template, &FACTS), "{template:?} -> {jinja:?}");
}

#[test]
fn a_placeholder_becomes_a_fact_lookup() {
    assert_eq!(legacy_to_jinja("{workspace}"), "{{ fact.workspace }}");
    assert_eq!(
        legacy_to_jinja("a {plugin}, {message}."),
        "a {{ fact.plugin }}, {{ fact.message }}."
    );
    assert_eq!(legacy_to_jinja("{c-d}"), "{{ fact[\"c-d\"] }}");
    assert_eq!(legacy_to_jinja("{2nd}"), "{{ fact[\"2nd\"] }}");
    assert_eq!(legacy_to_jinja("{if}"), "{{ fact[\"if\"] }}");
}

#[test]
fn every_placeholder_renders_as_before() {
    for (name, _) in FACTS {
        same(&format!("{{{name}}}"));
        same(&format!("before {{{name}}} after\n"));
        same(&format!("{{{name}}}{{{name}}}"));
    }
    same("Explain {workspace} of {plugin}:\n\n{message}\n");
    same("no placeholders at all");
    same("");
}

#[test]
fn the_names_check_finds_are_the_placeholders() {
    let template = "{workspace} {message} {workspace} {plugin}";
    let info = check(&legacy_to_jinja(template)).unwrap();
    let found: Vec<&str> = info.fact.iter().map(String::as_str).collect();
    assert_eq!(found, ["message", "plugin", "workspace"]);
    let mut legacy = placeholders(template).unwrap();
    legacy.sort_unstable();
    legacy.dedup();
    assert_eq!(legacy, found);
}

#[test]
fn escaped_braces_render_as_one_brace() {
    assert_eq!(legacy_to_jinja("{{"), "{{ \"{\" }}");
    assert_eq!(legacy_to_jinja("}}"), "}");
    for t in [
        "{{",
        "}}",
        "{{}}",
        "{{a}}",
        "{{{{",
        "}}}}",
        "{{{{}}}}",
        "x {{Keep it short}} y",
        "{{{workspace}}}",
        "{{{workspace}}}}",
        "{workspace}}}",
        "{{{workspace}",
        "{workspace}{{",
        "}}{workspace}",
        "{ {workspace}",
        "{{ {workspace} }}",
        "{{\"json\": 1}}",
    ] {
        if placeholders(t).is_ok() {
            same(t);
        }
    }
}

#[test]
fn a_brace_pair_beside_a_placeholder_is_not_a_tag() {
    same("{workspace}}}");
    same("{{{workspace}}}");
    same("}}{workspace}{{");
    same("{{{{{workspace}}}}}");
}

#[test]
fn block_and_comment_openers_stay_literal() {
    // Legacy text reaches `{%` and `{#` only through `{{`: they must not become Jinja tags.
    for t in [
        "{{% if x %}}",
        "{{# a comment #}}",
        "{{%",
        "{{#",
        "a {{%- raw -%}} b",
        "{{% raw %}}{workspace}{{% endraw %}}",
        "{{{{% x %}}}}",
        "{{# {workspace} #}}",
    ] {
        same(t);
    }
    assert_eq!(
        render(&legacy_to_jinja("{{% if x %}}"), &ctx()).unwrap(),
        "{% if x %}"
    );
    assert_eq!(
        render(&legacy_to_jinja("{{# note #}} {plugin}"), &ctx()).unwrap(),
        "{# note #} files"
    );
    // A fact that holds Jinja is text, never parsed again.
    same("{message}");
}

#[test]
fn text_that_looks_like_jinja_but_is_not_a_legacy_brace_is_kept() {
    for t in [
        "50% {workspace} #1",
        "%{{}} #{{}} | x",
        "a % b # c",
        "x\n\n  {plugin}\n",
    ] {
        same(t);
    }
}

#[test]
fn a_brace_the_old_reader_refuses_is_kept_as_text() {
    for (bad, kept) in [
        ("a } b", "a } b"),
        ("open { here", "open { here"),
        ("{Path}", "{Path}"),
        ("{}", "{}"),
        ("{a{b}", "{a{{ fact.b }}"),
    ] {
        assert!(placeholders(bad).is_err(), "{bad}");
        let jinja = legacy_to_jinja(bad);
        let mut c = ctx();
        c.fact.insert("b".into(), "B".into());
        let got = render(&jinja, &c).unwrap_or_else(|e| panic!("{bad:?} -> {jinja:?}: {e}"));
        assert_eq!(
            got,
            kept.replace("{{ fact.b }}", "B"),
            "{bad:?} -> {jinja:?}"
        );
    }
}

#[test]
fn the_marker_decides_whether_a_template_is_converted() {
    assert_eq!(TemplateSyntax::default(), TemplateSyntax::Legacy);
    assert_eq!(
        to_jinja("{a} {{", TemplateSyntax::Legacy),
        "{{ fact.a }} {{ \"{\" }}"
    );
    // A Jinja template is read as written, so converting once is all there is to do.
    assert_eq!(
        to_jinja("{{ fact.a }}", TemplateSyntax::Jinja),
        "{{ fact.a }}"
    );
    assert!(TemplateSyntax::Legacy.is_legacy() && !TemplateSyntax::Jinja.is_legacy());
    assert_eq!(
        serde_json::to_value(TemplateSyntax::Jinja).unwrap(),
        "jinja"
    );
    assert_eq!(
        serde_json::from_value::<TemplateSyntax>("legacy".into()).unwrap(),
        TemplateSyntax::Legacy
    );
}

#[test]
fn a_converted_template_never_names_env() {
    for t in ["{workspace} {{env.X}} {{ env }}", "{{% set e = env %}}"] {
        let info = check(&legacy_to_jinja(t)).unwrap();
        assert!(info.env.is_empty(), "{t}");
    }
}
