//! The renderer: strict undefined, the namespaces, the names `check` finds, the cap.

use super::*;

fn ctx() -> RenderContext {
    let mut c = RenderContext::default();
    c.env.insert("GITHUB_USER".into(), "ada".into());
    c.papote.insert("branch".into(), "main".into());
    c.fact.insert("workspace".into(), "papote".into());
    c.input
        .insert("ticket".into(), InputValue::Text("PAP-482".into()));
    c.input.insert("urgent".into(), InputValue::Flag(true));
    c.input.insert(
        "files".into(),
        InputValue::List(vec!["a.rs".into(), "b.rs".into()]),
    );
    c
}

fn rendered(template: &str) -> String {
    render(template, &ctx()).unwrap_or_else(|e| panic!("{template:?}: {e}"))
}

fn refused(template: &str) -> TemplateError {
    render(template, &ctx()).expect_err(template)
}

fn names(set: &BTreeSet<String>) -> Vec<&str> {
    set.iter().map(String::as_str).collect()
}

#[test]
fn every_namespace_is_read() {
    assert_eq!(
        rendered(
            "{{ env.GITHUB_USER }} {{ papote.branch }} {{ fact.workspace }} {{ input.ticket }}"
        ),
        "ada main papote PAP-482"
    );
}

#[test]
fn inputs_keep_their_types() {
    assert_eq!(
        rendered("{% if input.urgent %}urgent{% else %}calm{% endif %}"),
        "urgent"
    );
    assert_eq!(
        rendered("{% for f in input.files %}- {{ f }}\n{% endfor %}"),
        "- a.rs\n- b.rs\n"
    );
    assert_eq!(rendered("{{ input.files | join(', ') }}"), "a.rs, b.rs");
    assert_eq!(rendered("{{ input.files | length }}"), "2");
}

#[test]
fn undefined_is_an_error_in_every_namespace_unless_defaulted() {
    for t in [
        "{{ env.MISSING }}",
        "{{ papote.selection }}",
        "{{ fact.message }}",
        "{{ input.nope }}",
        "{{ fact.message.x }}",
        "{% if fact.message %}x{% endif %}",
        "{% for x in input.nope %}{% endfor %}",
    ] {
        let e = refused(t);
        assert!(e.message.contains("undefined"), "{t}: {e}");
    }
    assert_eq!(rendered("{{ env.MISSING | default('none') }}"), "none");
    assert_eq!(rendered("{{ papote.file | default('') }}|"), "|");
    assert_eq!(rendered("{{ fact.message is defined }}"), "False");
}

#[test]
fn a_missing_env_name_is_never_an_empty_string() {
    let mut c = ctx();
    c.env.clear();
    let e = render("home: {{ env.HOME }}", &c).unwrap_err();
    assert!(e.message.contains("undefined"), "{e}");
}

#[test]
fn only_the_names_the_template_spells_out_reach_it() {
    let mut c = ctx();
    c.env.insert("SECRET_NAME".into(), "hidden".into());
    assert_eq!(
        render(
            "{{ env.GITHUB_USER }}{{ env.SECRET_NAME | default('-') }}",
            &c
        )
        .unwrap(),
        "adahidden"
    );
    // A name the template does not write is dropped from what the engine sees.
    assert_eq!(
        render(
            "{{ env.GITHUB_USER }}{% if false %}{{ env.SECRET_NAME }}{% endif %}",
            &c
        )
        .unwrap(),
        "ada"
    );
    let info = check("{{ env.GITHUB_USER }}").unwrap();
    assert_eq!(names(&info.env), ["GITHUB_USER"]);
}

#[test]
fn check_lists_the_names_per_namespace() {
    let info = check(
        "{{ env.A }} {{ env.B | default(1) }} {{ env.A }}\n{{ fact.message.upper() }} {{ fact.title }}\n\
         {% for f in input.files %}{{ f }}{{ loop.index }}{% endfor %}\
         {% set x = papote.branch %}{{ x }}{% if input.urgent and input.ticket %}!{% endif %}",
    )
    .unwrap();
    assert_eq!(names(&info.env), ["A", "B"]);
    assert_eq!(names(&info.fact), ["message", "title"]);
    assert_eq!(names(&info.input), ["files", "ticket", "urgent"]);
    assert_eq!(names(&info.papote), ["branch"]);
    assert_eq!(check("plain text").unwrap(), TemplateInfo::default());
}

#[test]
fn a_raw_block_and_a_comment_name_nothing() {
    let t = "{% raw %}{{ env.X }}{% endraw %}{# {{ env.Y }} #}";
    assert_eq!(check(t).unwrap(), TemplateInfo::default());
    assert_eq!(rendered(t), "{{ env.X }}");
}

#[test]
fn a_dynamic_lookup_into_env_is_refused() {
    for t in [
        "{{ env[input.x] }}",
        "{{ env['A'] }}",
        "{% set e = env %}{{ e.A }}",
        "{% for k in env %}{{ k }}{% endfor %}",
        "{{ env | items }}",
        "line one\n{{ env }}",
    ] {
        let e = check(t).unwrap_err();
        assert!(e.message.contains("computed name"), "{t}: {e}");
    }
    assert_eq!(check("a\nb\n{{ env[1] }}").unwrap_err().line, Some(3));
}

#[test]
fn a_top_level_name_outside_the_namespaces_is_refused() {
    for t in [
        "{{ foo }}",
        "{{ range(3) }}",
        "{{ namespace() }}",
        "{{ user.name }}",
    ] {
        let e = check(t).unwrap_err();
        assert!(e.message.contains("env, papote, fact, input"), "{t}: {e}");
    }
    assert_eq!(check("x\n{{ foo }}").unwrap_err().line, Some(2));
    // Loop variables, `loop` and names the template sets are its own.
    check("{% for k, v in input.files | list | batch(1) %}{{ k }}{{ loop.first }}{% endfor %}")
        .unwrap();
    check("{% set a = 1 %}{{ a }}{% with b = 2 %}{{ b }}{% endwith %}").unwrap();
}

#[test]
fn a_render_enforces_the_checks_too() {
    assert!(
        refused("{{ env[input.x] }}")
            .message
            .contains("computed name")
    );
    assert!(
        refused("{{ range(2) }}")
            .message
            .contains("not defined here")
    );
}

#[test]
fn a_syntax_error_carries_its_line() {
    let e = check("one\ntwo {% if input.urgent %}\nthree").unwrap_err();
    assert_eq!(e.line, Some(2), "{e}");
    assert_eq!(
        e.message,
        "Unexpected end of template: the {% if input.urgent %} block opened on line 2 is never \
         closed. Add {% endif %}."
    );
    assert!(e.to_string().starts_with("line 2: "), "{e}");
    let e = check("{{ 1 + }}").unwrap_err();
    assert_eq!(e.line, Some(1));
    assert!(!e.message.contains("syntax error"), "{e}");
    assert!(e.message.starts_with(char::is_uppercase), "{e}");
    assert!(e.message.ends_with('.'), "{e}");
    let e = refused("x {{ input.ticket | nofilter }}");
    assert!(e.message.contains("unknown filter"), "{e}");
}

#[test]
fn include_extends_and_import_are_off() {
    for t in [
        "{% include 'x' %}",
        "{% extends 'x' %}",
        "{% import 'x' as y %}",
        "{% from 'x' import y %}",
    ] {
        assert!(check(t).is_err() || render(t, &ctx()).is_err(), "{t}");
    }
}

#[test]
fn whitespace_is_jinjas_default() {
    assert_eq!(
        rendered("a\n{% if true %}\nb\n{% endif %}\nc"),
        "a\n\nb\n\nc"
    );
    assert_eq!(rendered("a\n  {% if true %}b{% endif %}"), "a\n  b");
    assert_eq!(rendered("a\n{%- if true %}\nb\n{%- endif %}\nc"), "a\nb\nc");
    assert_eq!(rendered("ends\n"), "ends\n");
}

#[test]
fn the_filters_of_the_engine_work_and_text_is_not_escaped() {
    assert_eq!(
        rendered("{{ input.ticket | lower | replace('-', '_') }}"),
        "pap_482"
    );
    assert_eq!(rendered("{{ ' x ' | trim }}{{ 'a' | upper }}"), "xA");
    assert_eq!(rendered("{{ '<b>&' }}"), "<b>&");
    assert_eq!(
        rendered("{{ input.files | tojson }}"),
        "[\"a.rs\", \"b.rs\"]"
    );
}

#[test]
fn the_cap_is_ten_thousand_characters() {
    assert_eq!(rendered(&"é".repeat(10_000)).chars().count(), 10_000);
    let e = check(&"é".repeat(10_001)).unwrap_err();
    assert!(e.message.contains("at most 10000"), "{e}");
    assert!(render(&"é".repeat(10_001), &ctx()).is_err());
}

#[test]
fn a_runaway_loop_runs_out_of_fuel() {
    let t = "{% for a in input.files %}{% for b in input.files %}{% for c in input.files %}\
             {% for d in input.files %}{% for e in input.files %}{% for f in input.files %}\
             {% for g in input.files %}{% for h in input.files %}{% for i in input.files %}\
             {% for j in input.files %}{% for k in input.files %}{% for l in input.files %}\
             {% for m in input.files %}{% for n in input.files %}{% for o in input.files %}\
             x{% endfor %}{% endfor %}{% endfor %}{% endfor %}{% endfor %}{% endfor %}\
             {% endfor %}{% endfor %}{% endfor %}{% endfor %}{% endfor %}{% endfor %}\
             {% endfor %}{% endfor %}{% endfor %}";
    let e = refused(t);
    assert!(e.message.contains("fuel"), "{e}");
}
