//! `papote.run_trimmed` end to end over the socket, with a real program found on the server's
//! `PATH`: the approval mode set with `conversation.choose`, a turn running a shell its level
//! lets through, the saved output read back with `conversation.output`, and the workspace's
//! Always deny list (`settings.saveAlwaysDeny`) refusing it with no card. Papote keeps no grant
//! of its own: `settings.coreGrant` and `settings.changeCoreGrant` are gone. No `rtk` is beside
//! the test executable, so the result says it is not compacted.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::fakes::ScriptedProvider;
use serde_json::{Value, json};

/// A program the server finds on this test's `PATH`, the arguments that make it print one
/// line, and a word of that line: the OS's shell saying `hello`, else `rustc --version`, which
/// any `PATH` that runs this test reaches (an agent's sandbox may leave the OS's folders out:
/// on Windows `cmd` is then nowhere on `PATH`).
fn program() -> (&'static str, Vec<&'static str>, &'static str) {
    let shell = if cfg!(windows) {
        ("cmd", vec!["/c", "echo hello"], "hello")
    } else {
        ("sh", vec!["-c", "echo hello"], "hello")
    };
    if on_path(shell.0) {
        shell
    } else {
        ("rustc", vec!["--version"], "rustc")
    }
}

/// Whether `program` is on this process's `PATH` (with `PATHEXT` on Windows), where the
/// server looks for it: a test environment whose `PATH` lacks the OS's shell cannot run it.
fn on_path(program: &str) -> bool {
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into())
            .split(';')
            .map(str::to_owned)
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            exts.iter()
                .any(|ext| dir.join(format!("{program}{ext}")).is_file())
        })
    })
}

/// The tool result the provider was last sent.
fn last_result(provider: &ScriptedProvider) -> Value {
    let request = provider.requests().pop().unwrap();
    serde_json::to_value(&request.messages.last().unwrap().blocks[0]).unwrap()
}

#[tokio::test]
async fn a_program_found_on_path_runs_in_a_turn_and_always_deny_refuses_it() {
    let (program, args, said) = program();
    assert!(
        on_path(program),
        "{program} is not on this test's PATH ({:?}): the server finds programs there, as \
         papote.run_trimmed does",
        std::env::var_os("PATH")
    );
    let app_data = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let (port, provider) = start_sandboxed(
        papote_plugin_host::Catalog::default(),
        sandbox(app_data.path()),
    )
    .await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    // Papote's own grant is gone, and its methods with it.
    for method in [
        "settings.coreGrant",
        "settings.changeCoreGrant",
        "settings.corePermissions",
    ] {
        let gone = c.call(method, json!({ "workspace": "default" })).await;
        assert_eq!(gone["error"]["code"], -32601, "{method}: {gone}");
    }

    let set = c
        .call(
            "settings.set",
            json!({ "workspace": "default",
                "settings": { "folder": folder.path().to_string_lossy() } }),
        )
        .await;
    assert!(set["result"].is_object(), "{set}");
    let id = c.create().await;
    let chosen = c
        .call(
            "conversation.choose",
            json!({ "conversation": id, "choice": { "approvalMode": "never" } }),
        )
        .await;
    assert_eq!(
        chosen["result"]["conversation"]["approvalMode"], "never",
        "{chosen}"
    );

    let mut argv = vec![program];
    argv.extend(args);
    provider.push_tool_call("toolu_1", "papote__run_trimmed", json!({ "argv": argv }));
    provider.push_text("It printed its line.");
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Run it." }),
    )
    .await;
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;

    let result = last_result(&provider);
    let content = result["content"].as_str().unwrap();
    assert!(
        content.starts_with("[not compacted: no rtk filter for \"")
            && content.contains("exit code 0 · 1 lines · output out_1]")
            && content.contains(said),
        "{result}"
    );
    assert_eq!(result["isError"], false);
    assert_eq!(result["command"]["exitCode"], 0, "{result}");
    assert_eq!(result["command"]["output"], "out_1");

    let page = c
        .call(
            "conversation.output",
            json!({ "conversation": id, "output": "out_1" }),
        )
        .await;
    assert_eq!(page["result"]["exitCode"], 0, "{page}");
    assert!(page["result"]["text"].as_str().unwrap().contains(said));
    assert_eq!(page["result"]["argv"], json!(argv));
    let missing = c
        .call(
            "conversation.output",
            json!({ "conversation": id, "output": "out_7" }),
        )
        .await;
    assert_eq!(missing["error"]["code"], -32001, "{missing}");
    assert_eq!(missing["error"]["data"]["reason"], "unknown-output");

    // The workspace's Always deny list refuses it above every level, Never ask included.
    let item = format!("program:{program}");
    let denied = c
        .call(
            "settings.saveAlwaysDeny",
            json!({ "scope": { "workspace": "default" }, "items": [item] }),
        )
        .await;
    assert_eq!(denied["result"]["items"], json!([item]), "{denied}");
    provider.push_tool_call("toolu_2", "papote__run_trimmed", json!({ "argv": argv }));
    provider.push_text("Refused.");
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Again." }),
    )
    .await;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    let result = last_result(&provider);
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(
        result["content"],
        format!(
            "refused by this workspace's Always deny list: {item}. Only the person can change \
             it, in Settings › Agents & models › Approval levels."
        )
    );
}

#[tokio::test]
async fn without_a_sandbox_the_command_methods_say_so() {
    let (port, _provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let id = c.create().await;
    let reply = c
        .call(
            "conversation.output",
            json!({ "conversation": id, "output": "out_1" }),
        )
        .await;
    assert_eq!(
        reply["error"]["message"], "conflict: commands are not available here",
        "{reply}"
    );
}
