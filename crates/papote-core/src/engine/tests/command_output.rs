//! The saved output of `papote.run_trimmed` and its companions over the fake command ports:
//! compaction with and without `rtk`, what stops a program, Settings changing the grant, and
//! reading an output back. The core's grant and its card: `command`.

use super::World;
use super::command::cmd_world;
use super::confirm_notify::result_of;
use crate::command::fake::RunScript;
use crate::command::runner::{CommandError, CommandFinished, CompactError};
use crate::fakes::block_on;
use crate::message::{Block, Role};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn meta_of(w: &World, id: &str) -> Option<Value> {
    w.messages()
        .iter()
        .filter(|m| m.role == Role::Tool)
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                command,
                ..
            } if tool_call_id.0 == id => Some(serde_json::to_value(command).unwrap()),
            _ => None,
        })
}

#[test]
fn the_output_is_saved_first_then_compacted_and_read_back() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    let raw: String = (1..=212).map(|n| format!("line {n}\n")).collect();
    c.fake.push_exit(1, &raw);
    c.fake.set_rtk(Ok("FAILED a\n".repeat(18)));
    c.call("t1", json!({ "argv": ["cargo", "test"], "cwd": "crates" }));
    c.w.provider.push_tool_call(
        "r1",
        "papote__read_output",
        json!({ "output": "out_1", "from": 211, "to": 400 }),
    );
    c.w.provider.push_tool_call(
        "l1",
        "papote__trim_log",
        json!({ "output": "out_1", "maxLines": 3 }),
    );
    c.w.provider.push_text("Two tests fail.");
    c.w.send("Test it.");

    let (text, is_error) = result_of(&c.w, "t1");
    assert!(!is_error, "a non-zero exit is not an error");
    assert!(
        text.starts_with(
            "[compacted: 212 → 18 lines, 194 left out · exit code 1 · output out_1]\nFAILED a"
        ),
        "{text}"
    );
    assert_eq!(
        meta_of(&c.w, "t1").unwrap(),
        json!({ "argv": ["cargo", "test"], "exitCode": 1, "output": "out_1" })
    );
    assert_eq!(
        c.fake.outputs()[0].text,
        raw,
        "the raw output is kept whole"
    );
    assert_eq!(c.fake.compacted()[0].0, "cargo-test");
    let req = &c.fake.requests()[0];
    assert_eq!(req.cwd, c.folder.join("crates"));
    assert_eq!(req.args, ["test"]);
    assert_eq!(
        result_of(&c.w, "r1"),
        ("211: line 211\n212: line 212".into(), false)
    );
    assert_eq!(
        result_of(&c.w, "l1"),
        ("No error lines found in 212 lines.".into(), false)
    );
}

#[test]
fn without_rtk_the_raw_output_is_shown_and_marked() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push_exit(0, "a\nb\n");
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.w.provider.push_text("Fine.");
    c.w.send("Test it.");
    assert_eq!(
        result_of(&c.w, "t1"),
        (
            "[not compacted: rtk unavailable (not bundled) · exit code 0 · 2 lines · output \
             out_1]\na\nb"
                .into(),
            false
        )
    );
    // A crash of rtk, or raw asked, likewise.
    c.fake.set_rtk(Err(CompactError::Failed("exit 101".into())));
    c.fake.push_exit(0, "a\n");
    c.fake.push_exit(0, "a\n");
    c.call("t2", json!({ "argv": ["cargo", "test"] }));
    c.call("t3", json!({ "argv": ["cargo", "test"], "raw": true }));
    c.w.provider.push_text("Fine.");
    c.w.send("Again.");
    assert!(
        result_of(&c.w, "t2")
            .0
            .starts_with("[not compacted: rtk failed (exit 101)")
    );
    assert!(
        result_of(&c.w, "t3")
            .0
            .starts_with("[not compacted: raw output asked")
    );
}

#[test]
fn what_stops_a_program_running_is_an_error() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: None,
        timed_out: true,
        stdout: "half\n".into(),
        ..Default::default()
    })));
    c.fake
        .push(RunScript::Ends(Err(CommandError::ProgramMissing {
            name: "cargo".into(),
            path: "/bin/cargo".into(),
        })));
    c.call(
        "t1",
        json!({ "argv": ["cargo", "build"], "timeoutSeconds": 5 }),
    );
    c.call("t2", json!({ "argv": ["cargo", "build"] }));
    c.call("t3", json!({ "argv": ["cargo"], "cwd": "../elsewhere" }));
    c.w.provider.push_text("Hm.");
    c.w.send("Build.");

    let (text, err) = result_of(&c.w, "t1");
    assert!(err && text.starts_with("[timed out after 5 s"), "{text}");
    assert_eq!(meta_of(&c.w, "t1").unwrap()["exitCode"], Value::Null);
    assert_eq!(
        c.fake.outputs()[0].text,
        "half\n",
        "the partial output is kept"
    );
    assert_eq!(
        result_of(&c.w, "t2"),
        (
            "program-missing: cargo is no longer at /bin/cargo".into(),
            true
        )
    );
    assert!(result_of(&c.w, "t3").0.starts_with("bad cwd"));
    assert_eq!(c.fake.requests().len(), 2);
}

#[test]
fn settings_change_the_core_grant_and_refuse_bad_entries_whole() {
    let c = cmd_world();
    c.w.plugins.set_programs(BTreeMap::from([(
        "pnpm".to_owned(),
        PathBuf::from("/tools/pnpm"),
    )]));
    let change = crate::command::grant::CoreGrantChange {
        add_programs: vec!["pnpm".into(), "nowhere".into()],
        add_network: vec!["https://registry.npmjs.org".into()],
        ..Default::default()
    };
    let view = block_on(c.w.engine.change_core_grant(&c.w.slug, &change)).unwrap();
    assert_eq!(view.programs.len(), 2);
    assert_eq!(view.programs[1].path, None);
    let bad = crate::command::grant::CoreGrantChange {
        add_programs: vec!["/bin/sh".into()],
        remove_network: vec!["https://registry.npmjs.org".into()],
        ..Default::default()
    };
    assert!(block_on(c.w.engine.change_core_grant(&c.w.slug, &bad)).is_err());
    let view = block_on(c.w.engine.core_grant(&c.w.slug)).unwrap();
    assert_eq!(view.network, ["https://registry.npmjs.org"]);

    // A granted name found nowhere: not found, nothing runs.
    c.call("t1", json!({ "argv": ["nowhere"] }));
    c.w.provider.push_text("Hm.");
    c.w.send("Go.");
    assert_eq!(
        result_of(&c.w, "t1"),
        ("program not found: nowhere".into(), true)
    );
}

#[test]
fn the_panel_reads_a_saved_output_by_page() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push_exit(0, "a\nb\nc\n");
    c.call("t1", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Built.");
    c.w.send("Build.");
    let id = crate::command::output::OutputId::parse("out_1").unwrap();
    let page = block_on(c.w.engine.read_output(&c.w.conv, &id, Some(2), None)).unwrap();
    assert_eq!((page.total_lines, page.from, page.to), (3, 2, 3));
    assert_eq!(page.text, "b\nc");
    let missing = crate::command::output::OutputId::parse("out_9").unwrap();
    assert!(block_on(c.w.engine.read_output(&c.w.conv, &missing, None, None)).is_err());
}

#[test]
fn an_empty_output_read_from_a_huge_line_is_an_empty_page() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push_exit(0, "");
    c.call("t1", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Built.");
    c.w.send("Build.");
    let id = crate::command::output::OutputId::parse("out_1").unwrap();
    let page = block_on(c.w.engine.read_output(&c.w.conv, &id, Some(u64::MAX), None)).unwrap();
    assert_eq!((page.total_lines, page.to), (0, 0));
    assert_eq!(page.text, "");
}

#[test]
fn trim_log_reads_a_path_through_the_runner_with_the_workspace_folder() {
    let c = cmd_world();
    c.fake
        .put_file(c.folder.join("ci.log"), "compiling\nerror: it broke\ndone");
    c.w.provider
        .push_tool_call("l1", "papote__trim_log", json!({ "path": "ci.log" }));
    c.w.provider
        .push_tool_call("l2", "papote__trim_log", json!({ "path": "../x.log" }));
    c.w.provider.push_text("It broke.");
    c.w.send("Read the CI log.");
    // The fake refuses a path outside the root it is given: the engine gave the workspace's.
    let (text, is_error) = result_of(&c.w, "l1");
    assert!(!is_error, "{text}");
    assert!(text.contains("error: it broke"), "{text}");
    assert!(result_of(&c.w, "l2").1, "outside the folder");
}
