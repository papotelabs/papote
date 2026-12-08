use super::*;
use crate::history::Proc;
use papote_plugin_sdk::Server;

const T0: u64 = 1_800_000_000;

fn served() -> (Server<Monitor>, Arc<Shared>) {
    let shared = Arc::new(Shared::default());
    {
        let mut st = shared.lock();
        st.snapshot = Snapshot {
            at: T0,
            procs: vec![Proc {
                pid: 10,
                parent: None,
                depth: 0,
                name: "papote-server.exe".into(),
                exe: None,
                cmd: vec!["papote-server".into(), "--data-dir".into(), "D".into()],
                start: 1,
                kind: Kind::Server,
                cpu: 2.0,
                rss: 1000,
                owner: None,
                folder: None,
            }],
        };
        let snap = st.snapshot.clone();
        st.history.record(&snap, |_| true, 86_400);
    }
    let server = Server::new(Monitor {
        shared: Arc::clone(&shared),
    });
    (server, shared)
}

fn call(server: &mut Server<Monitor>, method: &str, params: Value) -> Value {
    let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    serde_json::from_str(&server.handle(&msg.to_string()).unwrap()).unwrap()
}

#[test]
fn it_lends_two_tools_disk_and_processes() {
    let (mut s, _) = served();
    let v = call(&mut s, "tools/list", json!({}));
    let names: Vec<&str> = v["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["disk", "processes"]);
}

#[test]
fn the_tool_answers_json_text_without_command_lines() {
    let (mut s, shared) = served();
    let v = call(
        &mut s,
        "tools/call",
        json!({ "name": "processes", "arguments": { "range": "10m" } }),
    );
    let text = v["result"]["content"][0]["text"].as_str().unwrap();
    let answer: Value = serde_json::from_str(text).unwrap();
    assert_eq!(answer["processes"][0]["pid"], 10);
    assert_eq!(answer["range"], "10m");
    assert!(!text.contains("--data-dir"));
    assert!(
        shared.lock().watched_until.is_none(),
        "an agent's call is not a view"
    );
}

#[test]
fn a_bad_tool_argument_is_a_tool_error() {
    let (mut s, _) = served();
    let v = call(
        &mut s,
        "tools/call",
        json!({ "name": "processes", "arguments": { "kind": "gpu" } }),
    );
    assert_eq!(v["result"]["isError"], true);
    let v = call(
        &mut s,
        "tools/call",
        json!({ "name": "processes", "arguments": { "top": 0 } }),
    );
    assert_eq!(v["result"]["isError"], true);
}

#[test]
fn the_view_s_handlers_mark_it_watched_and_show_command_lines() {
    let (mut s, shared) = served();
    let v = call(&mut s, "processes", json!({}));
    assert_eq!(v["result"]["processes"][0]["command"][1], "--data-dir");
    assert!(shared.lock().watched(Instant::now()));
}

#[test]
fn watch_false_leaves_the_sampler_unmarked_on_both_handlers() {
    let (mut s, shared) = served();
    let v = call(&mut s, "processes", json!({ "watch": false }));
    assert_eq!(v["result"]["processes"][0]["pid"], 10);
    let v = call(&mut s, "history", json!({ "watch": false, "range": "10m" }));
    assert_eq!(v["result"]["kinds"]["server"][0][2], 1000);
    assert!(shared.lock().watched_until.is_none());
    call(&mut s, "history", json!({ "watch": true }));
    assert!(shared.lock().watched(Instant::now()));
}

#[test]
fn a_watch_that_is_not_a_boolean_is_refused() {
    let (mut s, shared) = served();
    for method in ["processes", "history"] {
        let v = call(&mut s, method, json!({ "watch": "no" }));
        assert_eq!(v["error"]["code"], -32602);
    }
    assert!(shared.lock().watched_until.is_none());
    let v = call(
        &mut s,
        "tools/call",
        json!({ "name": "processes", "arguments": { "watch": false } }),
    );
    assert_eq!(v["result"]["isError"], true, "the tool takes no watch");
}

fn an_other() -> Other {
    Other {
        pid: 99,
        parent: None,
        name: "chrome.exe".into(),
        exe: None,
        start: 5,
        cpu: 1.0,
        rss: 42,
    }
}

#[test]
fn without_all_the_answer_has_no_others() {
    let (mut s, shared) = served();
    shared.lock().others = vec![an_other()];
    let v = call(&mut s, "processes", json!({}));
    assert!(v["result"].get("others").is_none());
    assert!(v["result"].get("othersTotal").is_none());
    let v = call(&mut s, "processes", json!({ "all": false }));
    assert!(v["result"].get("others").is_none());
    assert!(shared.lock().all_until.is_none());
}

#[test]
fn all_true_adds_others_and_opens_a_thirty_second_window_even_with_watch_false() {
    let (mut s, shared) = served();
    shared.lock().others = vec![an_other()];
    let v = call(&mut s, "processes", json!({ "all": true, "watch": false }));
    assert_eq!(v["result"]["others"][0]["pid"], 99);
    assert_eq!(v["result"]["othersTotal"]["rssBytes"], 42);
    let st = shared.lock();
    let now = Instant::now();
    assert!(st.all_mode(now));
    assert!(!st.all_mode(now + WATCHED_FOR + Duration::from_secs(1)));
    assert!(st.watched_until.is_none(), "watch: false still holds");
}

#[test]
fn all_mode_reads_the_others_every_nine_seconds_not_at_every_sample() {
    let mut st = State::default();
    let t = Instant::now();
    assert!(!st.others_due(t), "not in all mode");
    st.all_until = Some(t + WATCHED_FOR);
    assert!(st.others_due(t));
    st.keep_others(vec![an_other()], true, t);
    assert!(
        !st.others_due(t + Duration::from_secs(2)),
        "the next sample"
    );
    st.keep_others(Vec::new(), false, t + Duration::from_secs(2));
    assert_eq!(st.others.len(), 1, "kept between reads");
    assert!(st.others_due(t + OTHERS_EVERY));
    // Out of all mode, they are forgotten.
    st.keep_others(Vec::new(), false, t + WATCHED_FOR);
    assert!(st.others.is_empty());
    assert!(st.others_at.is_none());
}

#[test]
fn the_all_window_is_thirty_seconds_from_the_call() {
    let mut st = State::default();
    let t = Instant::now();
    assert!(!st.all_mode(t));
    st.all_until = Some(t + WATCHED_FOR);
    assert!(st.all_mode(t + Duration::from_secs(29)));
    assert!(!st.all_mode(t + Duration::from_secs(30)));
    assert_eq!(WATCHED_FOR, Duration::from_secs(30));
}

#[test]
fn a_bad_all_is_refused_and_the_tool_takes_none() {
    let (mut s, shared) = served();
    let v = call(&mut s, "processes", json!({ "all": "yes" }));
    assert_eq!(v["error"]["code"], -32602);
    assert!(shared.lock().all_until.is_none());
    let v = call(
        &mut s,
        "tools/call",
        json!({ "name": "processes", "arguments": { "all": true } }),
    );
    assert_eq!(v["result"]["isError"], true);
}

#[test]
fn history_by_kind_by_process_and_its_errors() {
    let (mut s, _) = served();
    let v = call(&mut s, "history", json!({ "range": "1h" }));
    assert_eq!(v["result"]["kinds"]["server"][0][2], 1000);
    let v = call(&mut s, "history", json!({ "pid": 10 }));
    assert_eq!(v["result"]["process"]["kind"], "server");
    let v = call(&mut s, "history", json!({ "pid": 11 }));
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no history")
    );
    let v = call(&mut s, "history", json!({ "range": "7d" }));
    assert_eq!(v["error"]["code"], -32602);
}

#[test]
fn clear_history_and_settings() {
    let (mut s, shared) = served();
    call(&mut s, "clearHistory", json!({}));
    assert!(shared.lock().history.total().is_empty());
    let note = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed",
        "params": { "changed": { "sampleSeconds": 5 }, "settings": { "sampleSeconds": 5, "kinds": ["agent"] } } });
    assert!(s.handle(&note.to_string()).is_none());
    let st = shared.lock();
    assert_eq!(st.config.sample_seconds, 5);
    assert!(!st.config.counts(Kind::Lsp));
}

#[test]
fn disk_before_and_after_a_measurement() {
    let (mut s, shared) = served();
    let v = call(&mut s, "disk", json!({}));
    assert_eq!(v["result"]["measuring"], true);
    let tmp = tempfile::tempdir().unwrap();
    let m = crate::disk::measure(&crate::disk::tests::layout(tmp.path()), T0);
    shared.lock().disk.record(m);
    let v = call(&mut s, "disk", json!({ "category": "logs", "largest": 3 }));
    assert_eq!(v["result"]["categories"][0]["key"], "logs");
    let v = call(
        &mut s,
        "tools/call",
        json!({ "name": "disk", "arguments": {} }),
    );
    let text = v["result"]["content"][0]["text"].as_str().unwrap();
    let answer: Value = serde_json::from_str(text).unwrap();
    assert_eq!(answer["categories"].as_array().unwrap().len(), 8);
}

#[test]
fn disk_refuses_bad_arguments() {
    let (mut s, _) = served();
    let v = call(&mut s, "disk", json!({ "category": "design" }));
    assert_eq!(v["error"]["code"], -32602);
    let v = call(&mut s, "disk", json!({ "largest": 101 }));
    assert_eq!(v["error"]["code"], -32602);
    let v = call(
        &mut s,
        "tools/call",
        json!({ "name": "disk", "arguments": { "path": "x" } }),
    );
    assert_eq!(v["result"]["isError"], true);
}

#[test]
fn a_tool_call_s_workspace_is_kept_for_the_disk_thread() {
    let (mut s, shared) = served();
    let root = tempfile::tempdir().unwrap();
    let worktree = root.path().join(".papote").join("work").join("a");
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    let in_folder = |folder: &std::path::Path| {
        json!({ "name": "processes", "arguments": {},
            "_meta": { "papote/workingFolder": folder.to_string_lossy() } })
    };
    call(&mut s, "tools/call", in_folder(&worktree));
    assert!(shared.lock().disk.remeasure);
    shared.lock().disk.remeasure = false;
    // Another folder of the same workspace: no new walk.
    call(&mut s, "tools/call", in_folder(&worktree.join("src")));
    call(&mut s, "tools/call", in_folder(root.path()));
    let st = shared.lock();
    assert_eq!(st.disk.seen, [root.path().to_path_buf()]);
    assert!(!st.disk.remeasure, "the same workspace, seen again");
}

#[test]
fn a_working_folder_in_no_workspace_measures_nothing() {
    let (mut s, shared) = served();
    let bare = tempfile::tempdir().unwrap();
    let params = json!({ "name": "processes", "arguments": {},
        "_meta": { "papote/workingFolder": bare.path().to_string_lossy() } });
    call(&mut s, "tools/call", params);
    let st = shared.lock();
    assert!(st.disk.seen.is_empty());
    assert!(!st.disk.remeasure);
}

#[test]
fn addresses_follow_the_settings_and_the_lookups() {
    let (mut s, shared) = served();
    let v = call(&mut s, "addresses", json!({}));
    assert!(v["result"].get("lan").is_some(), "{v}");
    assert_eq!(v["result"]["publicIp"], json!({ "state": "on" }));
    assert!(!shared.lock().settings_known);

    shared
        .lock()
        .public_ip
        .record(Ok(std::net::Ipv4Addr::new(203, 0, 113, 7)), T0);
    let v = call(&mut s, "addresses", json!({}));
    assert_eq!(v["result"]["publicIp"]["address"], "203.0.113.7");

    let note = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed",
        "params": { "changed": ["publicIp"], "settings": { "publicIp": false } } });
    assert_eq!(s.handle(&note.to_string()), None);
    assert!(shared.lock().settings_known);
    let v = call(&mut s, "addresses", json!({}));
    assert_eq!(v["result"]["publicIp"], json!({ "state": "off" }));

    let v = call(&mut s, "addresses", json!({ "x": 1 }));
    assert_eq!(v["error"]["code"], -32602, "{v}");
}

#[test]
fn the_alerts_handler_gives_thresholds_and_no_alert_at_first() {
    let (mut s, _) = served();
    let r = call(&mut s, "alerts", json!({}))["result"].clone();
    assert_eq!(r["settings"]["memory"]["percent"], 25);
    assert_eq!(r["settings"]["process"]["on"], false);
    assert_eq!(r["active"], json!([]));
    assert_eq!(r["events"], json!([]));
    let bad = call(&mut s, "alerts", json!({ "x": 1 }));
    assert_eq!(bad["error"]["code"], -32602);
}

#[test]
fn the_status_handler_answers_each_declared_item() {
    let (mut s, shared) = served();
    shared.lock().workspace = Some("dev".into());
    let v = call(
        &mut s,
        "status",
        json!({ "workspace": "dev", "id": "usage" }),
    )["result"]
        .clone();
    assert_eq!(v["text"], "1000 B · CPU 2%");
    assert_eq!(v["link"], "/w/dev/monitor");
    let v = call(
        &mut s,
        "status",
        json!({ "workspace": "dev", "id": "memory" }),
    )["result"]
        .clone();
    assert_eq!(v["text"], "1000 B");
    let bad = call(
        &mut s,
        "status",
        json!({ "workspace": "dev", "id": "nope" }),
    );
    assert_eq!(bad["error"]["code"], -32602);
}

#[test]
fn switching_an_alert_off_in_the_settings_clears_it() {
    let (mut s, shared) = served();
    {
        let mut st = shared.lock();
        st.context.memory = 2000; // the server's 1000 B is 50%
        for t in [T0, T0 + 30, T0 + 60] {
            st.snapshot.at = t;
            crate::alerting::after_sample(&mut st);
        }
        assert_eq!(st.alerts.active().len(), 1);
    }
    let msg = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": { "memoryAlert": false } } });
    s.handle(&msg.to_string());
    assert!(shared.lock().alerts.active().is_empty());
}

#[test]
fn an_error_answer_keeps_the_last_owners() {
    let shared = Shared::default();
    let now = Instant::now();
    let mut st = shared.lock();
    assert!(st.owners_due(now));
    let rows = json!({ "processes": [{ "pid": 7, "since": 0, "owner": { "kind": "browser" } }] });
    assert_eq!(st.keep_owners(Ok(rows), now), None);
    let kept = st.owners.clone();
    assert!(!st.owners_due(now + Duration::from_secs(1)));
    let error = st.keep_owners(Err("-32001: the core is stopping".into()), now);
    assert_eq!(error.as_deref(), Some("-32001: the core is stopping"));
    assert_eq!(st.owners, kept);
    let error = st.keep_owners(Ok(json!({ "nope": 1 })), now);
    assert!(error.is_some());
    assert_eq!(st.owners, kept, "an answer of another shape keeps them too");
    assert!(st.owners_due(now + owners::EVERY));
}

#[test]
fn the_views_answer_names_this_workspace() {
    let (mut s, shared) = served();
    shared.lock().workspace = Some("dev".into());
    let v = call(&mut s, "processes", json!({}));
    assert_eq!(v["result"]["workspace"], "dev");
    let tool = call(
        &mut s,
        "tools/call",
        json!({ "name": "processes", "arguments": {} }),
    );
    assert!(
        !tool["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\"workspace\":\"dev\"")
    );
}
