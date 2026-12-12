//! `slot.call`: who may call, which contributors, the three kinds, and the checks of what
//! comes back, with a fake caller.

use super::*;
use crate::fakes::block_on;
use crate::plugin::manifest::parse;
use crate::plugin::slot_plan::Contributor;
use std::collections::BTreeMap;
use std::sync::Mutex;

const BACKEND: &str = r#"{ "kind": "wasm", "component": "b.wasm" }"#;

fn manifest(id: &str, extra: Value) -> Manifest {
    let mut m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1,
        "backend": serde_json::from_str::<Value>(BACKEND).unwrap_or_default() });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    match parse(&m.to_string()) {
        Ok(m) => m,
        Err(e) => panic!("{id}: {e}"),
    }
}

fn files() -> Manifest {
    manifest(
        "files",
        json!({ "offer": {
            "editor.diagnostics": { "kind": "many", "accepts": "data",
                "context": { "path": "string" } },
            "editor.formatter": { "kind": "one", "accepts": "data",
                "context": { "path": "string", "language": "string" }, "by": "language" },
            "save.transform": { "kind": "chain", "accepts": "data",
                "context": { "path": "string", "text": "string" } },
            "editor.popover": { "kind": "many", "accepts": "view" },
            "tree-row": { "kind": "menu" }
        } }),
    )
}

fn contributing(id: &str, slot: &str, entries: Value) -> Manifest {
    manifest(id, json!({ "contribute": { slot: entries } }))
}

/// Answers each plugin by a script; records every call.
#[derive(Default)]
struct Calls {
    answers: BTreeMap<String, Result<Value, PluginError>>,
    made: Mutex<Vec<(String, String, Value)>>,
}

impl Calls {
    fn answering(list: Vec<(&str, Result<Value, PluginError>)>) -> Self {
        Self {
            answers: list.into_iter().map(|(p, a)| (p.to_owned(), a)).collect(),
            made: Mutex::default(),
        }
    }

    fn made(&self) -> Vec<(String, String, Value)> {
        self.made.lock().map(|m| m.clone()).unwrap_or_default()
    }
}

#[async_trait]
impl SlotCaller for Calls {
    async fn call(
        &self,
        plugin: &PluginId,
        handler: &str,
        params: Value,
    ) -> Result<Value, PluginError> {
        if let Ok(mut made) = self.made.lock() {
            made.push((plugin.to_string(), handler.to_owned(), params.clone()));
        }
        match self.answers.get(plugin.as_str()) {
            // A chain contributor that appends its id to the text it got.
            Some(Ok(Value::String(tag))) if tag == "append" => {
                let mut args = params["args"].clone();
                let text = args["text"].as_str().unwrap_or_default().to_owned();
                args["text"] = json!(format!("{text}+{plugin}"));
                Ok(args)
            }
            Some(answer) => answer.clone(),
            None => Err(PluginError::Unavailable(format!("{plugin} has no script"))),
        }
    }
}

fn no_path(_: &str) -> bool {
    false
}

async fn call(
    owner: &Manifest,
    params: Value,
    plugins: &[Manifest],
    calls: &Calls,
) -> Result<SlotCallAnswer, SlotCallRefusal> {
    let ws = WorkspaceSlug::parse("dev").map_err(|e| SlotCallRefusal::Invalid(e.to_string()))?;
    let settings = Map::new();
    let added: Vec<Contributor<'_>> = std::iter::once(owner)
        .chain(plugins)
        .map(|m| Contributor {
            manifest: m,
            settings: &settings,
            workspace_has: &no_path,
        })
        .collect();
    answer(&ws, owner, params, &added, calls).await
}

fn plugins(answer: &SlotCallAnswer) -> Vec<String> {
    answer
        .results
        .iter()
        .map(|r| r.plugin.to_string())
        .collect()
}

#[test]
fn only_the_owner_calls_a_data_slot_it_offers() {
    block_on(async {
        let calls = Calls::default();
        let other = manifest("eslint", json!({}));
        let not_owner = call(
            &other,
            json!({ "slot": "files.editor.diagnostics", "args": { "path": "a.ts" } }),
            &[files()],
            &calls,
        )
        .await;
        assert!(
            matches!(&not_owner, Err(SlotCallRefusal::NotOwner { .. })),
            "{not_owner:?}"
        );
        assert_eq!(not_owner.err().map(|e| e.code()), Some(-32001));
        // A prefix is not ownership: `filesx.` is not `files.`.
        let prefix = call(
            &files(),
            json!({ "slot": "filesx.editor.diagnostics" }),
            &[],
            &calls,
        )
        .await;
        assert!(matches!(prefix, Err(SlotCallRefusal::NotOwner { .. })));
        let unknown = call(&files(), json!({ "slot": "files.nope" }), &[], &calls).await;
        assert!(matches!(unknown, Err(SlotCallRefusal::NotOffered(_))));
        for slot in ["files.editor.popover", "files.tree-row"] {
            let r = call(&files(), json!({ "slot": slot }), &[], &calls).await;
            assert!(matches!(r, Err(SlotCallRefusal::NotData(_))), "{slot}");
        }
        let lacks = call(
            &files(),
            json!({ "slot": "files.editor.diagnostics", "args": {} }),
            &[],
            &calls,
        )
        .await;
        assert!(
            matches!(&lacks, Err(SlotCallRefusal::Invalid(m)) if m.contains("\"path\"")),
            "{lacks:?}"
        );
        let typo = call(
            &files(),
            json!({ "slot": "files.editor.diagnostics", "arg": {} }),
            &[],
            &calls,
        )
        .await;
        assert!(matches!(typo, Err(SlotCallRefusal::Invalid(_))));
        let huge = "x".repeat(MAX_ARGS_BYTES);
        let big = call(
            &files(),
            json!({ "slot": "files.editor.diagnostics", "args": { "path": "a", "text": huge } }),
            &[],
            &calls,
        )
        .await;
        assert!(matches!(&big, Err(SlotCallRefusal::Invalid(m)) if m.contains("bytes")));
        assert!(calls.made().is_empty());
    });
}

#[test]
fn many_calls_every_contributor_in_priority_order_and_keeps_the_others_on_a_failure() {
    block_on(async {
        let slot = "files.editor.diagnostics";
        let low = contributing("spell", slot, json!([{ "handler": "check" }]));
        let high = contributing(
            "rust",
            slot,
            json!([{ "handler": "diagnose", "priority": 50 }]),
        );
        let broken = contributing("lint", slot, json!([{ "handler": "lint", "priority": 10 }]));
        let no_handler = contributing("view", slot, json!([{ "view": "v.js" }]));
        let calls = Calls::answering(vec![
            ("spell", Ok(json!({ "items": [] }))),
            ("rust", Ok(json!({ "items": [{ "line": 1 }], "rev": 43 }))),
            ("lint", Err(PluginError::Timeout("lint".into()))),
        ]);
        let params = json!({ "slot": slot, "args": { "path": "src/a.rs", "rev": 43 } });
        let a = call(&files(), params, &[low, high, broken, no_handler], &calls).await;
        let a = a.unwrap_or_default();
        assert_eq!(plugins(&a), ["rust", "spell"]);
        assert_eq!(a.results[0].result["rev"], 43);
        assert_eq!(a.results[0].contribution, "diagnose");
        assert_eq!(a.results[0].priority, 50);
        let errors: Vec<(&str, i32)> = a
            .errors
            .iter()
            .map(|e| (e.plugin.as_str(), e.code))
            .collect();
        assert_eq!(errors, [("view", -32602), ("lint", -32005)]);
        assert!(a.steps.is_empty() && a.result.is_none());
        // What a contributor sees: workspace, slot and the owner's args, no caller beyond them.
        let made = calls.made();
        let rust = made.iter().find(|c| c.0 == "rust").map(|c| c.2.clone());
        assert_eq!(
            rust,
            Some(json!({ "workspace": "dev", "slot": slot,
            "args": { "path": "src/a.rs", "rev": 43 } }))
        );
    });
}

#[test]
fn live_calls_only_the_contributions_that_asked_and_never_the_owner_itself() {
    block_on(async {
        let slot = "files.editor.diagnostics";
        let live = contributing(
            "rust",
            slot,
            json!([{ "handler": "diagnose", "live": true }]),
        );
        let saved = contributing("spell", slot, json!([{ "handler": "check" }]));
        let mut own = files();
        own.contribute
            .other
            .insert(slot.into(), vec![json!({ "handler": "self" })]);
        let calls = Calls::answering(vec![("rust", Ok(json!([]))), ("spell", Ok(json!([])))]);
        let params = json!({ "slot": slot, "args": { "path": "a.rs" }, "live": true });
        let a = call(&own, params, &[live.clone(), saved.clone()], &calls).await;
        assert_eq!(plugins(&a.unwrap_or_default()), ["rust"]);
        let params = json!({ "slot": slot, "args": { "path": "a.rs" } });
        let a = call(&own, params, &[live, saved], &calls).await;
        assert_eq!(plugins(&a.unwrap_or_default()), ["rust", "spell"]);
        assert!(calls.made().iter().all(|c| c.0 != "files"));
    });
}

#[test]
fn one_calls_the_first_contributor_serving_the_by_value() {
    block_on(async {
        let slot = "files.editor.formatter";
        let rustfmt = contributing(
            "rustfmt",
            slot,
            json!([{ "handler": "format", "for": { "language": ["rust"] } }]),
        );
        let prettier = contributing(
            "prettier",
            slot,
            json!([{ "handler": "format", "for": { "language": ["typescript"] }, "priority": 9 }]),
        );
        let any = contributing("any", slot, json!([{ "handler": "format" }]));
        let calls = Calls::answering(vec![
            ("rustfmt", Ok(json!({ "text": "fn" }))),
            ("prettier", Ok(json!({ "text": "ts" }))),
            ("any", Ok(json!({ "text": "?" }))),
        ]);
        let ask =
            |language: &str| json!({ "slot": slot, "args": { "path": "a", "language": language } });
        let all = [rustfmt, prettier, any];
        let rust = call(&files(), ask("rust"), &all, &calls)
            .await
            .unwrap_or_default();
        assert_eq!(plugins(&rust), ["rustfmt"]);
        let ts = call(&files(), ask("typescript"), &all, &calls)
            .await
            .unwrap_or_default();
        assert_eq!(plugins(&ts), ["prettier"]);
        let toml = call(&files(), ask("toml"), &all, &calls)
            .await
            .unwrap_or_default();
        assert_eq!(plugins(&toml), ["any"]);
        let none = call(&files(), ask("toml"), &all[..2], &calls)
            .await
            .unwrap_or_default();
        assert!(none.results.is_empty() && none.errors.is_empty());
    });
}

#[test]
fn a_chain_runs_in_declared_order_and_stops_at_the_first_failure() {
    block_on(async {
        let slot = "files.save.transform";
        // Priority alone would run prettier first; its `after` puts it behind eslint.
        let prettier = contributing(
            "prettier",
            slot,
            json!([{ "handler": "format", "priority": 90, "after": ["eslint"] }]),
        );
        let eslint = contributing(
            "eslint",
            slot,
            json!([{ "handler": "fix", "priority": 10 }]),
        );
        let editorconfig = contributing(
            "editorconfig",
            slot,
            json!([{ "handler": "apply", "priority": 50, "before": ["eslint"] }]),
        );
        let append = || Ok(json!("append"));
        let calls = Calls::answering(vec![
            ("prettier", append()),
            ("eslint", append()),
            ("editorconfig", append()),
        ]);
        let params = json!({ "slot": slot, "args": { "path": "a.ts", "text": "x" } });
        let all = [prettier.clone(), eslint.clone(), editorconfig];
        let a = call(&files(), params.clone(), &all, &calls)
            .await
            .unwrap_or_default();
        let steps: Vec<&str> = a.steps.iter().map(|s| s.plugin.as_str()).collect();
        assert_eq!(steps, ["editorconfig", "eslint", "prettier"]);
        assert_eq!(
            a.result.as_ref().map(|r| r["text"].clone()),
            Some(json!("x+editorconfig+eslint+prettier"))
        );
        assert!(a.results.is_empty() && a.errors.is_empty());

        // eslint answers something that is not the slot's shape: the chain stops there, the
        // last good text is kept, and prettier never runs.
        let calls = Calls::answering(vec![
            ("eslint", Ok(json!({ "path": "a.ts" }))),
            ("prettier", append()),
        ]);
        let a = call(
            &files(),
            params.clone(),
            &[prettier.clone(), eslint.clone()],
            &calls,
        )
        .await
        .unwrap_or_default();
        assert!(a.steps.is_empty());
        assert_eq!(a.result, Some(json!({ "path": "a.ts", "text": "x" })));
        assert_eq!(a.errors.len(), 1);
        assert!(a.errors[0].message.contains("\"text\""), "{:?}", a.errors);
        assert_eq!(calls.made().len(), 1);

        let calls = Calls::answering(vec![
            (
                "eslint",
                Err(PluginError::Remote {
                    code: 7,
                    message: "parse error".into(),
                    data: None,
                }),
            ),
            ("prettier", append()),
        ]);
        let a = call(&files(), params, &[prettier, eslint], &calls)
            .await
            .unwrap_or_default();
        assert_eq!(
            (a.errors[0].plugin.as_str(), a.errors[0].code),
            ("eslint", 7)
        );
    });
}

#[test]
fn a_cycle_keeps_the_priority_order() {
    block_on(async {
        let slot = "files.save.transform";
        let a = contributing(
            "a",
            slot,
            json!([{ "handler": "x", "priority": 2, "after": ["b"] }]),
        );
        let b = contributing(
            "b",
            slot,
            json!([{ "handler": "x", "priority": 1, "after": ["a"] }]),
        );
        let calls = Calls::answering(vec![("a", Ok(json!("append"))), ("b", Ok(json!("append")))]);
        let params = json!({ "slot": slot, "args": { "path": "p", "text": "" } });
        let r = call(&files(), params, &[b, a], &calls)
            .await
            .unwrap_or_default();
        let steps: Vec<&str> = r.steps.iter().map(|s| s.plugin.as_str()).collect();
        assert_eq!(steps, ["a", "b"]);
    });
}

#[test]
fn when_is_judged_on_settings_and_paths_and_a_file_fact_is_refused() {
    block_on(async {
        let slot = "files.editor.diagnostics";
        let gated = manifest(
            "rust",
            json!({
                "settings": { "live": { "type": "boolean", "default": true } },
                "contribute": { slot: [
                    { "handler": "on", "when": { "setting": { "live": true } } },
                    { "handler": "cargo", "when": { "workspaceHas": ["Cargo.toml"] } },
                    { "handler": "file", "when": { "file": "*.rs" } }
                ] }
            }),
        );
        let calls = Calls::answering(vec![("rust", Ok(json!([])))]);
        let ws = WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}"));
        let owner = files();
        let on = Map::from_iter([("live".to_owned(), json!(true))]);
        let off = Map::from_iter([("live".to_owned(), json!(false))]);
        let has_cargo = |p: &str| p == "Cargo.toml";
        for (settings, has, expect) in [
            (
                &on,
                &has_cargo as &(dyn Fn(&str) -> bool + Sync),
                vec!["on", "cargo"],
            ),
            (&off, &no_path, vec![]),
        ] {
            let added = [
                Contributor {
                    manifest: &owner,
                    settings: &Map::new(),
                    workspace_has: &no_path,
                },
                Contributor {
                    manifest: &gated,
                    settings,
                    workspace_has: has,
                },
            ];
            let params = json!({ "slot": slot, "args": { "path": "a.rs" } });
            let a = answer(&ws, &owner, params, &added, &calls)
                .await
                .unwrap_or_default();
            let called: Vec<&str> = a.results.iter().map(|r| r.contribution.as_str()).collect();
            assert_eq!(called, expect);
            assert_eq!(a.errors.len(), 1);
            assert!(a.errors[0].message.contains("when.file"), "{:?}", a.errors);
        }
    });
}

#[test]
fn a_result_too_large_is_an_error_of_its_contributor() {
    block_on(async {
        let slot = "files.editor.diagnostics";
        let big = contributing("big", slot, json!([{ "handler": "h" }]));
        let small = contributing("small", slot, json!([{ "handler": "h" }]));
        let calls = Calls::answering(vec![
            ("big", Ok(json!("x".repeat(MAX_RESULT_BYTES)))),
            ("small", Ok(json!([]))),
        ]);
        let params = json!({ "slot": slot, "args": { "path": "a" } });
        let a = call(&files(), params, &[big, small], &calls)
            .await
            .unwrap_or_default();
        assert_eq!(plugins(&a), ["small"]);
        assert!(a.errors[0].message.contains("bytes"));
    });
}

/// Results past the answer's total are refused, but only those: a refused result does not
/// count toward the total, so a small one after it is still kept.
#[test]
fn a_result_past_the_answers_total_fails_alone() {
    block_on(async {
        let slot = "files.editor.diagnostics";
        let near_max = json!("x".repeat(MAX_RESULT_BYTES - 100));
        let ids = ["a", "b", "c", "d", "e"];
        let added: Vec<Manifest> = ids
            .iter()
            .map(|id| contributing(id, slot, json!([{ "handler": "h" }])))
            .collect();
        let answers = ids.iter().map(|id| match *id {
            "e" => (*id, Ok(json!([]))),
            _ => (*id, Ok(near_max.clone())),
        });
        let calls = Calls::answering(answers.collect());
        let params = json!({ "slot": slot, "args": { "path": "a" } });
        let a = call(&files(), params, &added, &calls)
            .await
            .unwrap_or_default();
        assert_eq!(plugins(&a), ["a", "b", "c", "e"]);
        assert_eq!(a.errors.len(), 1, "{:?}", a.errors);
    });
}
