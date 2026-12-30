//! The turns between the pills' reads (`pr_states.rs`, [`Turns`]): past fifty pull requests in a
//! repository, or five repositories, the next read starts after the last one asked, so every one
//! gets its turn, at the sweep and at the panel's read alike. The sweeps are made one after the
//! other here, without the minute between them (`Pace`), which `pr_states_tests.rs` covers.

use serde_json::{Value, json};

use super::pr_states_tests::item;
use super::{NativeHost, TempDir};
use crate::git::{Git, WORKSPACE};
use crate::github::Repository;
use crate::host::{Host, HttpRequest, HttpResponse, Run, RunError, RunOutput};
use crate::pr_states::{Turns, refresh, sweep};

/// The core lists `items` every time; GitHub answers every request, and knows none of them.
struct Scripted {
    inner: NativeHost,
    items: Vec<Value>,
    asked: Vec<Value>,
}

impl Host for Scripted {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        self.inner.git(run)
    }
    fn file_size(&self, path: &str) -> Option<u64> {
        self.inner.file_size(path)
    }
    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.inner.read(path)
    }
    fn modified(&self, path: &str) -> Option<u64> {
        self.inner.modified(path)
    }
    fn http(&mut self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.asked.push(request.json.clone().unwrap_or_default());
        Ok(HttpResponse { status: 200, body: br#"{"data":{"repository":{}}}"#.to_vec() })
    }
    fn conversation(&mut self, _method: &str, _params: &Value) -> Result<Value, String> {
        Ok(json!({ "items": self.items }))
    }
}

/// The bodies of the requests `read` sent to GitHub.
fn asked(host: &mut Scripted, turns: &mut Turns, read: impl FnOnce(&mut Git, &mut Turns)) -> Vec<Value> {
    let mut git = Git::new(host, WORKSPACE, Vec::new(), 10_000);
    read(&mut git, turns);
    drop(git);
    std::mem::take(&mut host.asked)
}

/// The pull requests a request asks about, lowest first.
fn numbers(body: &Value) -> Vec<u64> {
    let query = body["query"].as_str().unwrap();
    let mut numbers: Vec<u64> = query.split("pullRequest(number:").skip(1).map(|rest| rest.split(')').next().unwrap().parse().unwrap()).collect();
    numbers.sort_unstable();
    numbers
}

fn sorted(numbers: impl Iterator<Item = u64>) -> Vec<u64> {
    let mut numbers: Vec<u64> = numbers.collect();
    numbers.sort_unstable();
    numbers
}

fn sweeps(git: &mut Git, turns: &mut Turns) {
    sweep(git, turns);
}

fn ada() -> Repository {
    Repository { owner: "ada".to_owned(), name: "x".to_owned() }
}

#[test]
fn past_fifty_pull_requests_the_next_read_starts_after_the_last_asked() {
    let lab = TempDir::new();
    let items = (1..=60).map(|n| item(&format!("c_{n}"), "ada/x", n, "open")).collect();
    let mut host = Scripted { inner: NativeHost::new(&lab), items, asked: Vec::new() };
    let mut turns = Turns::default();
    let first = asked(&mut host, &mut turns, sweeps);
    assert_eq!(numbers(&first[0]), sorted(1..=50));
    // #51 to #60 have their turn, then the lowest again, fifty in all.
    let second = asked(&mut host, &mut turns, sweeps);
    assert_eq!(numbers(&second[0]), sorted((51..=60).chain(1..=40)));
    // The panel's read takes its turn from the same place, for the ones its list lacks.
    let third = asked(&mut host, &mut turns, |git, turns| {
        refresh(git, &ada(), &json!([]), turns);
    });
    assert_eq!(numbers(&third[0]), sorted((41..=60).chain(1..=30)));
}

#[test]
fn the_panels_reads_alone_reach_every_pull_request_too() {
    let lab = TempDir::new();
    let items = (1..=60).map(|n| item(&format!("c_{n}"), "ada/x", n, "open")).collect();
    let mut host = Scripted { inner: NativeHost::new(&lab), items, asked: Vec::new() };
    let mut turns = Turns::default();
    let read = |git: &mut Git, turns: &mut Turns| {
        refresh(git, &ada(), &json!([]), turns);
    };
    assert_eq!(numbers(&asked(&mut host, &mut turns, read)[0]), sorted(1..=50));
    assert!(numbers(&asked(&mut host, &mut turns, read)[0]).contains(&60));
}

#[test]
fn past_five_repositories_the_next_sweep_starts_after_the_last_read() {
    let lab = TempDir::new();
    let items = (1..=7).map(|r| item("c_r", &format!("o/r{r}"), 1, "open")).collect();
    let mut host = Scripted { inner: NativeHost::new(&lab), items, asked: Vec::new() };
    let mut turns = Turns::default();
    let mut names = || -> Vec<String> {
        let bodies = asked(&mut host, &mut turns, sweeps);
        bodies.iter().map(|body| body["variables"]["name"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(names(), ["r1", "r2", "r3", "r4", "r5"]);
    assert_eq!(names(), ["r6", "r7", "r1", "r2", "r3"]);
    assert_eq!(names(), ["r4", "r5", "r6", "r7", "r1"]);
}

#[test]
fn within_the_limits_every_one_is_read_every_time() {
    let lab = TempDir::new();
    let mut items: Vec<Value> = (1..=3).map(|r| item("c_r", &format!("o/r{r}"), 1, "open")).collect();
    items.extend((1..=50).map(|n| item(&format!("c_{n}"), "ada/x", n, "open")));
    let mut host = Scripted { inner: NativeHost::new(&lab), items, asked: Vec::new() };
    let mut turns = Turns::default();
    for _ in 0..2 {
        let bodies = asked(&mut host, &mut turns, sweeps);
        assert_eq!(bodies.len(), 4);
        assert_eq!(numbers(&bodies[0]), sorted(1..=50), "ada/x first by name, whole");
    }
}
