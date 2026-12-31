//! `prepared.render` and `prepared.start` over the socket: a preset rendered by the core from
//! its facts, inputs, `papote.*` values and env names, and a conversation started from it with
//! the rendered text as its first message.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};

/// A variable no machine sets.
const UNSET: &str = "PAPOTE_PREPARED_TEST_UNSET_4C1B";

/// A plugin `asker` shipping one legacy preset at `start`, whose setup names an agent no
/// workspace has, and one with an input.
fn asker_catalog(dir: &std::path::Path) -> Catalog {
    let folder = dir.join("asker");
    std::fs::create_dir_all(&folder).unwrap();
    let manifest = json!({
        "id": "asker", "name": "Asker", "version": "0.1.0", "api": 1,
        "contribute": { "shell.menu": [
            { "id": "plan", "place": "start", "title": "Plan a feature",
              "prepared": { "prompt": "Plan a feature for {workspace}",
                            "choice": { "agent": "asker.planner" } } },
            { "id": "ticket", "places": ["new-menu", "start"], "title": "Ticket",
              "prepared": { "prompt": "Review {{ input.ticket }}{% if input.urgent %}!{% endif %}",
                            "syntax": "jinja",
                            "inputs": [{ "name": "ticket", "type": "text", "required": true },
                                       { "name": "urgent", "type": "bool" }] } }
        ] }
    });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.to_path_buf()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

/// A connected client whose workspace `default` has a Git folder on branch `feature/x`.
async fn setup() -> (
    Client,
    std::sync::Arc<papote_core::fakes::ScriptedProvider>,
    tempfile::TempDir,
    tempfile::TempDir,
) {
    let plugins = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(work.path().join(".git")).unwrap();
    std::fs::write(work.path().join(".git/HEAD"), "ref: refs/heads/feature/x\n").unwrap();
    let (port, provider) = start_with(asker_catalog(plugins.path())).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let folder = work.path().to_string_lossy().into_owned();
    let set = json!({ "workspace": "default", "settings": { "folder": folder } });
    assert!(c.call("settings.set", set).await.get("error").is_none());
    (c, provider, plugins, work)
}

/// Adds an own preset and returns its id.
async fn add_own(c: &mut Client, preset: Value) -> String {
    let set = c
        .call(
            "prepared.set",
            json!({ "workspace": "default", "presets": [{ "preset": preset }] }),
        )
        .await;
    set["result"]["added"][0]
        .as_str()
        .unwrap_or_else(|| panic!("{set}"))
        .to_owned()
}

fn run(preset: &str, place: &str, extra: Value) -> Value {
    let mut p = json!({ "workspace": "default", "preset": preset, "place": place });
    p.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    p
}

#[tokio::test]
async fn the_list_gives_places_syntax_inputs_and_whether_a_dialog_is_needed() {
    let (mut c, _, _plugins, _work) = setup().await;
    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    let presets = listed["result"]["presets"].as_array().unwrap();
    let plan = &presets[0];
    assert_eq!(plan["place"], "start", "the field the shell reads today");
    assert_eq!(plan["places"], json!(["start"]));
    assert_eq!(plan["syntax"], "legacy");
    assert_eq!(
        (&plan["inputs"], &plan["needsDialog"]),
        (&json!([]), &json!(false))
    );
    let ticket = &presets[1];
    assert_eq!(ticket["places"], json!(["new-menu", "start"]));
    assert_eq!(ticket["place"], "new-menu");
    assert_eq!(ticket["syntax"], "jinja");
    assert_eq!(ticket["needsDialog"], true);
    assert_eq!(ticket["inputs"][0]["name"], "ticket");
    assert_eq!(ticket["inputs"][0]["type"], "text");
    assert_eq!(ticket["inputs"][0]["required"], true);

    let env = add_own(
        &mut c,
        json!({ "places": ["new-menu"], "title": "Env", "syntax": "jinja",
                "prompt": format!("{{{{ env.{UNSET} | default('x') }}}}") }),
    )
    .await;
    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    let own = listed["result"]["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == env)
        .unwrap();
    assert_eq!(own["needsDialog"], true, "an env name needs the dialog");
}

#[tokio::test]
async fn a_plugin_preset_renders_from_its_facts_and_a_stored_legacy_preset_is_rewritten() {
    let (mut c, _, _plugins, _work) = setup().await;
    let r = c
        .call("prepared.render", run("asker.plan", "start", json!({})))
        .await;
    assert_eq!(
        r["result"],
        json!({ "status": "rendered", "text": "Plan a feature for default", "env": [],
                "papote": {}, "inputs": [] }),
        "{r}"
    );
    // An own preset as an older shell saves it: one `place`, a `{fact}` template.
    let id = add_own(
        &mut c,
        json!({ "place": "start", "title": "Old", "prompt": "Hi {workspace} {{x}}" }),
    )
    .await;
    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    let old = listed["result"]["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap();
    assert_eq!(old["places"], json!(["start"]));
    assert_eq!(old["syntax"], "jinja");
    let r = c
        .call("prepared.render", run(&id, "start", json!({})))
        .await;
    assert_eq!(r["result"]["text"], "Hi default {x}", "{r}");
}

#[tokio::test]
async fn inputs_papote_values_and_env_names_fill_the_template() {
    let (mut c, _, _plugins, work) = setup().await;
    let id = add_own(
        &mut c,
        json!({ "places": ["new-menu", "conversation/message"], "title": "Full",
                "syntax": "jinja",
                "prompt": "{{ input.who }}|{{ papote.branch }}|{{ papote.workspace }}|{{ papote.folder }}|{{ papote.date }}|{{ papote.time }}|{{ papote.file }}|{{ papote.selection }}|{{ fact.message }}|{{ input.on }}|{% for f in input.files %}[{{ f }}]{% endfor %}",
                "inputs": [{ "name": "who", "type": "text", "required": true },
                           { "name": "on", "type": "bool" },
                           { "name": "files", "type": "list" }] }),
    )
    .await;
    let r = c
        .call(
            "prepared.render",
            run(
                &id,
                "conversation/message",
                json!({ "facts": { "message": "M" }, "selection": "SEL", "file": "src/a.rs",
                        "inputs": { "who": "me", "on": true, "files": ["a", "", "b"] } }),
            ),
        )
        .await;
    let result = &r["result"];
    assert_eq!(result["status"], "rendered", "{r}");
    let text = result["text"].as_str().unwrap();
    let parts: Vec<&str> = text.split('|').collect();
    let folder = work.path().to_string_lossy().into_owned();
    assert_eq!(parts[..2], ["me", "feature/x"][..], "{text}");
    assert!(!parts[2].is_empty(), "the workspace's name: {text}");
    assert_eq!(parts[3], folder, "{text}");
    assert_eq!(parts[4].len(), 10, "YYYY-MM-DD: {text}");
    assert_eq!(parts[5].len(), 5, "HH:MM: {text}");
    assert_eq!(parts[6..9], ["src/a.rs", "SEL", "M"][..]);
    assert_eq!(parts[9..], ["True", "[a][b]"][..], "{text}");
    assert_eq!(result["papote"]["branch"], "feature/x");
    assert_eq!(result["inputs"], json!(["files", "on", "who"]));
    assert_eq!(result["env"], json!([]));
}

#[tokio::test]
async fn the_env_names_used_say_whether_each_is_set_and_never_give_a_value() {
    let (mut c, _, _plugins, _work) = setup().await;
    let id = add_own(
        &mut c,
        json!({ "places": ["new-menu"], "title": "P", "syntax": "jinja",
                "prompt": "{{ env.PATH }}" }),
    )
    .await;
    let r = c
        .call("prepared.render", run(&id, "new-menu", json!({})))
        .await;
    let result = &r["result"];
    // Asserted as booleans: an environment value never goes into an assertion message.
    let path = std::env::var("PATH").unwrap();
    let in_text = result["text"] == path.as_str();
    assert!(in_text, "the machine's value is in the rendered text");
    let names_only = result["env"] == json!([{ "name": "PATH", "set": true }]);
    assert!(
        names_only,
        "the env list holds names and whether they are set"
    );
    let leaked = result["env"].to_string().contains(&path);
    assert!(!leaked, "the env list never carries a value");
}

#[tokio::test]
async fn a_missing_env_value_is_an_error_naming_it_unless_given_for_one_start() {
    let (mut c, _, _plugins, _work) = setup().await;
    let id = add_own(
        &mut c,
        json!({ "places": ["new-menu"], "title": "E", "syntax": "jinja",
                "prompt": format!("Token {{{{ env.{UNSET} }}}}") }),
    )
    .await;
    let r = c
        .call("prepared.render", run(&id, "new-menu", json!({})))
        .await;
    assert_eq!(r["result"]["status"], "failed", "{r}");
    assert!(
        r["result"]["message"].as_str().unwrap().contains(UNSET),
        "{r}"
    );
    assert_eq!(r["result"]["missingEnv"], json!([UNSET]), "{r}");
    assert_eq!(r["result"]["env"], json!([{ "name": UNSET, "set": false }]));
    let r = c
        .call(
            "prepared.render",
            run(&id, "new-menu", json!({ "env": { UNSET: "one-off" } })),
        )
        .await;
    assert_eq!(r["result"]["text"], "Token one-off", "{r}");
    assert_eq!(r["result"]["env"], json!([{ "name": UNSET, "set": false }]));
    let stored = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    assert!(
        !stored.to_string().contains("one-off"),
        "a one-off value is never stored"
    );
}

#[tokio::test]
async fn a_template_that_fails_carries_its_line_and_a_bad_request_is_refused() {
    let (mut c, _, _plugins, _work) = setup().await;
    let id = add_own(
        &mut c,
        json!({ "places": ["new-menu", "conversation/message"], "title": "L",
                "syntax": "jinja", "prompt": "one\ntwo {{ fact.message }}" }),
    )
    .await;
    let r = c
        .call("prepared.render", run(&id, "new-menu", json!({})))
        .await;
    assert_eq!(r["result"]["status"], "failed", "{r}");
    assert_eq!(r["result"]["line"], 2, "{r}");

    let refused = |r: &Value, needle: &str| {
        assert_eq!(r["error"]["code"], -32602, "{r}");
        assert!(
            r["error"]["message"].as_str().unwrap().contains(needle),
            "{r}"
        );
    };
    let elsewhere = c
        .call("prepared.render", run(&id, "files.tree-row", json!({})))
        .await;
    refused(&elsewhere, "not offered at the place");
    let required = c
        .call(
            "prepared.render",
            run("asker.ticket", "new-menu", json!({})),
        )
        .await;
    refused(&required, "required");
    let wrong = c
        .call(
            "prepared.render",
            run(
                "asker.ticket",
                "new-menu",
                json!({ "inputs": { "ticket": 4 } }),
            ),
        )
        .await;
    refused(&wrong, "a string");
    let unknown = c
        .call("prepared.render", run("own.99", "new-menu", json!({})))
        .await;
    refused(&unknown, "own.99");
    let mut bad = run(&id, "new-menu", json!({}));
    bad["nope"] = json!(1);
    assert_eq!(
        c.call("prepared.render", bad).await["error"]["code"],
        -32602
    );
    let mut other = run(&id, "new-menu", json!({}));
    other["workspace"] = json!("nowhere");
    assert_eq!(
        c.call("prepared.render", other).await["error"]["code"],
        -32001
    );
}

fn draft_params(draft: Value, extra: Value) -> Value {
    let mut p = json!({ "workspace": "default", "place": "new-menu", "draft": draft });
    p.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    p
}

#[tokio::test]
async fn a_draft_renders_without_a_preset_and_stores_nothing() {
    let (mut c, _, _plugins, _work) = setup().await;
    let draft = json!({
        "prompt": "Hi {{ input.who }} {{ papote.workspace }}",
        "inputs": [{ "name": "who", "type": "text", "required": true }],
        "places": ["new-menu"],
    });
    let r = c
        .call(
            "prepared.render",
            draft_params(draft.clone(), json!({ "inputs": { "who": "me" } })),
        )
        .await;
    assert_eq!(r["result"]["status"], "rendered", "{r}");
    assert_eq!(r["result"]["text"], "Hi me Default", "{r}");
    // `preset` may name the one being edited, even a stored one: the draft wins.
    let r = c
        .call(
            "prepared.render",
            draft_params(
                draft,
                json!({ "preset": "asker.ticket", "inputs": { "who": "you" } }),
            ),
        )
        .await;
    assert_eq!(r["result"]["text"], "Hi you Default", "{r}");
    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    let own = listed["result"]["presets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["plugin"] == "own")
        .count();
    assert_eq!(own, 0, "a draft is never stored");
}

#[tokio::test]
async fn a_draft_follows_the_rules_of_an_own_preset() {
    let (mut c, _, _plugins, _work) = setup().await;
    let render = |prompt: String| {
        draft_params(
            json!({ "prompt": prompt, "places": ["new-menu"] }),
            json!({}),
        )
    };
    let r = c
        .call("prepared.render", render(format!("{{{{ env.{UNSET} }}}}")))
        .await;
    assert_eq!(r["result"]["status"], "failed", "{r}");
    assert_eq!(r["result"]["missingEnv"], json!([UNSET]), "{r}");
    let r = c
        .call("prepared.render", render("a\n{{ fact.message }}".into()))
        .await;
    assert_eq!(r["result"]["line"], 2, "strict undefined: {r}");
    let r = c
        .call("prepared.render", render("{{ input.nope }}".into()))
        .await;
    assert_eq!(r["result"]["status"], "failed", "inputs are checked: {r}");
    let bad = draft_params(json!({ "prompt": "x", "places": [] }), json!({}));
    let r = c.call("prepared.render", bad).await;
    assert_eq!(r["error"]["code"], -32602, "{r}");
    let none = json!({ "workspace": "default", "place": "new-menu" });
    let r = c.call("prepared.render", none).await;
    assert_eq!(r["error"]["code"], -32602, "{r}");
}

#[tokio::test]
async fn a_start_refuses_a_draft() {
    let (mut c, _, _plugins, _work) = setup().await;
    let p = draft_params(
        json!({ "prompt": "x", "places": ["new-menu"] }),
        json!({ "preset": "asker.plan" }),
    );
    let r = c.call("prepared.start", p).await;
    assert_eq!(r["error"]["code"], -32602, "{r}");
    let snap = c.resub("workspace/default").await;
    assert_eq!(snap["snapshot"]["conversations"], json!({}), "{snap}");
}

#[tokio::test]
async fn a_start_creates_the_conversation_and_sends_the_rendered_text() {
    let (mut c, provider, _plugins, _work) = setup().await;
    provider.push_text("Done.");
    let r = c
        .call(
            "prepared.start",
            run(
                "asker.ticket",
                "new-menu",
                json!({ "inputs": { "ticket": "PAP-482", "urgent": true } }),
            ),
        )
        .await;
    let conv = r["result"]["conversation"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    c.wait_until_let_go(conv).await;
    let snap = c.resub(&format!("conversation/{conv}")).await;
    let messages: Vec<&Value> = snap["snapshot"]["messages"]
        .as_object()
        .unwrap()
        .values()
        .collect();
    let first = messages
        .iter()
        .find(|m| m["role"] == "user")
        .expect("the sent message");
    assert!(first.to_string().contains("Review PAP-482!"), "{first}");
    assert!(
        messages.iter().any(|m| m["role"] == "assistant"),
        "the turn ran"
    );
}

#[tokio::test]
async fn a_start_uses_the_workspaces_defaults_for_a_setup_it_lacks_and_never_an_approval_level() {
    let (mut c, provider, _plugins, _work) = setup().await;
    provider.push_text("Done.");
    let r = c
        .call("prepared.start", run("asker.plan", "start", json!({})))
        .await;
    let conv = r["result"]["conversation"]
        .as_str()
        .unwrap_or_else(|| panic!("{r}"));
    c.wait_until_let_go(conv).await;
    let snap = c.resub("workspace/default").await;
    let made = &snap["snapshot"]["conversations"][conv];
    assert_eq!(
        made["agent"], "assistant",
        "the agent the workspace lacks is left out: {made}"
    );
    assert!(
        made.get("approvalMode").is_some(),
        "the workspace's own level: {made}"
    );
}

#[tokio::test]
async fn a_start_that_fails_creates_nothing() {
    let (mut c, _, _plugins, _work) = setup().await;
    let id = add_own(
        &mut c,
        json!({ "places": ["new-menu"], "title": "E", "syntax": "jinja",
                "prompt": format!("{{{{ env.{UNSET} }}}}") }),
    )
    .await;
    let before = c.resub("workspace/default").await["snapshot"]["conversations"]
        .as_object()
        .unwrap()
        .len();
    let r = c
        .call("prepared.start", run(&id, "new-menu", json!({})))
        .await;
    assert_eq!(r["error"]["code"], -32602, "{r}");
    assert!(
        r["error"]["message"].as_str().unwrap().contains(UNSET),
        "{r}"
    );
    let after = c.resub("workspace/default").await["snapshot"]["conversations"]
        .as_object()
        .unwrap()
        .len();
    assert_eq!(before, after);
}
