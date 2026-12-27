//! The saved output of `papote.run_trimmed` and its companions over the fake command ports:
//! compaction with and without `rtk`, a Vitest run summed up by the core, no pass for a command
//! that failed, colour codes, what stops a program, and reading an output back. What the level
//! answers: `command`.

use super::World;
use super::command::cmd_world;
use super::confirm_notify::result_of;
use crate::command::fake::RunScript;
use crate::command::runner::{CommandError, CommandFinished, CompactError};
use crate::command::vitest_tests::{failing_run, passing_run};
use crate::fakes::block_on;
use crate::message::{Block, Role};
use serde_json::{Value, json};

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
    c.on_path(&["cargo"]);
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
    c.on_path(&["cargo"]);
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
fn a_vitest_run_is_summed_up_however_it_was_started() {
    let c = cmd_world();
    c.on_path(&["npm", "pnpm", "node", "vitest"]);
    c.fake.set_rtk(Ok("PASS (5) FAIL (5)\n".into()));
    let raw = failing_run();
    let started = [
        json!(["npm", "test"]),
        json!(["pnpm", "test"]),
        json!(["node", "node_modules/vitest/vitest.mjs", "run"]),
        json!(["vitest", "run"]),
    ];
    for (i, argv) in started.iter().enumerate() {
        c.fake.push_exit(1, &raw);
        c.call(&format!("t{i}"), json!({ "argv": argv }));
    }
    c.w.provider.push_tool_call(
        "r1",
        "papote__read_output",
        json!({ "output": "out_2", "from": 30, "to": 31 }),
    );
    c.w.provider
        .push_tool_call("l1", "papote__trim_log", json!({ "output": "out_3" }));
    c.w.provider.push_text("Five tests fail.");
    c.w.send("Test it.");
    for i in 0..started.len() {
        let (text, is_error) = result_of(&c.w, &format!("t{i}"));
        let start = format!(
            "[compacted: 49 → 16 lines, 33 left out · exit code 1 · output out_{}]\n\
             Vitest v5.1.2: 1 of 2 test files failed · 5 of 10 tests failed · 227ms\n\
             2 distinct errors, most shared first:\n1. 4 tests: AssertionError: expected",
            i + 1
        );
        assert!(!is_error && text.starts_with(&start), "{text}");
        let reader = format!("(papote.read_output out_{})", i + 1);
        assert!(text.contains(&reader) && !text.contains('\u{1b}'), "{text}");
        assert_eq!(c.fake.outputs()[i].text, raw, "saved as it was printed");
    }
    assert!(c.fake.compacted().is_empty(), "rtk's filter is not asked");
    // The line the digest names, read back without its colour codes.
    assert_eq!(
        result_of(&c.w, "r1").0,
        "30:  FAIL  src/cart.test.ts > cart > shared 1\n\
         31:  FAIL  src/cart.test.ts > cart > shared 2"
    );
    let (log, _) = result_of(&c.w, "l1");
    assert!(
        log.starts_with("Vitest's failures, of 49 lines\nVitest v5.1.2: 1 of 2 test files")
            && log.contains("(papote.read_output out_3)"),
        "{log}"
    );
}

#[test]
fn a_command_that_failed_is_never_shown_as_a_pass() {
    let c = cmd_world();
    c.on_path(&["npm", "cargo"]);
    // Vitest passed and the command failed (a coverage threshold, a later step): not compacted.
    let threshold = "ERROR: Coverage for lines (25%) does not meet global threshold (80%)";
    let raw = format!("{}\n{threshold}\n", passing_run());
    c.fake.push_exit(1, &raw);
    c.call("t1", json!({ "argv": ["npm", "test"] }));
    c.fake.push_exit(0, &passing_run());
    c.call("t2", json!({ "argv": ["npm", "test"] }));
    // rtk reads a run that crashed as a pass.
    c.fake.set_rtk(Ok("PASS (61) FAIL (0)\n".into()));
    c.fake
        .push_exit(101, "running 61 tests\nprocess didn't exit successfully\n");
    c.call("t3", json!({ "argv": ["cargo", "test"] }));
    // A crash before any test is no Vitest run: as before.
    c.fake
        .push_exit(1, "⎯⎯ Startup Error ⎯⎯\nError: no config\n");
    c.call("t4", json!({ "argv": ["npm", "test"] }));
    c.w.provider.push_text("It failed.");
    c.w.send("Test it.");

    let (text, _) = result_of(&c.w, "t1");
    assert!(
        text.starts_with(
            "[not compacted: Vitest's summary names no failure: what failed is elsewhere · exit \
             code 1 · 30 lines · output out_1]\n\n> shop@1.0.0 test\n> vitest --run\n"
        ),
        "{text}"
    );
    assert!(
        text.ends_with(threshold) && !text.contains('\u{1b}'),
        "{text}"
    );
    assert_eq!(c.fake.outputs()[0].text, raw);
    assert_eq!(
        result_of(&c.w, "t2").0,
        "[compacted: 28 → 7 lines, 21 left out · exit code 0 · output out_2]\n\
         > shop@1.0.0 test\n> vitest --run\n\
         Vitest v5.1.2: 2 test files passed · 9 tests passed, 1 skipped · 227ms\n \
         % Coverage report from v8\n\
         File | % Stmts | % Branch | % Funcs | % Lines | Uncovered Line #s\n\
         All files | 25 | 0 | 50 | 50 |\n[… 2 coverage rows left out]"
    );
    assert_eq!(
        result_of(&c.w, "t3").0,
        "[not compacted: rtk's text names no failure for \"cargo\" · exit code 101 · 2 lines · \
         output out_3]\nrunning 61 tests\nprocess didn't exit successfully"
    );
    assert!(
        result_of(&c.w, "t4")
            .0
            .starts_with("[not compacted: no rtk filter for \"npm\" · exit code 1 · 2 lines"),
    );
}

#[test]
fn colour_codes_never_reach_the_model_and_stay_in_the_saved_output() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
    let raw = "\u{1b}[1m\u{1b}[32m   Compiling\u{1b}[0m shop v1\n\u{1b}[31merror\u{1b}[0m: no\n";
    c.fake.set_rtk(Ok("\u{1b}[31merror\u{1b}[0m: no\n".into()));
    c.fake.push_exit(1, raw);
    c.fake.push_exit(1, raw);
    c.fake.push(RunScript::Ends(Ok(CommandFinished {
        exit_code: None,
        timed_out: true,
        stdout: raw.into(),
        ..Default::default()
    })));
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.call("t2", json!({ "argv": ["cargo", "test"], "raw": true }));
    c.call(
        "t3",
        json!({ "argv": ["cargo", "test"], "timeoutSeconds": 5 }),
    );
    c.w.provider.push_tool_call(
        "r1",
        "papote__read_output",
        json!({ "output": "out_2", "from": 1, "to": 2 }),
    );
    c.w.provider
        .push_tool_call("l1", "papote__trim_log", json!({ "output": "out_2" }));
    c.w.provider.push_text("It does not compile.");
    c.w.send("Test it.");
    assert_eq!(
        result_of(&c.w, "t1").0,
        "[compacted: 2 → 1 lines, 1 left out · exit code 1 · output out_1]\nerror: no"
    );
    assert_eq!(
        result_of(&c.w, "t2").0,
        "[not compacted: raw output asked · exit code 1 · 2 lines · output out_2]\n   \
         Compiling shop v1\nerror: no"
    );
    let (timed_out, _) = result_of(&c.w, "t3");
    assert!(
        timed_out.starts_with("[timed out after 5 s")
            && timed_out.ends_with("]\n   Compiling shop v1\nerror: no\n"),
        "{timed_out}"
    );
    assert_eq!(
        result_of(&c.w, "r1").0,
        "1:    Compiling shop v1\n2: error: no"
    );
    assert_eq!(
        result_of(&c.w, "l1").0,
        "1 failure line of 2 lines\n2: error: no"
    );
    // The saved output, and what the panel reads of it, are what the program printed.
    assert!(c.fake.outputs().iter().all(|o| o.text == raw));
    let id = crate::command::output::OutputId::parse("out_2").unwrap();
    let page = block_on(c.w.engine.read_output(&c.w.conv, &id, None, None)).unwrap();
    assert_eq!(page.text, raw.trim_end());
}

#[test]
fn what_stops_a_program_running_is_an_error() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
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
fn the_panel_reads_a_saved_output_by_page() {
    let c = cmd_world();
    c.on_path(&["cargo"]);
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
    c.on_path(&["cargo"]);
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
