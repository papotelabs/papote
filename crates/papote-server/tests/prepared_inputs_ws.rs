//! A prepared conversation's `file` and `conversation` inputs over the socket: a path rendered
//! as given, one that leaves the workspace folder refused; a conversation rendered by its title
//! and id, one the workspace lacks refused with one message whatever the reason.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};

/// A well-formed conversation id no store holds.
const NOWHERE: &str = "c_01ARZ3NDEKTSV4RRFFQ69G5FAV";

/// A connected client and a plugin `linker` whose manifest declares a preset with a `file`
/// input (defaulting to a `\`-separated path) and a required `conversation` input.
async fn setup() -> (
    Client,
    std::sync::Arc<papote_core::fakes::ScriptedProvider>,
    tempfile::TempDir,
) {
    let plugins = tempfile::tempdir().unwrap();
    let folder = plugins.path().join("linker");
    std::fs::create_dir_all(&folder).unwrap();
    let manifest = json!({
        "id": "linker", "name": "Linker", "version": "0.1.0", "api": 1,
        "contribute": { "shell.menu": [
            { "id": "refs", "place": "new-menu", "title": "Refs",
              "prepared": { "prompt": "File {{ input.path }}; see {{ input.ref }}",
                            "syntax": "jinja",
                            "inputs": [{ "name": "path", "type": "file", "default": "docs\\a.md" },
                                       { "name": "ref", "type": "conversation",
                                         "required": true }] } }
        ] }
    });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[plugins.path().to_path_buf()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (port, provider) = start_with(catalog).await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    (c, provider, plugins)
}

/// A new conversation of `workspace` titled `title`; its id.
async fn conversation_in(c: &mut Client, workspace: &str, title: &str) -> String {
    let created = c
        .call("conversation.create", json!({ "workspace": workspace }))
        .await;
    let id = created["result"]["conversation"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{created}"))
        .to_owned();
    rename(c, &id, title).await;
    id
}

async fn rename(c: &mut Client, id: &str, title: &str) {
    let renamed = c
        .call(
            "conversation.rename",
            json!({ "conversation": id, "title": title }),
        )
        .await;
    assert!(renamed["error"].is_null(), "{renamed}");
}

fn refs(inputs: Value) -> Value {
    json!({ "workspace": "default", "preset": "linker.refs", "place": "new-menu",
            "inputs": inputs })
}

/// The message of an invalid-params error.
fn refused(r: &Value) -> String {
    assert_eq!(r["error"]["code"], -32602, "{r}");
    r["error"]["message"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_file_is_its_path_and_a_conversation_its_title_and_id() {
    let (mut c, provider, _plugins) = setup().await;
    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    let inputs = &listed["result"]["presets"][0]["inputs"];
    assert_eq!(
        (&inputs[0]["type"], &inputs[1]["type"]),
        (&json!("file"), &json!("conversation")),
        "the manifest declares both: {listed}"
    );
    let id = conversation_in(&mut c, "default", "Kitchen notes").await;
    let r = c
        .call(
            "prepared.render",
            refs(json!({ "path": "src\\main.rs", "ref": id })),
        )
        .await;
    let text = format!("File src/main.rs; see \"Kitchen notes\" ({id})");
    assert_eq!(r["result"]["text"], text.as_str(), "{r}");
    assert_eq!(r["result"]["missingInputs"], json!([]), "{r}");
    let default = c.call("prepared.render", refs(json!({ "ref": id }))).await;
    assert!(
        default["result"]["text"]
            .as_str()
            .unwrap()
            .starts_with("File docs/a.md;"),
        "the default, `/`-separated: {default}"
    );

    // Renamed since the preview: the start answers `changed` and sends nothing.
    rename(&mut c, &id, "Pantry").await;
    let mut start = refs(json!({ "path": "src\\main.rs", "ref": id }));
    start["expect"] = json!(text);
    let changed = c.call("prepared.start", start.clone()).await;
    assert_eq!(
        changed["result"],
        json!({ "status": "changed" }),
        "{changed}"
    );
    provider.push_text("Done.");
    start["expect"] = json!(format!("File src/main.rs; see \"Pantry\" ({id})"));
    let started = c.call("prepared.start", start).await;
    let made = started["result"]["conversation"]
        .as_str()
        .unwrap_or_else(|| panic!("{started}"));
    c.wait_until_let_go(made).await;
}

#[tokio::test]
async fn a_path_that_leaves_the_workspace_folder_is_refused_naming_the_input() {
    let (mut c, _, _plugins) = setup().await;
    let id = conversation_in(&mut c, "default", "T").await;
    for (path, why) in [
        ("/etc/passwd", "absolute"),
        ("C:\\Windows\\x", "drive"),
        ("\\\\server\\share\\x", "UNC"),
        ("src/../../x", "\"..\""),
    ] {
        let r = c
            .call("prepared.render", refs(json!({ "path": path, "ref": id })))
            .await;
        let message = refused(&r);
        assert!(
            message.starts_with("input \"path\": ") && message.contains(why),
            "{path}: {message}"
        );
    }
    let set = |preset: Value| json!({ "workspace": "default", "presets": [{ "preset": preset }] });
    let file = |extra: Value| {
        let mut input = json!({ "name": "f", "type": "file" });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        json!({ "places": ["new-menu"], "title": "F", "syntax": "jinja",
                "prompt": "{{ input.f }}", "inputs": [input] })
    };
    let bad_default = c
        .call("prepared.set", set(file(json!({ "default": "../x" }))))
        .await;
    assert!(refused(&bad_default).contains("input \"f\": `default`"));
    let choices = c
        .call("prepared.set", set(file(json!({ "choices": ["a"] }))))
        .await;
    assert!(refused(&choices).contains("only a `choice`"));
    let conv_default = json!({ "places": ["new-menu"], "title": "C", "syntax": "jinja",
        "prompt": "{{ input.c }}",
        "inputs": [{ "name": "c", "type": "conversation", "default": NOWHERE }] });
    let r = c.call("prepared.set", set(conv_default)).await;
    assert!(refused(&r).contains("takes no `default`"));
}

#[tokio::test]
async fn a_conversation_the_workspace_lacks_is_refused_the_same_way_whatever_the_reason() {
    let (mut c, _, _plugins) = setup().await;
    let other = c.call("workspace.create", json!({ "name": "Other" })).await;
    let other = other["result"]["workspace"]["slug"]
        .as_str()
        .unwrap_or_else(|| panic!("{other}"))
        .to_owned();
    let elsewhere = conversation_in(&mut c, &other, "Secret plans").await;
    let deleted = conversation_in(&mut c, "default", "Gone").await;
    let gone = c
        .call("conversation.delete", json!({ "conversation": deleted }))
        .await;
    assert!(gone["result"].is_object(), "{gone}");

    let mut messages = Vec::new();
    for id in [NOWHERE, elsewhere.as_str(), deleted.as_str()] {
        for method in ["prepared.render", "prepared.start"] {
            let r = c.call(method, refs(json!({ "ref": id }))).await;
            messages.push(refused(&r).replace(id, "<id>"));
        }
    }
    assert_eq!(
        messages[0],
        "input \"ref\": no conversation <id> in this workspace"
    );
    assert!(messages.iter().all(|m| m == &messages[0]), "{messages:?}");
    let malformed = c
        .call("prepared.render", refs(json!({ "ref": "Secret plans" })))
        .await;
    assert!(refused(&malformed).starts_with("input \"ref\": "));
}

#[tokio::test]
async fn an_empty_conversation_is_required_and_the_check_reads_nothing() {
    let (mut c, _, _plugins) = setup().await;
    for inputs in [json!({}), json!({ "ref": "" })] {
        let r = c.call("prepared.render", refs(inputs)).await;
        assert_eq!(
            (&r["result"]["text"], &r["result"]["missingInputs"]),
            (&json!("File docs/a.md; see "), &json!(["ref"])),
            "{r}"
        );
    }
    let start = c.call("prepared.start", refs(json!({}))).await;
    assert!(refused(&start).contains("required"));
    let cleared = c
        .call("prepared.render", refs(json!({ "path": "", "ref": "" })))
        .await;
    assert_eq!(cleared["result"]["text"], "File ; see ", "{cleared}");

    let draft = json!({ "places": ["new-menu"], "syntax": "jinja",
        "prompt": "{{ input.f }} {{ input.c }}",
        "inputs": [{ "name": "f", "type": "file" },
                   { "name": "c", "type": "conversation", "required": true }] });
    let checked = c
        .call(
            "prepared.check",
            json!({ "workspace": "default", "draft": draft }),
        )
        .await;
    assert_eq!(checked["result"]["status"], "valid", "{checked}");
}
