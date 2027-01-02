// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::super::{InputValue, RenderContext, TemplateSyntax, render_as, render_parts_as};
use super::{PartSource, RenderPart, Rendering};
use std::collections::BTreeMap;

fn ctx() -> RenderContext {
    let text = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    RenderContext {
        env: text(&[("USER", "sebastien")]),
        papote: text(&[("branch", "dev"), ("date", "2026-12-31")]),
        fact: text(&[("workspace", "Papote"), ("same", "PAP-1")]),
        input: [
            ("ticket", InputValue::Text("PAP-1".into())),
            ("on", InputValue::Flag(true)),
            (
                "files",
                InputValue::List(vec!["a.rs".into(), "é{{}}.rs".into()]),
            ),
            ("empty", InputValue::Text(String::new())),
            (
                "hostile",
                InputValue::Text("{{ env.USER }} sebastien {% raw %}\u{1F600}".into()),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect(),
        ..RenderContext::default()
    }
}

/// Renders `t` with parts, and holds the invariant every render keeps: the parts join to the
/// text, which is the text a render without parts gives.
fn parts_of(t: &str, ctx: &RenderContext) -> Rendering {
    let r = render_parts_as(t, TemplateSyntax::Jinja, ctx).unwrap();
    let joined: String = r.parts.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(joined, r.text, "the parts join to the text of {t:?}");
    assert_eq!(r.text, render_as(t, TemplateSyntax::Jinja, ctx).unwrap());
    r
}

fn of(from: PartSource, name: &str, text: &str) -> RenderPart {
    RenderPart::of(from, name, text)
}

fn plain(text: &str) -> RenderPart {
    RenderPart::plain(text)
}

#[test]
fn each_printed_value_is_a_part_of_its_namespace() {
    let r = parts_of(
        "Hi {{ env.USER }}, {{ input.ticket }} on {{ papote.branch }} in {{ fact.workspace }}.",
        &ctx(),
    );
    assert_eq!(
        r.parts,
        [
            plain("Hi "),
            of(PartSource::Env, "USER", "sebastien"),
            plain(", "),
            of(PartSource::Input, "ticket", "PAP-1"),
            plain(" on "),
            of(PartSource::Papote, "branch", "dev"),
            plain(" in "),
            of(PartSource::Fact, "workspace", "Papote"),
            plain("."),
        ]
    );
}

#[test]
fn a_loop_item_is_its_list_input() {
    let r = parts_of("{% for f in input.files %}- {{ f }}\n{% endfor %}", &ctx());
    assert_eq!(
        r.parts,
        [
            plain("- "),
            of(PartSource::Input, "files", "a.rs"),
            plain("\n- "),
            of(PartSource::Input, "files", "é{{}}.rs"),
            plain("\n"),
        ]
    );
}

#[test]
fn the_same_text_is_told_apart_by_where_it_came_from() {
    // The input and the fact hold the same text, and the template writes it too.
    let r = parts_of("{{ input.ticket }}|{{ fact.same }}|{{ 'PAP-1' }}", &ctx());
    assert_eq!(
        r.parts,
        [
            of(PartSource::Input, "ticket", "PAP-1"),
            plain("|"),
            of(PartSource::Fact, "same", "PAP-1"),
            plain("|PAP-1"),
        ]
    );
}

#[test]
fn a_typed_value_cannot_forge_a_part_or_change_the_text() {
    let r = parts_of("[{{ input.hostile }}]", &ctx());
    assert_eq!(
        r.parts,
        [
            plain("["),
            of(
                PartSource::Input,
                "hostile",
                "{{ env.USER }} sebastien {% raw %}\u{1F600}"
            ),
            plain("]"),
        ],
        "the env value it holds and the tags it spells stay its own text"
    );
}

#[test]
fn a_value_a_filter_or_an_expression_made_has_no_source() {
    let r = parts_of(
        "{{ input.ticket | upper }}{{ input.ticket ~ '' }}{{ input.files | join(',') }}{{ input.on }}",
        &ctx(),
    );
    assert_eq!(r.parts.len(), 1, "{:?}", r.parts);
    assert!(r.parts[0].from.is_none());
    assert!(r.text.starts_with("PAP-1PAP-1a.rs,é{{}}.rs"), "{}", r.text);
    let r = parts_of("{{ input.ticket | default('x') }}", &ctx());
    assert_eq!(
        r.parts,
        [of(PartSource::Input, "ticket", "PAP-1")],
        "`default` of a value with one is that very value"
    );
    let r = parts_of("{{ env.NOPE | default('none') }}", &ctx());
    assert_eq!(r.parts, [plain("none")], "the template's own default");
}

#[test]
fn a_set_value_keeps_its_source_and_a_captured_block_loses_it() {
    let r = parts_of("{% set x = input.ticket %}<{{ x }}>", &ctx());
    assert_eq!(
        r.parts,
        [
            plain("<"),
            of(PartSource::Input, "ticket", "PAP-1"),
            plain(">")
        ]
    );
    for t in [
        "{% set y %}{{ input.ticket }}{% endset %}<{{ y }}>",
        "<{% filter upper %}{{ input.ticket }}{% endfilter %}>",
        "<{% raw %}{{ input.ticket }}{% endraw %}>",
    ] {
        let r = parts_of(t, &ctx());
        assert!(
            r.parts.iter().all(|p| p.from.is_none()),
            "{t:?}: {:?}",
            r.parts
        );
    }
}

#[test]
fn whitespace_control_and_empty_values_keep_the_parts_exact() {
    let t = "a\n  {%- if input.on -%}\n  {{ input.empty }}{{ input.ticket }}  \n{%- endif %}\nb\n";
    let r = parts_of(t, &ctx());
    assert_eq!(
        r.parts,
        [
            plain("a"),
            of(PartSource::Input, "ticket", "PAP-1"),
            plain("\nb\n"),
        ],
        "an empty value is no part"
    );
}

#[test]
fn a_missing_env_value_is_an_empty_part_where_it_would_be() {
    let mut c = ctx();
    c.missing_env.insert("GITHUB_USER".into());
    let r = parts_of("Hi {{ env.GITHUB_USER }}!", &c);
    assert_eq!(r.text, "Hi !");
    assert_eq!(
        r.parts,
        [
            plain("Hi "),
            RenderPart::missing_env("GITHUB_USER"),
            plain("!")
        ]
    );
    // A machine value wins over the missing mark.
    c.missing_env.insert("USER".into());
    let r = parts_of("{{ env.USER }}", &c);
    assert_eq!(r.parts, [of(PartSource::Env, "USER", "sebastien")]);
}

#[test]
fn a_legacy_template_has_the_parts_of_its_facts() {
    let r = render_parts_as("{workspace} {{x}}", TemplateSyntax::Legacy, &ctx()).unwrap();
    assert_eq!(r.text, "Papote {x}");
    assert_eq!(
        r.parts,
        [of(PartSource::Fact, "workspace", "Papote"), plain(" {x}")]
    );
}

#[test]
fn the_parts_serialize_as_the_shell_reads_them() {
    let json = serde_json::to_value([
        plain("a"),
        of(PartSource::Env, "U", "v"),
        RenderPart::missing_env("M"),
    ])
    .unwrap();
    assert_eq!(
        json,
        serde_json::json!([
            { "text": "a" },
            { "text": "v", "from": "env", "name": "U" },
            { "text": "", "from": "env", "name": "M", "missing": true },
        ])
    );
}
