//! The hint of a failed `papote.run_trimmed` run whose output says a program it started by name
//! was not found ([`crate::command::missing`]): shown after the body, cut or compacted, never
//! saved; absent for a pass, a timeout, another failure or a program already run. The `PATH`
//! rule itself does not change: `command`.

use super::command::cmd_world;
use super::confirm_notify::result_of;
use crate::command::fake::RunScript;
use crate::command::runner::CommandFinished;
use crate::conversation::SettingsPatch;
use crate::fakes::block_on;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;

const GIT_MISSING: &str = "failed to run git: unable to find git executable in PATH\n";

const GIT_HINT: &str = "Hint: `git` may not have been found by a program this command started. \
    Such a program is found by name only once this conversation has run it: run it once (for \
    instance `git --version`), then this command again.";

#[test]
fn a_failed_run_naming_a_missing_program_ends_with_the_hint_never_saved() {
    let c = cmd_world();
    c.on_path(&["gh"]);
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: Some(1),
        stderr: GIT_MISSING.into(),
        ..Default::default()
    })));
    c.call("t1", json!({ "argv": ["gh", "pr", "view"] }));
    c.w.provider.push_text("Hm.");
    c.w.send("Look.");
    let (text, is_error) = result_of(&c.w, "t1");
    assert!(!is_error, "still a non-zero exit, not an error");
    assert_eq!(
        text,
        format!(
            "[not compacted: no rtk filter for \"gh\" · exit code 1 · 1 lines · output \
             out_1]\n{}\n{GIT_HINT}",
            GIT_MISSING.trim_end()
        )
    );
    assert_eq!(c.fake.outputs()[0].text, GIT_MISSING, "saved as printed");
}

#[test]
fn the_hint_shows_when_the_body_was_cut_or_compacted() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    let patch = SettingsPatch {
        command_result_lines: Some(20),
        command_head_lines: Some(5),
        ..Default::default()
    };
    block_on(c.w.engine.set_settings(&c.w.slug, &patch)).unwrap();
    // The wording sits in the middle, which the cut leaves out.
    let long: String = (1..=100)
        .map(|i| match i {
            50 => "Error: spawn node ENOENT\n".to_owned(),
            _ => format!("line {i}\n"),
        })
        .collect();
    c.fake.push_exit(1, &long);
    c.call("t1", json!({ "argv": ["cargo", "build"], "raw": true }));
    c.fake.set_rtk(Ok("FAILED a\n".repeat(3)));
    c.fake.push_exit(101, &long);
    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Hm.");
    c.w.send("Build.");
    let node = "Hint: `node` may not have been found";
    let (cut, _) = result_of(&c.w, "t1");
    assert!(!cut.contains("spawn node"), "cut from the body: {cut}");
    let last = cut.lines().last().unwrap_or_default();
    assert!(last.starts_with(node), "{cut}");
    let (compacted, _) = result_of(&c.w, "t2");
    assert!(compacted.starts_with("[compacted"), "{compacted}");
    assert!(!compacted.contains("spawn node"), "{compacted}");
    assert!(
        compacted.ends_with("then this command again."),
        "{compacted}"
    );
    assert_eq!(compacted.matches("Hint:").count(), 1, "one hint");
}

#[test]
fn no_hint_for_a_pass_a_timeout_another_failure_or_a_program_already_run() {
    let c = cmd_world();
    c.on_path(&["gh", "git"]);
    c.fake.push_exit(0, GIT_MISSING);
    c.call("t1", json!({ "argv": ["gh", "pr", "view"] }));
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: None,
        timed_out: true,
        stdout: GIT_MISSING.into(),
        ..Default::default()
    })));
    c.call(
        "t2",
        json!({ "argv": ["gh", "pr", "view"], "timeoutSeconds": 5 }),
    );
    c.fake.push_exit(
        1,
        "error[E0425]: cannot find value `x`\nHTTP 404 not found\n",
    );
    c.call("t3", json!({ "argv": ["gh", "pr", "view"] }));
    // Once git ran, gh that still says it is missing gets no hint: it would be wrong.
    c.fake.push_exit(0, "git version 2.47\n");
    c.call("t4", json!({ "argv": ["git", "--version"] }));
    c.fake.push_exit(1, GIT_MISSING);
    c.call("t5", json!({ "argv": ["gh", "pr", "view"] }));
    c.w.provider.push_text("Hm.");
    c.w.send("Look.");
    for id in ["t1", "t2", "t3", "t5"] {
        let (text, _) = result_of(&c.w, id);
        assert!(!text.contains("Hint:"), "{id}: {text}");
    }
    assert!(result_of(&c.w, "t2").1, "the timeout is still an error");
}

#[test]
fn a_missing_program_named_by_a_failed_run_adds_no_folder_to_path() {
    let c = cmd_world();
    c.w.plugins.set_programs(BTreeMap::from([
        ("gh".to_owned(), PathBuf::from("/gh/gh")),
        ("git".to_owned(), PathBuf::from("/git/git")),
        ("node".to_owned(), PathBuf::from("/node/node")),
    ]));
    c.fake.push_exit(1, "Error: spawn node ENOENT\n");
    c.call("t1", json!({ "argv": ["gh", "pr", "view"] }));
    c.call("t2", json!({ "argv": ["git", "status"] }));
    c.w.provider.push_text("Hm.");
    c.w.send("Look.");
    assert!(result_of(&c.w, "t1").0.contains("Hint: `node`"));
    let ran = c.fake.requests();
    assert_eq!(
        ran[1].program_dirs,
        [PathBuf::from("/git"), PathBuf::from("/gh")],
        "its own folder, then those already run: never node's"
    );
}
