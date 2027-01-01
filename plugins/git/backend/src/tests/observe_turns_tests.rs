//! What `observe` keeps between the Pull requests panel's refreshes (`observe.rs`), driven directly
//! with a scripted host: `/data` is one in-memory file, GitHub's REST answers by pull request
//! number, and the events reported are kept. The lookups of the pull requests that left the list
//! take turns, and a reported key of a pull request still open is never forgotten.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use serde_json::{Value, json};

use crate::git::{Git, WORKSPACE};
use crate::github::Repository;
use crate::host::{Host, HttpRequest, HttpResponse, Run, RunError, RunOutput};
use crate::observe::{self, observe};

/// What the host keeps for the test to read.
#[derive(Default)]
struct World {
    file: Option<Vec<u8>>,
    events: Vec<Value>,
    /// The numbers GitHub says are merged; any other one it asks about is still open.
    merged: BTreeSet<u64>,
}

struct Scripted(Rc<RefCell<World>>);

impl Host for Scripted {
    fn git(&mut self, _run: &Run) -> Result<RunOutput, RunError> {
        Err(RunError::Failed("no git here".to_owned()))
    }
    fn file_size(&self, _path: &str) -> Option<u64> {
        None
    }
    fn exists(&self, _path: &str) -> bool {
        false
    }
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        (path == observe::FILE).then(|| self.0.borrow().file.clone()).flatten()
    }
    fn modified(&self, _path: &str) -> Option<u64> {
        None
    }
    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        assert_eq!(path, observe::FILE);
        self.0.borrow_mut().file = Some(bytes.to_vec());
        Ok(())
    }
    fn event(&mut self, event: &papote_plugin_sdk::events::Event) {
        self.0.borrow_mut().events.push(event.params().expect("a test's event is well formed"));
    }
    fn http(&mut self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let number: u64 = request.url.rsplit('/').next().and_then(|n| n.parse().ok()).ok_or("not a pull request")?;
        let merged = self.0.borrow().merged.contains(&number);
        let body = if merged {
            json!({ "state": "closed", "merged": true, "title": format!("PR {number}"), "base": { "ref": "main" }, "head": { "ref": format!("fix-{number}") } })
        } else {
            json!({ "state": "open", "merged": false, "title": format!("PR {number}"), "base": { "ref": "main" }, "head": { "ref": format!("fix-{number}") } })
        };
        Ok(HttpResponse { status: 200, body: body.to_string().into_bytes() })
    }
}

fn repository() -> Repository {
    Repository { owner: "ada".to_owned(), name: "x".to_owned() }
}

fn node(number: u64) -> Value {
    json!({
        "number": number, "title": format!("PR {number}"), "url": format!("https://github.com/ada/x/pull/{number}"), "isDraft": false,
        "baseRefName": "main", "headRefName": format!("fix-{number}"), "headRefOid": format!("{number:040x}"),
        "commits": { "nodes": [{ "commit": { "statusCheckRollup": null } }] },
    })
}

/// One refresh of the panel, which lists `numbers`; the events it reported.
fn refresh(world: &Rc<RefCell<World>>, numbers: &[u64]) -> Vec<Value> {
    let nodes: Vec<Value> = numbers.iter().map(|n| node(*n)).collect();
    let body = json!({ "data": { "repository": { "pullRequests": { "totalCount": nodes.len(), "nodes": nodes } } } });
    let response = HttpResponse { status: 200, body: body.to_string().into_bytes() };
    let mut host = Scripted(world.clone());
    let mut git = Git::new(&mut host, WORKSPACE, Vec::new(), 10_000);
    observe(&mut git, &repository(), &response);
    drop(git);
    std::mem::take(&mut world.borrow_mut().events)
}

fn about(events: &[Value], kind: &str, number: u64) -> usize {
    events.iter().filter(|e| e["kind"] == kind && e["data"]["number"] == number).count()
}

#[test]
fn a_merge_of_an_unlisted_pull_request_is_reported_though_older_ones_stay_open() {
    let world = Rc::new(RefCell::new(World::default()));
    // Ten are open at the first sight; then the panel lists only 9 and 10. Of the eight left
    // unlisted, 1 to 4 and 6 to 8 are still open, and the fifth was merged.
    assert!(refresh(&world, &(1..=10).collect::<Vec<_>>()).is_empty());
    world.borrow_mut().merged.insert(5);
    let mut all = Vec::new();
    for _ in 0..4 {
        all.extend(refresh(&world, &[9, 10]));
    }
    assert_eq!(about(&all, "pull-request.merged", 5), 1, "the merge of #5 was not reported in four refreshes: {all:?}");
}

#[test]
fn the_opened_key_of_a_pull_request_still_open_outlives_three_hundred_newer_keys() {
    let world = Rc::new(RefCell::new(World::default()));
    assert!(refresh(&world, &[7]).is_empty());
    let mut all = Vec::new();
    // Each refresh lists #7 and one pull request never seen: one more `opened:` key a time.
    for newer in 1000..1320 {
        all.extend(refresh(&world, &[7, newer]));
    }
    assert_eq!(about(&all, "pull-request.opened", 1000), 1, "the setup reports each new pull request once");
    assert_eq!(
        about(&all, "pull-request.opened", 7),
        0,
        "#7 was open all along and was reported opened again: {:?}",
        all.iter().filter(|e| e["data"]["number"] == 7).collect::<Vec<_>>()
    );
}
