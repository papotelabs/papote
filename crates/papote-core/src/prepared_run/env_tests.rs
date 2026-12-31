// Test setup panics on a broken fixture: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::tests::{failure, machine, papote, preset, request};
use super::*;
use crate::prepared_template::PartSource;
use serde_json::json;

fn plugin_preset(prompt: &str) -> PreparedPreset {
    let mut p = preset(prompt, "jinja", json!([]));
    p.id = crate::presets::PresetId::parse("files.explain").unwrap();
    p.plugin = "files".into();
    p
}

#[test]
fn an_unset_env_name_read_through_default_renders() {
    for t in [
        "{{ env.NOPE | default('a') }}",
        "{% if env.NOPE is defined %}x{% else %}a{% endif %}",
        "{{ env.NOPE | d('a') }}",
    ] {
        let p = preset(t, "jinja", json!([]));
        let got = render_preset(&p, &request(json!({})), papote, machine).unwrap();
        assert_eq!(got.text, "a", "{t}");
        assert_eq!(got.env[0].name, "NOPE");
        assert!(!got.env[0].set);
    }
}

#[test]
fn every_missing_env_name_is_listed_with_the_preview() {
    let p = preset(
        "Hi {{ env.NOPE }}\nby {{ env.GITHUB_USER }} {{ env.SOFT | default('s') }} {{ env.ALSO }}",
        "jinja",
        json!([]),
    );
    let f = failure(render_preset(&p, &request(json!({})), papote, machine).unwrap_err());
    assert_eq!(
        f.missing_env,
        ["ALSO", "NOPE"],
        "not SOFT: it has a default"
    );
    assert_eq!(f.error.line, Some(1));
    assert!(
        f.error.message.contains("env.ALSO, env.NOPE"),
        "{}",
        f.error
    );
    assert!(!f.error.message.contains("sebastien"), "never a value");
    let joined: String = f.parts.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(joined, "Hi \nby sebastien s ");
    let missing: Vec<&str> = f
        .parts
        .iter()
        .filter(|p| p.missing)
        .filter_map(|p| p.name.as_deref())
        .collect();
    assert_eq!(missing, ["NOPE", "ALSO"], "where each would be");
    assert!(
        f.parts
            .iter()
            .any(|p| p.from == Some(PartSource::Env) && p.text == "sebastien")
    );
}

#[test]
fn another_failure_keeps_the_missing_names_but_no_preview() {
    let p = preset(
        "{{ env.NOPE }} {{ fact.message }}",
        "jinja",
        json!([{ "name": "t", "type": "text", "required": true }]),
    );
    let f = failure(render_preset(&p, &request(json!({})), papote, machine).unwrap_err());
    assert_eq!(f.missing_env, ["NOPE"]);
    assert!(f.parts.is_empty());
    assert!(!f.error.message.contains("not set"), "{}", f.error);
    assert_eq!(f.missing_inputs, ["t"]);
}

#[test]
fn a_rendered_start_has_its_parts_and_a_one_off_value_counts_as_set() {
    let p = preset("{{ env.NOPE }}/{{ fact.workspace }}", "jinja", json!([]));
    let req = request(json!({ "env": { "NOPE": "x" }, "facts": { "workspace": "w" } }));
    let got = render_preset(&p, &req, papote, machine).unwrap();
    assert_eq!(got.text, "x/w");
    assert_eq!(
        got.parts,
        [
            RenderPart::of(PartSource::Env, "NOPE", "x"),
            RenderPart::plain("/"),
            RenderPart::of(PartSource::Fact, "workspace", "w"),
        ]
    );
}

#[test]
fn a_plugins_preset_naming_env_is_refused_before_any_is_read() {
    let p = plugin_preset("one\n{{ env.GITHUB_USER }}");
    let err = render_preset(&p, &request(json!({})), papote, |_| {
        panic!("no env value is read for a plugin's preset")
    })
    .unwrap_err();
    let e = failure(err).error;
    assert_eq!(
        e.message,
        "prepared conversation explain of plugin files uses env.GITHUB_USER: only your own \
         prepared conversations may read your machine's variables"
    );
    assert_eq!(e.line, Some(2));
}

#[test]
fn an_env_value_never_reaches_an_error_message() {
    let env = BTreeMap::from([
        ("A".to_owned(), "hunter2-secret".to_owned()),
        ("B".to_owned(), "ab".to_owned()),
    ]);
    assert_eq!(
        scrubbed("cannot add 'hunter2-secret' to ab", &env),
        "cannot add 'env.A' to ab",
        "a value too short to say anything is left"
    );
    // The engine's own messages, whatever they quote.
    for t in [
        "{{ env.GITHUB_USER + 1 }}",
        "{{ env.GITHUB_USER | int(strict=true) }}",
        "{{ env.GITHUB_USER.nope.deeper }}",
        "{{ range(env.GITHUB_USER) }}",
    ] {
        let p = preset(t, "jinja", json!([]));
        if let Err(err) = render_preset(&p, &request(json!({})), papote, machine) {
            let leaked = format!("{err:?}").contains("sebastien");
            assert!(!leaked, "{t}: the value is not in the error");
        }
    }
}

#[test]
fn the_check_renders_with_sample_values_and_reads_nothing() {
    let p = preset(
        "{{ env.X }} {{ papote.branch }} {{ fact.message }} {{ input.t | upper }}",
        "jinja",
        json!([{ "name": "t", "type": "text", "required": true, "default": "d" }]),
    );
    let info = check_preset(&p).unwrap();
    assert_eq!(info.env.iter().collect::<Vec<_>>(), ["X"]);

    let fail = |p: &PreparedPreset| check_preset(p).unwrap_err();
    let broken = preset("ok\n{% if input.t %}", "jinja", json!([]));
    assert_eq!(fail(&broken).line, Some(2));
    assert!(
        fail(&preset("  ", "jinja", json!([])))
            .message
            .contains("empty")
    );
    let undeclared = preset("{{ input.nope }}", "jinja", json!([]));
    assert!(fail(&undeclared).message.contains("input.nope"));
    let bad_inputs = preset("x", "jinja", json!([{ "name": "1x", "type": "text" }]));
    assert!(fail(&bad_inputs).message.contains("inputs"));
    let env = fail(&plugin_preset("{{ env.HOME }}"));
    assert!(env.message.contains("only your own"), "{env}");
    let level: PreparedPreset = {
        let mut p = preset("x", "jinja", json!([]));
        p.choice = serde_json::from_value(json!({ "approvalMode": "never" })).unwrap();
        p
    };
    assert!(fail(&level).message.contains("approvalMode"));
    // A legacy fact whose name MiniJinja does not list still gets a sample.
    assert!(check_preset(&preset("{tree-row} {x_y}", "legacy", json!([]))).is_ok());
    let wrong_type = preset(
        "{{ input.t + 1 }}",
        "jinja",
        json!([{ "name": "t", "type": "text" }]),
    );
    assert!(check_preset(&wrong_type).is_err(), "the sample render runs");
}
