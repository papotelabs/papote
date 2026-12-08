use super::*;

const T0: u64 = 1_800_000_000;
const DAY: u64 = 24 * 3600;

fn proc(pid: u32, parent: Option<u32>, depth: usize, name: &str, kind: Kind, rss: u64) -> Proc {
    Proc {
        pid,
        parent,
        depth,
        name: name.into(),
        exe: Some(format!(r"C:\bin\{name}")),
        cmd: vec![name.into(), "--token=secret".into()],
        start: 100,
        kind,
        cpu: 1.234,
        rss,
        owner: None,
        folder: None,
    }
}

/// server(1) → lsp(2) → proc-macro(3); server → agent(4); server → runner(5).
fn tree() -> Snapshot {
    Snapshot {
        at: T0,
        procs: vec![
            proc(1, None, 0, "papote-server.exe", Kind::Server, 100),
            proc(2, Some(1), 1, "rust-analyzer.exe", Kind::Lsp, 5000),
            proc(4, Some(1), 1, "claude.exe", Kind::Agent, 600),
            proc(5, Some(1), 1, "papote-plugin-runner.exe", Kind::Plugin, 60),
            proc(
                3,
                Some(2),
                2,
                "rust-analyzer-proc-macro-srv.exe",
                Kind::Lsp,
                80,
            ),
        ],
    }
}

fn query() -> Query {
    Query {
        kind: None,
        range: Range::Hour,
        top: None,
        commands: false,
    }
}

fn answer(snap: &Snapshot, q: &Query) -> Value {
    let mut h = History::default();
    h.record(snap, |_| true, DAY);
    let ctx = Context {
        cpus: 16,
        memory: 32 << 30,
        version: Some("0.1.2".into()),
        interval: 2,
    };
    processes(snap, &h, &Config::default(), &ctx, q)
}

fn pids(v: &Value) -> Vec<u64> {
    v["processes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["pid"].as_u64().unwrap())
        .collect()
}

#[test]
fn the_whole_tree_in_draw_order_with_the_server_s_facts() {
    let v = answer(&tree(), &query());
    assert_eq!(pids(&v), [1, 2, 3, 4, 5]);
    assert_eq!(
        v["server"],
        json!({ "pid": 1, "startedAt": 100, "version": "0.1.2" })
    );
    assert_eq!(v["machine"]["cpus"], 16);
    assert_eq!(v["sampledAt"], T0);
    let lsp = &v["processes"][1];
    assert_eq!(lsp["name"], "rust-analyzer");
    assert_eq!(lsp["kind"], "lsp");
    assert_eq!(lsp["cpuPercent"], 1.23);
    assert_eq!(lsp["peakRssBytes"], 5000);
    assert_eq!(v["totals"]["rssBytes"], 5840);
    assert_eq!(v["totals"]["byKind"]["lsp"]["processes"], 2);
}

#[test]
fn each_kind_says_whether_it_counts() {
    let snap = tree();
    let config = Config::from_settings(&json!({ "kinds": ["agent", "plugin"] }));
    let v = processes(
        &snap,
        &History::default(),
        &config,
        &Context::default(),
        &query(),
    );
    let by_kind = &v["totals"]["byKind"];
    assert_eq!(by_kind["lsp"]["counted"], false, "unticked");
    assert_eq!(by_kind["agent"]["counted"], true);
    assert_eq!(
        by_kind["server"]["counted"], true,
        "the server always counts"
    );
    assert_eq!(
        v["totals"]["rssBytes"], 760,
        "the server, the agent and the runner"
    );
}

#[test]
fn the_tool_never_shows_a_command_line_the_views_do() {
    let v = answer(&tree(), &query());
    assert!(!v.to_string().contains("secret"));
    let v = answer(
        &tree(),
        &Query {
            commands: true,
            ..query()
        },
    );
    assert_eq!(v["processes"][0]["command"][1], "--token=secret");
}

#[test]
fn a_kind_filter_keeps_the_ancestors_as_context() {
    let v = answer(
        &tree(),
        &Query {
            kind: Some(Kind::Agent),
            ..query()
        },
    );
    assert_eq!(pids(&v), [1, 4]);
    assert_eq!(v["processes"][0]["context"], true);
    assert!(v["processes"][1].get("context").is_none());
}

#[test]
fn top_keeps_the_heaviest_and_their_parents() {
    let v = answer(
        &tree(),
        &Query {
            top: Some(2),
            ..query()
        },
    );
    // rust-analyzer (5000) and claude (600), with the server for context.
    assert_eq!(pids(&v), [1, 2, 4]);
    assert_eq!(v["processes"][0]["context"], true);
}

#[test]
fn an_interpreter_shows_its_script_only() {
    let mut snap = tree();
    snap.procs[2] = Proc {
        name: "node.exe".into(),
        cmd: vec![
            "node".into(),
            r"C:\x\tsserver.js".into(),
            "--key=abc".into(),
        ],
        ..snap.procs[2].clone()
    };
    let v = answer(&snap, &query());
    let node = v["processes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pid"] == 4)
        .unwrap();
    assert_eq!(node["script"], "tsserver.js");
    assert!(!v.to_string().contains("abc"));
}

#[test]
fn the_code_of_an_interpreter_is_not_shown() {
    let mut snap = tree();
    for (name, cmd) in [
        (
            "python.exe",
            vec!["python", "-c", "k = 'ghp_secret/token.py'"],
        ),
        (
            "node.exe",
            vec!["node", "-e", "fetch('https://x', 'ghp_secret')"],
        ),
    ] {
        snap.procs[2] = Proc {
            name: name.into(),
            cmd: cmd.into_iter().map(String::from).collect(),
            ..snap.procs[2].clone()
        };
        let v = answer(&snap, &query());
        let row = v["processes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["pid"] == 4)
            .unwrap();
        assert!(row.get("script").is_none(), "{name}: {row}");
        assert!(!v.to_string().contains("ghp_secret"), "{name}");
    }
}

#[test]
fn before_the_first_sample_the_answer_is_empty() {
    let v = answer(&Snapshot::default(), &query());
    assert_eq!(v["sampledAt"], Value::Null);
    assert_eq!(v["server"], Value::Null);
    assert_eq!(pids(&v), Vec::<u64>::new());
}

#[test]
fn history_by_kind_and_by_process() {
    let mut h = History::default();
    h.record(&tree(), |_| true, DAY);
    let mut later = tree();
    later.at = T0 + 2;
    later.procs[1].rss = 7000;
    h.record(&later, |_| true, DAY);

    let v = kinds_history(&h, Range::TenMinutes, T0 + 2);
    assert_eq!(v["columns"], json!(COLUMNS));
    assert_eq!(v["kinds"]["lsp"].as_array().unwrap().len(), 2);
    assert_eq!(v["kinds"]["lsp"][1][2], 7080);
    assert_eq!(v["total"][1][2], 7840);

    let p = process_history(&h, 2, None, Range::Hour, T0 + 2).unwrap();
    assert_eq!(p["process"]["name"], "rust-analyzer");
    assert_eq!(p["points"][0][2], 5000);
    assert!(process_history(&h, 2, Some(999), Range::Hour, T0 + 2).is_none());
    assert!(process_history(&h, 42, None, Range::Hour, T0 + 2).is_none());
}

fn other(pid: u32, name: &str, cpu: f32, rss: u64) -> Other {
    Other {
        pid,
        parent: Some(1),
        name: name.into(),
        exe: Some(format!(r"C:\bin\{name}")),
        start: 7,
        cpu,
        rss,
    }
}

#[test]
fn others_are_sorted_by_memory_with_the_processes_field_names_and_summed() {
    let (rows, total) = others(&[
        other(20, "a.exe", 1.0, 10),
        other(21, "b.exe", 2.5, 300),
        other(19, "c.exe", 0.5, 10),
    ]);
    let pids: Vec<u64> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["pid"].as_u64().unwrap())
        .collect();
    assert_eq!(pids, [21, 19, 20], "memory first, then the lowest PID");
    assert_eq!(
        rows[0],
        json!({
            "pid": 21, "parentPid": 1, "name": "b", "exe": r"C:\bin\b.exe",
            "startedAt": 7, "cpuPercent": 2.5, "rssBytes": 300,
        })
    );
    assert!(
        rows[0].get("command").is_none(),
        "another program's command line may hold its token"
    );
    assert_eq!(total, json!({ "cpuPercent": 4.0, "rssBytes": 320 }));
}

#[test]
fn no_others_is_an_empty_list_and_zero_totals() {
    let (rows, total) = others(&[]);
    assert_eq!(rows, json!([]));
    assert_eq!(total, json!({ "cpuPercent": 0.0, "rssBytes": 0 }));
}

#[test]
fn each_row_has_its_owner_and_the_answer_sums_by_conversation() {
    use crate::owners::Owned;
    use std::sync::Arc;
    let mut snap = tree();
    let owner =
        json!({ "kind": "conversation", "id": "c_1", "workspace": "dev", "title": "Fix it" });
    snap.procs[2].owner = Some(Owned {
        owner: Arc::new(owner),
        inherited: false,
    });
    let v = answer(&snap, &query());
    let claude = v["processes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pid"] == 4)
        .unwrap();
    assert_eq!(
        claude["owner"],
        json!({ "kind": "conversation", "id": "c_1", "workspace": "dev", "title": "Fix it", "inherited": false })
    );
    let server = &v["processes"][0];
    assert_eq!(server["owner"], Value::Null);
    assert_eq!(v["byConversation"][0]["id"], "c_1");
    assert_eq!(v["byConversation"][0]["memoryNow"], 600);
    let agents = answer(
        &snap,
        &Query {
            kind: Some(Kind::Agent),
            ..query()
        },
    );
    assert_eq!(agents["byConversation"].as_array().unwrap().len(), 1);
    let lsp = answer(
        &snap,
        &Query {
            kind: Some(Kind::Lsp),
            ..query()
        },
    );
    assert!(
        lsp.get("byConversation").is_none(),
        "only with the agents or every kind"
    );
}

#[test]
fn a_terminal_shells_folder_is_the_views_only() {
    let mut snap = tree();
    snap.procs[3].folder = Some(r"C:\work\shell".into());
    let tool = answer(&snap, &query());
    assert!(!tool["processes"].to_string().contains("folder"));
    let view = answer(
        &snap,
        &Query {
            commands: true,
            ..query()
        },
    );
    let runner = view["processes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pid"] == 5)
        .unwrap();
    assert_eq!(runner["folder"], r"C:\work\shell");
}
