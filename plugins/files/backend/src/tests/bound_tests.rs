//! Bounds of time and size (review P1): Files' own walk stops at its call's time, rg's capped
//! output is not followed by that walk, and one line or a one-file search never makes an answer
//! past `maxReadKB`.

use super::{NoRg, Ws};
use crate::limits::Limits;
use crate::rg::{Programs, RunOutput, TOO_MUCH};
use crate::search;
use crate::workspace::Workspace;
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

/// No `rg`, and the call's time already spent: Files' own walk must stop at once.
struct Late;

impl Programs for Late {
    fn run(&mut self, _: &std::path::Path, program: &str, _: &[String], _: Option<u32>) -> Result<RunOutput, String> {
        Err(format!("program-missing: {program}"))
    }

    fn deadline(&self) -> Option<Instant> {
        Some(Instant::now())
    }
}

fn many_files() -> Ws {
    let files: Vec<(String, Vec<u8>)> = (0..20).map(|n| (format!("d{n}/f.txt"), b"restart\n".to_vec())).collect();
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, c)| (p.as_str(), c.as_slice())).collect();
    Ws::new("bound-walk", &refs)
}

#[test]
fn files_own_walk_stops_at_the_calls_time() {
    let ws = many_files();
    let root = Workspace::new(&ws.root);
    let limits = Limits::default();
    let text = search::search(&root, &limits, &mut Late, &Args::new(&json!({ "query": "restart" }))).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["partial"], true, "{v}");
    assert!(v["files"].as_array().unwrap().len() < 20, "{v}");
    assert!(v["note"].as_str().unwrap().contains("partial"), "{v}");
    let text = search::search(&root, &limits, &mut Late, &Args::new(&json!({ "query": "f", "names": true }))).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["partial"], true, "{v}");
    // With time left, the same search is whole.
    let text = search::search(&root, &limits, &mut NoRg::default(), &Args::new(&json!({ "query": "restart" }))).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((v["files"].as_array().unwrap().len(), v.get("partial")), (20, None), "{v}");
}

/// `rg` whose output passed the runner's cap; counts its runs.
#[derive(Clone, Default)]
struct CappedRg {
    runs: Rc<Cell<usize>>,
}

impl Programs for CappedRg {
    fn run(&mut self, _: &std::path::Path, _: &str, _: &[String], _: Option<u32>) -> Result<RunOutput, String> {
        self.runs.set(self.runs.get() + 1);
        Ok(RunOutput {
            exit_code: Some(0),
            stdout: b"d0/f.txt\x001\n".to_vec(),
            dropped: 1,
            ..RunOutput::default()
        })
    }
}

#[test]
fn rgs_capped_output_is_not_followed_by_files_own_walk() {
    let ws = many_files();
    let root = Workspace::new(&ws.root);
    let rg = CappedRg::default();
    let err = search::search(&root, &Limits::default(), &mut rg.clone(), &Args::new(&json!({ "query": "restart" }))).unwrap_err();
    assert!(err.contains(TOO_MUCH) && err.contains("narrow"), "{err}");
    let err = search::search(&root, &Limits::default(), &mut rg.clone(), &Args::new(&json!({ "query": "f", "names": true }))).unwrap_err();
    assert!(err.contains(TOO_MUCH), "{err}");
}

#[test]
fn a_range_of_one_long_line_is_cut_to_max_read_kb() {
    let line = "x".repeat(5000);
    let mut ws = Ws::new("bound-line", &[("min.js", format!("{line}\nshort\n").as_bytes())]);
    ws.settings(&json!({ "maxReadKB": 1 }));
    let (text, err) = ws.call("read", json!({ "path": "min.js", "from": 1, "to": 1 }));
    assert!(!err, "{text}");
    assert!(text.len() < 1500, "{} bytes", text.len());
    assert!(text.contains("line 1 alone passes maxReadKB 1"), "{text}");
    // The next line is read as usual.
    let (text, _) = ws.call("read", json!({ "path": "min.js", "from": 2, "to": 2 }));
    assert!(text.contains("2\tshort") && !text.contains("alone"), "{text}");
}

#[test]
fn a_one_file_search_answer_stays_under_max_read_kb() {
    let body: String = (1..=2000).map(|n| format!("match {n} {}\n", "y".repeat(90))).collect();
    let mut ws = Ws::new("bound-one", &[("big.log", body.as_bytes())]);
    ws.settings(&json!({ "maxReadKB": 1 }));
    let (text, err) = ws.call(
        "search",
        json!({ "path": "big.log", "query": "match", "maxMatches": 100000, "context": 100000 }),
    );
    assert!(!err, "{text}");
    assert!(text.len() < 3 * 1024, "{} bytes", text.len());
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["total"], 2000);
    assert!(v["more"].as_u64().unwrap() > 1900, "{v}");
}
