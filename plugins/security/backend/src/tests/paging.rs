//! `scan`'s filters and pages: `open`, `section`, `scanner`, `limit`, `offset`, `total`, `truncated`.

use serde_json::{Value, json};

use super::{Lab, call, commit_all, plugin_with, printed, repo, tick, write};

/// Three committed credential files (section secrets) and two Semgrep findings (section code);
/// the answer of a first scan, with the plugin.
fn lab_with_five() -> (Lab, super::Server<super::SecurityPlugin>) {
    let lab = repo();
    for path in [".env", "a/.env", "b/.env.local"] {
        write(&lab, path, "X=1\n");
    }
    commit_all(&lab);
    let result = |n: usize| {
        format!(
            r#"{{"ruleId":"r","locations":[{{"physicalLocation":{{"artifactLocation":{{"uri":"src/f{n}.rs"}},"region":{{"startLine":{n},"snippet":{{"text":"code {n}"}}}}}}}}]}}"#
        )
    };
    let sarif = format!(r#"{{"runs":[{{"tool":{{"driver":{{"rules":[]}}}},"results":[{},{}]}}]}}"#, result(1), result(2));
    let (mut p, _) = plugin_with(&lab, json!({ "semgrep": true }), &[("semgrep", printed(&sarif))]);
    call(&mut p, "scan", json!({ "start": ["semgrep"], "history": false })).unwrap();
    tick(&mut p);
    tick(&mut p);
    (lab, p)
}

fn scan(p: &mut super::Server<super::SecurityPlugin>, arguments: Value) -> Value {
    let mut arguments = arguments;
    arguments["history"] = json!(false);
    call(p, "scan", arguments).unwrap()
}

fn ids(answer: &Value) -> Vec<String> {
    answer["findings"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap().to_owned()).collect()
}

fn paths(answer: &Value) -> Vec<String> {
    answer["findings"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn by_default_every_finding_is_there_in_a_stable_order_with_its_total() {
    let (_lab, mut p) = lab_with_five();

    let answer = scan(&mut p, json!({}));

    assert_eq!(paths(&answer), [".env", "a/.env", "b/.env.local", "src/f1.rs", "src/f2.rs"]);
    assert_eq!(answer["total"], 5);
    assert_eq!(answer["truncated"], false);
    assert_eq!(answer["checksTruncated"], false);
    assert_eq!(ids(&answer), ids(&scan(&mut p, json!({}))));
}

#[test]
fn open_leaves_out_the_findings_marked_safe() {
    let (_lab, mut p) = lab_with_five();
    call(&mut p, "allow", json!({ "path": "a/", "reason": "test data" })).unwrap();

    let all = scan(&mut p, json!({}));
    let open = scan(&mut p, json!({ "open": true }));

    assert_eq!(all["total"], 5);
    assert_eq!(open["total"], 4);
    assert_eq!(paths(&open), [".env", "b/.env.local", "src/f1.rs", "src/f2.rs"]);
    assert!(open["findings"].as_array().unwrap().iter().all(|f| f.get("accepted").is_none()));
}

#[test]
fn a_section_keeps_only_its_findings() {
    let (_lab, mut p) = lab_with_five();

    let secrets = scan(&mut p, json!({ "section": "secrets" }));
    let code = scan(&mut p, json!({ "section": "code" }));
    let dependencies = scan(&mut p, json!({ "section": "dependencies" }));

    assert_eq!(paths(&secrets), [".env", "a/.env", "b/.env.local"]);
    assert_eq!(secrets["total"], 3);
    assert_eq!(paths(&code), ["src/f1.rs", "src/f2.rs"]);
    assert_eq!(dependencies["total"], 0);
}

#[test]
fn a_scanner_keeps_only_what_it_found() {
    let (_lab, mut p) = lab_with_five();

    let semgrep = scan(&mut p, json!({ "scanner": "semgrep" }));
    let plugin = scan(&mut p, json!({ "scanner": "plugin" }));
    let gitleaks = scan(&mut p, json!({ "scanner": "gitleaks" }));

    assert_eq!(paths(&semgrep), ["src/f1.rs", "src/f2.rs"]);
    assert_eq!(plugin["total"], 3);
    assert_eq!(gitleaks["total"], 0);
    assert!(call(&mut p, "scan", json!({ "scanner": "nope" })).unwrap_err().contains("no scanner named nope"));
}

#[test]
fn filters_combine() {
    let (_lab, mut p) = lab_with_five();
    call(&mut p, "allow", json!({ "path": "src/f1.rs", "reason": "r" })).unwrap();

    let answer = scan(&mut p, json!({ "open": true, "section": "code", "scanner": "semgrep" }));

    assert_eq!(paths(&answer), ["src/f2.rs"]);
    assert_eq!(answer["total"], 1);
}

#[test]
fn limit_and_offset_page_through_the_findings_and_truncated_says_when_to_go_on() {
    let (_lab, mut p) = lab_with_five();

    let first = scan(&mut p, json!({ "limit": 2 }));
    let second = scan(&mut p, json!({ "limit": 2, "offset": 2 }));
    let last = scan(&mut p, json!({ "limit": 2, "offset": 4 }));
    let beyond = scan(&mut p, json!({ "limit": 2, "offset": 9 }));

    assert_eq!(paths(&first), [".env", "a/.env"]);
    assert_eq!((first["total"].clone(), first["truncated"].clone()), (json!(5), json!(true)));
    assert_eq!(paths(&second), ["b/.env.local", "src/f1.rs"]);
    assert_eq!(second["truncated"], true);
    assert_eq!(paths(&last), ["src/f2.rs"]);
    assert_eq!((last["total"].clone(), last["truncated"].clone()), (json!(5), json!(false)));
    assert!(paths(&beyond).is_empty());
    assert_eq!((beyond["total"].clone(), beyond["truncated"].clone()), (json!(5), json!(false)));
    // The pages, put together, are the whole list.
    let mut joined = ids(&first);
    joined.extend(ids(&second));
    joined.extend(ids(&last));
    assert_eq!(joined, ids(&scan(&mut p, json!({}))));
}

#[test]
fn more_findings_than_the_default_limit_are_cut_at_it() {
    let lab = repo();
    for n in 0..(super::tools::DEFAULT_LIMIT + 5) {
        write(&lab, &format!("d{n}/.env"), "X=1\n");
    }
    commit_all(&lab);
    let mut p = super::plugin(&lab);

    let first = scan(&mut p, json!({}));
    let rest = scan(&mut p, json!({ "offset": super::tools::DEFAULT_LIMIT }));

    assert_eq!(first["findings"].as_array().unwrap().len(), super::tools::DEFAULT_LIMIT);
    assert_eq!(first["total"], super::tools::DEFAULT_LIMIT + 5);
    assert_eq!(first["truncated"], true);
    assert_eq!(rest["findings"].as_array().unwrap().len(), 5);
    assert_eq!(rest["truncated"], false);
}

#[test]
fn the_tab_gets_every_finding_whatever_their_number() {
    let lab = repo();
    for n in 0..(super::tools::DEFAULT_LIMIT + 5) {
        write(&lab, &format!("d{n}/.env"), "X=1\n");
    }
    commit_all(&lab);
    let mut p = super::plugin(&lab);

    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "findings", "params": {} });
    p.handle(&message.to_string()).unwrap();
    super::tick(&mut p);
    let answer: Value = serde_json::from_str(&p.handle(&message.to_string()).unwrap()).unwrap();

    assert_eq!(answer["result"]["findings"].as_array().unwrap().len(), super::tools::DEFAULT_LIMIT + 5);
    assert_eq!(answer["result"]["truncated"], false);
}
