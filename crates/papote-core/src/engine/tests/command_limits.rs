//! The command tool's limits as workspace settings: validation, a run and a read honouring a
//! changed limit, and a read of an output retention removed.

use super::command::cmd_world;
use super::confirm_notify::result_of;
use crate::command::output::{OutputId, OutputStore};
use crate::conversation::{SettingsPatch, Workspace};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::not_found::NotFoundReason;
use crate::time::Timestamp;
use serde_json::json;
use std::time::Duration;

fn set(c: &super::command::Cmd, patch: SettingsPatch) -> Result<(), EngineError> {
    block_on(c.w.engine.set_settings(&c.w.slug, &patch)).map(|_| ())
}

fn lines(n: usize) -> String {
    (1..=n).map(|i| format!("line {i}\n")).collect()
}

#[test]
fn a_workspace_saved_before_the_limits_existed_loads_the_old_constants() {
    let old = json!({
        "slug": "dev", "name": "Dev",
        "settings": { "maxStepsPerTurn": 7, "maxCostPerTurn": 2.0 }
    });
    let s = serde_json::from_value::<Workspace>(old).unwrap().settings;
    assert_eq!(
        (s.command_timeout_seconds, s.command_max_output_kib),
        (120, 4_096)
    );
    assert_eq!(
        (s.command_result_lines, s.command_result_chars),
        (200, 30_000)
    );
    assert_eq!(
        (
            s.command_head_lines,
            s.command_read_lines,
            s.command_trim_lines
        ),
        (60, 400, 100)
    );
    assert_eq!(
        (s.command_outputs_keep_days, s.command_outputs_max_mib),
        (30, 200)
    );
    assert_eq!(
        serde_json::to_value(&s).unwrap()["commandOutputsMaxMib"],
        200
    );
}

#[test]
fn bad_limits_change_nothing() {
    let c = cmd_world();
    let before = block_on(
        c.w.engine
            .set_settings(&c.w.slug, &SettingsPatch::default()),
    )
    .unwrap();
    let bad = [
        SettingsPatch {
            command_timeout_seconds: Some(4),
            ..Default::default()
        },
        SettingsPatch {
            command_max_output_kib: Some(63),
            ..Default::default()
        },
        SettingsPatch {
            command_result_lines: Some(2_001),
            ..Default::default()
        },
        SettingsPatch {
            command_outputs_keep_days: Some(0),
            ..Default::default()
        },
        SettingsPatch {
            command_outputs_max_mib: Some(9),
            ..Default::default()
        },
        // A head with no tail: 60 (the default head) is not below 20 lines.
        SettingsPatch {
            command_result_lines: Some(20),
            ..Default::default()
        },
        // Valid beside an invalid one: all or none.
        SettingsPatch {
            command_read_lines: Some(50),
            command_trim_lines: Some(9),
            ..Default::default()
        },
    ];
    for patch in bad {
        let err = set(&c, patch.clone()).unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{patch:?}: {err:?}");
    }
    assert_eq!(
        block_on(
            c.w.engine
                .set_settings(&c.w.slug, &SettingsPatch::default())
        )
        .unwrap(),
        before
    );
    // The bounds themselves, and a head set with its lines, are allowed.
    set(
        &c,
        SettingsPatch {
            command_result_lines: Some(20),
            command_head_lines: Some(5),
            command_timeout_seconds: Some(3_600),
            command_outputs_max_mib: Some(102_400),
            ..Default::default()
        },
    )
    .unwrap();
}

#[test]
fn a_run_honours_the_workspace_limits() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    set(
        &c,
        SettingsPatch {
            command_timeout_seconds: Some(30),
            command_max_output_kib: Some(64),
            command_result_lines: Some(20),
            command_head_lines: Some(5),
            ..Default::default()
        },
    )
    .unwrap();
    c.fake.push_exit(0, &lines(100));
    c.call("t1", json!({ "argv": ["cargo", "build"], "raw": true }));
    c.w.provider.push_text("Built.");
    c.w.send("Build.");
    let request = &c.fake.requests()[0];
    assert_eq!(request.timeout, Duration::from_secs(30));
    assert_eq!(request.max_output, 64 * 1024);
    let (text, _) = result_of(&c.w, "t1");
    assert!(
        text.contains("line 5\n") && !text.contains("line 6\n"),
        "{text}"
    );
    assert!(
        text.contains("line 100") && !text.contains("line 80\n"),
        "{text}"
    );
    assert_eq!(c.fake.outputs()[0].text, lines(100), "the whole is saved");
}

#[test]
fn a_read_honours_the_workspace_read_lines() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    set(
        &c,
        SettingsPatch {
            command_read_lines: Some(20),
            ..Default::default()
        },
    )
    .unwrap();
    c.fake.push_exit(0, &lines(100));
    c.call("t1", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_tool_call(
        "t2",
        "papote__read_output",
        json!({ "output": "out_1", "from": 1, "to": 100 }),
    );
    c.w.provider.push_text("Read.");
    c.w.send("Build.");
    let (text, err) = result_of(&c.w, "t2");
    assert!(!err && text.contains("20: line 20"), "{text}");
    assert!(
        !text.contains("21: line 21") && text.contains("continue from line 21"),
        "{text}"
    );
}

#[test]
fn a_removed_output_says_retention_removed_it() {
    let c = cmd_world();
    c.grant(&["cargo"], &[]);
    c.fake.push_exit(0, "a\nb\n");
    c.call("t1", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Built.");
    c.w.send("Build.");
    c.fake.push_exit(0, "c\n");
    c.call("t1b", json!({ "argv": ["cargo", "build"] }));
    c.w.provider.push_text("Built again.");
    c.w.send("Build again.");
    let removed = block_on(c.fake.prune_outputs(&c.w.slug, Timestamp(0), 0)).unwrap();
    assert_eq!(removed, 1, "the newest output stays, even past the bound");

    c.w.provider.push_tool_call(
        "t2",
        "papote__read_output",
        json!({ "output": "out_1", "from": 1, "to": 2 }),
    );
    c.w.provider.push_text("Gone.");
    c.w.send("Read it again.");
    let (text, err) = result_of(&c.w, "t2");
    assert!(err && text.contains("removed by retention"), "{text}");

    let id = OutputId::parse("out_1").unwrap();
    let e = block_on(c.w.engine.read_output(&c.w.conv, &id, None, None)).unwrap_err();
    assert!(
        matches!(
            &e,
            EngineError::NotFound {
                reason: NotFoundReason::OutputRemoved,
                ..
            }
        ),
        "{e:?}"
    );
    assert!(e.to_string().contains("removed by retention"), "{e}");
}

/// Outputs whose pruning fails for one workspace and is recorded for the others.
struct FailingFor {
    inner: std::sync::Arc<crate::command::fake::FakeCommands>,
    failing: crate::ids::WorkspaceSlug,
    pruned: std::sync::Mutex<Vec<crate::ids::WorkspaceSlug>>,
}

#[async_trait::async_trait]
impl OutputStore for FailingFor {
    async fn save_output(
        &self,
        output: crate::command::output::NewOutput,
    ) -> Result<OutputId, crate::store::StoreError> {
        self.inner.save_output(output).await
    }
    async fn output(
        &self,
        conversation: &crate::ids::ConversationId,
        id: &OutputId,
    ) -> Result<Option<crate::command::output::SavedOutput>, crate::store::StoreError> {
        self.inner.output(conversation, id).await
    }
    async fn prune_outputs(
        &self,
        workspace: &crate::ids::WorkspaceSlug,
        _before: Timestamp,
        _max_bytes: u64,
    ) -> Result<u64, crate::store::StoreError> {
        if workspace == &self.failing {
            return Err(crate::store::StoreError::Backend("prune: failing".into()));
        }
        self.pruned.lock().unwrap().push(workspace.clone());
        Ok(1)
    }
}

#[test]
fn a_workspace_that_cannot_be_pruned_does_not_stop_the_others() {
    use crate::store::Store;
    let c = cmd_world();
    block_on(c.w.engine.create_workspace("Other", None)).unwrap();
    let slugs: Vec<_> = block_on(c.w.store.workspaces())
        .unwrap()
        .into_iter()
        .map(|w| w.slug)
        .collect();
    assert_eq!(slugs.len(), 2);
    let outputs = std::sync::Arc::new(FailingFor {
        inner: c.fake.clone(),
        failing: slugs[0].clone(),
        pruned: Default::default(),
    });
    let mut ports = c.fake.ports();
    ports.outputs = outputs.clone();
    let engine = c.w.restarted().with_commands(ports);
    assert_eq!(block_on(engine.prune_all_outputs()), Ok(1));
    assert_eq!(*outputs.pruned.lock().unwrap(), vec![slugs[1].clone()]);
}
