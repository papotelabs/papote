//! `create_pull_request` (`pull_request.rs`, `github.rs`): which repository a remote names, the
//! requests GitHub gets, what its answers mean, and the tool through the protocol. As in
//! `push_tests.rs` a bare folder stands in for `https://github.com/ada/x.git`; GitHub's API is
//! the [`Api`] host, which keeps each request and answers it with the next scripted answer, so no
//! test reaches the network and none holds a token.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::branch_tests::commit;
use super::push_tests::{Github, Runs, bare, redirected, with_github};
use super::{Rig, TempDir, call, call_meta, handler, sh};
use crate::github::{self, Pull, Repository};
use crate::host::{Host, HttpRequest, HttpResponse, Run, RunError, RunOutput};
use crate::plugin::GitPlugin;

type Requests = Rc<RefCell<Vec<HttpRequest>>>;
type Answers = Rc<RefCell<VecDeque<Result<HttpResponse, String>>>>;

/// GitHub's API as a test scripts it, over the host that takes github.com to the bare folder.
struct Api {
    inner: Github,
    seen: Requests,
    answers: Answers,
}

impl Host for Api {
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
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.write(path, bytes)
    }
    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.put(path, bytes)
    }
    fn http(&mut self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.seen.borrow_mut().push(request.clone());
        self.answers.borrow_mut().pop_front().unwrap_or_else(|| Err("no answer scripted".to_owned()))
    }
}

pub(super) fn answer(status: u16, body: Value) -> Result<HttpResponse, String> {
    Ok(HttpResponse { status, body: body.to_string().into_bytes() })
}

/// The answer to a pull request opened from `head` at the commit `sha` into `base`.
pub(super) fn opened(number: u64, base: &str, head: &str, draft: bool, sha: &str) -> Result<HttpResponse, String> {
    let url = format!("https://github.com/ada/x/pull/{number}");
    answer(201, json!({ "number": number, "html_url": url, "draft": draft, "base": { "ref": base }, "head": { "ref": head, "sha": sha } }))
}

pub(super) fn rig(lab: &TempDir, strict: bool, answers: Vec<Result<HttpResponse, String>>) -> (Rig, Requests, Runs) {
    let (inner, runs) = redirected(lab, false, strict);
    rig_on(inner, runs, answers)
}

/// [`rig`] over a host the test set up itself.
pub(super) fn rig_on(inner: Github, runs: Runs, answers: Vec<Result<HttpResponse, String>>) -> (Rig, Requests, Runs) {
    let seen = Requests::default();
    let host = Api { inner, seen: seen.clone(), answers: Rc::new(RefCell::new(answers.into())) };
    (Server::new(GitPlugin::new(Box::new(host))), seen, runs)
}

/// A workspace on a new branch `fix`, one commit ahead of `main`, whose `origin` is github.com.
pub(super) fn with_fix() -> TempDir {
    let lab = with_github();
    sh(&lab.ws(), &["switch", "-q", "-c", "fix"]);
    commit(&lab.ws(), "a.txt", "fixed\n", "Fix");
    lab
}

/// The commit `rev` is at in the workspace, in full.
pub(super) fn sha(lab: &TempDir, rev: &str) -> String {
    sh(&lab.ws(), &["rev-parse", rev])
}

pub(super) fn notices(p: &mut Rig, name: &str) -> usize {
    p.outbox().messages().iter().filter(|m| m.contains(&format!("\"name\":\"{name}\""))).count()
}

fn ada() -> Repository {
    Repository { owner: "ada".to_owned(), name: "x".to_owned() }
}

pub(super) fn reason(answer: &Value) -> &str {
    assert_eq!(answer["ok"], false, "{answer}");
    answer["reason"].as_str().unwrap()
}

#[test]
fn a_remote_url_names_its_repository_only_when_it_is_https_on_github() {
    for url in [
        "https://github.com/ada/x.git",
        "https://github.com/ada/x",
        "https://github.com/ada/x/",
        "HTTPS://GitHub.com/ada/x.git",
        "https://github.com:443/ada/x.git",
        "https://someone:secret@github.com/ada/x.git",
    ] {
        assert_eq!(github::repository(url), Some(ada()), "{url}");
    }
    assert_eq!(github::repository("https://github.com/papote-labs/papote.dev_site.git").unwrap().slug(), "papote-labs/papote.dev_site");
    for url in [
        "git@github.com:ada/x.git",
        "ssh://git@github.com/ada/x.git",
        "http://github.com/ada/x.git",
        "git://github.com/ada/x.git",
        "https://gitlab.com/ada/x.git",
        "https://github.com.example/ada/x.git",
        "https://api.github.com/ada/x.git",
        "https://github.com@evil.example/ada/x.git",
        "https://github.com/ada",
        "https://github.com/ada/x/tree/main",
        "https://github.com/ada/..",
        "https://github.com/ada/x?ref=main",
        "https://github.com/ada/x y",
        "https://github.com//x",
        "https://github.com",
        "../bare.git",
        "file:///tmp/x.git",
        "",
    ] {
        assert_eq!(github::repository(url), None, "{url}");
    }
}

#[test]
fn every_url_of_the_remote_must_name_the_same_github_repository() {
    let urls = |list: &[&str]| list.iter().map(|u| (*u).to_owned()).collect::<Vec<_>>();
    assert_eq!(github::repository_of(&urls(&["https://github.com/ada/x.git", "https://github.com/Ada/X"]), "origin"), Ok(ada()));
    let other = github::repository_of(&urls(&["https://github.com/ada/x.git", "https://tok:en@gitlab.com/ada/x.git"]), "origin").unwrap_err();
    assert_eq!(reason(&other), "not-github");
    let message = other["message"].as_str().unwrap();
    assert!(message.contains("https://gitlab.com/ada/x.git") && !message.contains("tok") && message.contains("origin"), "{message}");
    let fork = github::repository_of(&urls(&["https://github.com/ada/x.git", "https://github.com/bob/x.git"]), "origin").unwrap_err();
    assert_eq!(reason(&fork), "two-repositories");
    assert!(fork["message"].as_str().unwrap().contains("ada/x and bob/x"), "{fork}");
    assert_eq!(reason(&github::repository_of(&[], "origin").unwrap_err()), "no-remote");
}

#[test]
fn the_requests_carry_githubs_headers_and_the_token_only_by_reference() {
    let pull = Pull { title: "Fix the build", body: Some("Why.\n"), base: "main", head: "fix", draft: true, conversation: Some("c_01ABC") };
    let create = github::create_request(&ada(), &pull);
    assert_eq!(create.url, "https://api.github.com/repos/ada/x/pulls");
    let headers: Vec<(&str, &str)> = create.headers.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
    assert_eq!(
        headers,
        [
            ("Accept", "application/vnd.github+json"),
            ("X-GitHub-Api-Version", "2022-11-28"),
            ("User-Agent", "papote-git"),
            ("Authorization", "Bearer secret:git/token"),
        ]
    );
    assert_eq!(
        create.json,
        Some(json!({ "title": "Fix the build", "head": "fix", "base": "main", "draft": true, "body": "Why.\n\nPapote-Conversation: c_01ABC" }))
    );
    // No body and no conversation: the key is left out, not sent empty.
    let bare = github::create_request(&ada(), &Pull { body: None, conversation: None, draft: false, ..pull });
    assert_eq!(bare.json, Some(json!({ "title": "Fix the build", "head": "fix", "base": "main", "draft": false })));

    let read = github::repository_request(&ada());
    assert_eq!((read.url.as_str(), &read.json, &read.headers), ("https://api.github.com/repos/ada/x", &None, &create.headers));
    // The head's and the base's names go into the query encoded: a branch may hold `/`, `&` or `#`.
    let open = github::open_request(&ada(), "papote/a&b#1", "rel/2+x");
    assert_eq!(open.url, "https://api.github.com/repos/ada/x/pulls?head=ada%3Apapote%2Fa%26b%231&base=rel%2F2%2Bx&state=open&per_page=1");
    assert_eq!(open.json, None);
    for request in [&create, &read, &open] {
        assert!(request.url.starts_with("https://api.github.com/"), "{}", request.url);
        assert!((1..=15_000).contains(&request.timeout_ms));
    }
}

#[test]
fn the_body_ends_with_the_conversations_reference_written_once() {
    assert_eq!(github::body_of(Some("Text"), Some("c_1")).as_deref(), Some("Text\n\nPapote-Conversation: c_1"));
    assert_eq!(github::body_of(None, Some("c_1")).as_deref(), Some("Papote-Conversation: c_1"));
    assert_eq!(github::body_of(Some("  \n"), Some("c_1")).as_deref(), Some("Papote-Conversation: c_1"));
    assert_eq!(github::body_of(Some("Text\n\nPapote-Conversation: c_1\n"), Some("c_1")).as_deref(), Some("Text\n\nPapote-Conversation: c_1"));
    assert_eq!(github::body_of(Some("Text"), None).as_deref(), Some("Text"));
    assert_eq!(github::body_of(None, None), None);
    // An id an address could not carry is not written, as for a commit's trailer.
    assert_eq!(github::body_of(Some("Text"), Some("c 1\nX-Injected: yes")).as_deref(), Some("Text"));
}

#[test]
fn an_answer_that_is_not_the_pull_request_says_why_in_plain_words() {
    let failure = |status: u16, body: Value| github::failure(&HttpResponse { status, body: body.to_string().into_bytes() }, &ada());
    let message = |answer: &Value| answer["message"].as_str().unwrap().to_owned();

    let bad = failure(401, json!({ "message": "Bad credentials" }));
    assert_eq!(reason(&bad), "credentials");
    assert!(
        message(&bad).contains("set the Git token") && message(&bad).contains("pull requests: write") && message(&bad).contains("Bad credentials"),
        "{bad}"
    );
    let scope = failure(403, json!({ "message": "Resource not accessible by personal access token" }));
    assert_eq!(reason(&scope), "credentials");
    assert!(message(&scope).contains("pull requests: write") && message(&scope).contains("ada/x"), "{scope}");
    assert_eq!(reason(&failure(403, json!({ "message": "API rate limit exceeded for user ID 1." }))), "rate-limited");
    assert_eq!(reason(&failure(429, json!({}))), "rate-limited");
    let missing = failure(404, json!({ "message": "Not Found" }));
    assert_eq!(reason(&missing), "not-found");
    assert!(message(&missing).contains("no repository ada/x") && message(&missing).contains("no access"), "{missing}");

    let validation = |errors: Value| failure(422, json!({ "message": "Validation Failed", "errors": errors }));
    let exists = validation(json!([{ "resource": "PullRequest", "code": "custom", "message": "A pull request already exists for ada:fix." }]));
    assert_eq!(reason(&exists), "exists");
    let same = validation(json!([{ "resource": "PullRequest", "code": "custom", "message": "No commits between main and fix" }]));
    assert_eq!(reason(&same), "no-changes");
    assert!(message(&same).contains("No commits between main and fix"), "{same}");
    assert_eq!(reason(&validation(json!([{ "resource": "PullRequest", "field": "base", "code": "invalid" }]))), "invalid-base");
    assert_eq!(reason(&validation(json!([{ "resource": "PullRequest", "field": "head", "code": "invalid" }]))), "invalid-head");
    let draft = validation(json!([{ "message": "Draft pull requests are not supported in this repository." }]));
    assert_eq!(reason(&draft), "invalid");
    assert!(message(&draft).contains("Draft pull requests are not supported"), "{draft}");

    assert_eq!(reason(&failure(301, json!({ "message": "Moved Permanently" }))), "moved");
    assert_eq!(reason(&failure(502, json!({}))), "github-error");
    assert_eq!(reason(&failure(418, json!({}))), "failed");
    assert_eq!(failure(404, json!({}))["status"], 404);
    // A body that is not JSON, and words that are long or hold control characters.
    let html = github::failure(&HttpResponse { status: 500, body: b"<html>oops</html>".to_vec() }, &ada());
    assert_eq!(reason(&html), "github-error");
    let long = failure(422, json!({ "message": format!("bad\n\u{1b}[31m{}", "x".repeat(5000)) }));
    assert!(message(&long).chars().count() < 400 && !message(&long).contains(['\n', '\u{1b}']), "{long}");
}

#[test]
fn a_request_that_got_no_answer_says_what_to_set_or_check() {
    let sandbox = "refused by the Papote sandbox: ";
    let unset = github::unanswered(&format!("{sandbox}the secret \"token\" has no value: the person has not set it"), true);
    assert_eq!(reason(&unset), "credentials");
    assert!(unset["message"].as_str().unwrap().contains("set it in the Git plugin's settings (Git token)"), "{unset}");
    let locked = github::unanswered(&format!("{sandbox}the secret \"token\" cannot be read: the secret store is locked; ask the person to unlock it"), true);
    assert_eq!(reason(&locked), "credentials");
    assert!(locked["message"].as_str().unwrap().contains("Unlock it"), "{locked}");
    let grant = github::unanswered(&format!("{sandbox}https://api.github.com:443 is not in the plugin's network grant"), false);
    assert_eq!(reason(&grant), "host-not-granted");
    assert!(grant["message"].as_str().unwrap().contains("network:https://api.github.com"), "{grant}");
    assert_eq!(reason(&github::unanswered(&format!("{sandbox}the person declined"), false)), "refused");
    assert_eq!(reason(&github::unanswered("the name api.github.com did not resolve", false)), "unreachable");
    assert_eq!(reason(&github::unanswered("the connection was refused", true)), "unreachable");
    assert_eq!(reason(&github::unanswered("the name api.github.com did not resolve", true)), "unreachable");
    // The request that opens it may have reached GitHub when its answer broke off: not
    // "unreachable", but may have been opened. A read just was not answered.
    for words in ["the answer broke off (LastOperationFailed(error))", "ConnectionTerminated", "the answer is larger than 4096 KiB"] {
        let broke = github::unanswered(words, true);
        assert_eq!(reason(&broke), "outcome-unknown", "{words}");
        assert!(broke["message"].as_str().unwrap().contains("may have been opened"), "{broke}");
        assert_eq!(reason(&github::unanswered(words, false)), "unreachable", "{words}");
    }
    // A pull request whose answer never came may be open: the read just tries again.
    let late = github::unanswered("it did not finish within 15 s", true);
    assert_eq!(reason(&late), "timeout");
    assert!(late["message"].as_str().unwrap().contains("may have been opened"), "{late}");
    assert!(!github::unanswered("it did not finish within 10 s", false)["message"].as_str().unwrap().contains("may have been opened"));
}

#[test]
fn githubs_answers_are_read_with_care() {
    let pull = Pull { title: "T", body: None, base: "main", head: "fix", draft: false, conversation: None };
    let local = "a".repeat(40);
    let ok = |body: Value| github::created(&HttpResponse { status: 201, body: body.to_string().into_bytes() }, &ada(), &pull, &local);
    let head = json!({ "ref": "fix", "sha": "A".repeat(40) });
    let made = ok(json!({ "number": 12, "html_url": "https://github.com/ada/x/pull/12", "draft": true, "base": { "ref": "trunk" }, "head": head })).unwrap();
    assert_eq!(
        made,
        json!({
            "ok": true, "number": 12, "url": "https://github.com/ada/x/pull/12", "repository": "ada/x", "base": "trunk", "head": "fix", "draft": true,
            "commit": local,
        })
    );
    // An address that is not github.com's is not passed on: the number makes the page's.
    let odd = ok(json!({ "number": 3, "html_url": "https://evil.example/ada/x/pull/3", "base": { "ref": "a b" }, "head": { "sha": local } })).unwrap();
    assert_eq!((odd["url"].as_str(), odd["base"].as_str(), odd["draft"].as_bool()), (Some("https://github.com/ada/x/pull/3"), Some("main"), Some(false)));
    assert_eq!(reason(&ok(json!({ "html_url": "https://github.com/ada/x/pull/3" })).unwrap_err()), "unexpected-answer");
    // A head at another commit, or none said: still opened, with the mismatch named.
    let other = ok(json!({ "number": 4, "head": { "ref": "fix", "sha": "b".repeat(40) } })).unwrap();
    assert_eq!((other["ok"].as_bool(), other["headCommit"].as_str()), (Some(true), Some("b".repeat(40).as_str())), "{other}");
    let warning = other["warning"].as_str().unwrap();
    assert!(warning.contains(&"b".repeat(40)) && warning.contains(&local) && warning.contains("branch fix"), "{warning}");
    for head in [json!({ "ref": "fix" }), json!({ "ref": "fix", "sha": "not a commit" })] {
        let unsaid = ok(json!({ "number": 5, "head": head })).unwrap();
        assert!(unsaid["ok"] == true && unsaid["headCommit"].is_null(), "{unsaid}");
        assert!(unsaid["warning"].as_str().unwrap().contains("does not say which commit"), "{unsaid}");
    }

    let read = |status: u16, body: Value| github::default_branch(&HttpResponse { status, body: body.to_string().into_bytes() }, &ada());
    assert_eq!(read(200, json!({ "default_branch": "trunk" })), Ok("trunk".to_owned()));
    assert_eq!(reason(&read(200, json!({ "default_branch": "" })).unwrap_err()), "unexpected-answer");
    assert_eq!(reason(&read(404, json!({ "message": "Not Found" })).unwrap_err()), "not-found");

    // The open pull request is named only when it is this head's into this base.
    let list = |status: u16, body: Value| github::open_pull(&HttpResponse { status, body: body.to_string().into_bytes() }, &ada(), "fix", "main");
    let pr = |head: Value, base: &str| json!([{ "number": 7, "html_url": "https://github.com/ada/x/pull/7", "head": head, "base": { "ref": base } }]);
    let page = Some((7, "https://github.com/ada/x/pull/7".to_owned()));
    assert_eq!(list(200, pr(json!({ "ref": "fix", "label": "ada:fix" }), "main")), page);
    assert_eq!(list(200, pr(json!({ "ref": "fix" }), "main")), page);
    assert_eq!(list(200, pr(json!({ "ref": "fix", "label": "ada:fix" }), "release")), None);
    assert_eq!(list(200, pr(json!({ "ref": "other", "label": "ada:other" }), "main")), None);
    assert_eq!(list(200, pr(json!({ "ref": "fix", "label": "bob:fix" }), "main")), None);
    assert_eq!(list(200, json!([{ "number": 7, "html_url": "https://github.com/ada/x/pull/7" }])), None);
    assert_eq!(list(200, json!([])), None);
    assert_eq!(list(403, pr(json!({ "ref": "fix" }), "main")), None);
}

#[test]
fn a_branch_with_no_upstream_is_pushed_then_opened_into_the_default_branch() {
    let lab = with_fix();
    let ws = lab.ws();
    let fix = sha(&lab, "fix");
    let (mut p, seen, runs) = rig(&lab, false, vec![answer(200, json!({ "default_branch": "main" })), opened(12, "main", "fix", false, &fix)]);
    let meta = json!({ "papote/conversation": { "id": "c_01ABC", "title": "Fix" } });
    let made = call_meta(&mut p, "create_pull_request", json!({ "title": " Fix the build ", "body": "Why." }), meta).unwrap();
    assert_eq!(
        made,
        json!({
            "ok": true, "number": 12, "url": "https://github.com/ada/x/pull/12", "repository": "ada/x",
            "base": "main", "head": "fix", "draft": false, "commit": fix, "pushed": true, "remote": "origin",
            "autoMerge": { "enabled": false, "reason": "not tried: GitHub's answer did not give the pull request's node id" },
        })
    );
    // Pushed as git.push does it: once, to origin, the upstream set, the token by reference.
    assert_eq!(sh(&bare(&lab), &["rev-parse", "fix"]), sh(&ws, &["rev-parse", "HEAD"]));
    assert_eq!((sh(&ws, &["config", "branch.fix.remote"]), sh(&ws, &["config", "branch.fix.merge"])), ("origin".to_owned(), "refs/heads/fix".to_owned()));
    let runs = runs.borrow();
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert!(runs[0].token && runs[0].args.contains(&"-u".to_owned()) && runs[0].args.contains(&"refs/heads/fix:refs/heads/fix".to_owned()), "{runs:?}");
    assert!(runs[0].args.iter().all(|a| !a.starts_with('+') && a != "--force" && a != "-f"), "{runs:?}");
    // GitHub was asked for the default branch, then for the pull request.
    let seen = seen.borrow();
    let urls: Vec<&str> = seen.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(urls, ["https://api.github.com/repos/ada/x", "https://api.github.com/repos/ada/x/pulls"]);
    assert_eq!(
        seen[1].json,
        Some(json!({ "title": "Fix the build", "head": "fix", "base": "main", "draft": false, "body": "Why.\n\nPapote-Conversation: c_01ABC" }))
    );
    assert!(seen.iter().all(|r| r.headers.iter().any(|(n, v)| n == "Authorization" && v == "Bearer secret:git/token")));
    // The views read again: the branch has an upstream now.
    assert_eq!((notices(&mut p, "changes"), notices(&mut p, "branch")), (1, 1));
}

#[test]
fn a_branch_already_on_the_remote_is_not_pushed_again_and_a_given_base_is_not_asked_for() {
    let lab = with_fix();
    let ws = lab.ws();
    let fix = sha(&lab, "fix");
    // GitHub answers the second pull request at the first commit: said, not hidden.
    let (mut p, seen, runs) = rig(&lab, false, vec![opened(3, "main", "fix", true, &fix), opened(4, "main", "fix", false, &fix)]);
    assert_eq!(handler(&mut p, "push", json!({ "setUpstream": true })).unwrap()["ok"], true);
    runs.borrow_mut().clear();
    let before = (notices(&mut p, "changes"), notices(&mut p, "branch"));
    // From a detached HEAD too, when the branch is named.
    sh(&ws, &["switch", "-q", "--detach", "main"]);
    let made = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main", "head": "fix", "draft": true })).unwrap();
    assert_eq!((made["number"].as_u64(), made["draft"].as_bool(), made["pushed"].as_bool()), (Some(3), Some(true), Some(false)), "{made}");
    assert!(made.get("warning").is_none(), "{made}");
    // The remote was asked, with the token by reference, and nothing was pushed.
    let listed = |runs: &Runs, at: usize| runs.borrow()[at].args.iter().any(|a| a == "ls-remote");
    assert_eq!(runs.borrow().len(), 1, "{:?}", runs.borrow());
    assert!(listed(&runs, 0) && runs.borrow()[0].token && runs.borrow()[0].args.contains(&"refs/heads/fix".to_owned()), "{:?}", runs.borrow());
    assert_eq!(seen.borrow().len(), 1);
    assert_eq!(seen.borrow()[0].json, Some(json!({ "title": "Fix", "head": "fix", "base": "main", "draft": true })));
    assert_eq!((notices(&mut p, "changes"), notices(&mut p, "branch")), before, "nothing changed in the repository");

    // A commit the remote lacks is pushed first, to the upstream, which is not set again.
    runs.borrow_mut().clear();
    sh(&ws, &["switch", "-q", "fix"]);
    commit(&ws, "a.txt", "fixed more\n", "More");
    let made = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap();
    assert_eq!((made["number"].as_u64(), made["pushed"].as_bool()), (Some(4), Some(true)), "{made}");
    assert_eq!(runs.borrow().len(), 2);
    assert!(listed(&runs, 0) && !listed(&runs, 1), "{:?}", runs.borrow());
    assert!(!runs.borrow()[1].args.contains(&"-u".to_owned()), "{:?}", runs.borrow());
    assert_eq!(sh(&bare(&lab), &["rev-parse", "fix"]), sh(&ws, &["rev-parse", "HEAD"]));
    assert_eq!((made["commit"].as_str(), made["headCommit"].as_str()), (Some(sha(&lab, "fix").as_str()), Some(fix.as_str())), "{made}");
    assert!(made["warning"].as_str().unwrap().contains(&fix), "{made}");
}

#[test]
fn a_token_github_does_not_accept_is_found_out_before_anything_is_pushed() {
    let lab = with_fix();
    let unset = Err("refused by the Papote sandbox: the secret \"token\" has no value: the person has not set it".to_owned());
    let (mut p, seen, runs) = rig(&lab, false, vec![answer(401, json!({ "message": "Bad credentials" })), unset]);
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix" })).unwrap_err();
    assert!(error.starts_with("credentials:") && error.contains("pull requests: write"), "{error}");
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix" })).unwrap_err();
    assert!(error.starts_with("credentials: the Git token is not set"), "{error}");
    assert_eq!(seen.borrow().len(), 2);
    assert!(runs.borrow().is_empty(), "nothing was pushed: {:?}", runs.borrow());
    assert_eq!(sh(&bare(&lab), &["branch", "--list", "fix"]), "");
    assert_eq!(notices(&mut p, "changes"), 0);
}

#[test]
fn what_cannot_be_a_pull_request_is_refused_before_github_or_the_remote_is_asked() {
    let lab = with_fix();
    let ws = lab.ws();
    let (mut p, seen, runs) = rig(&lab, false, Vec::new());
    let refused = |p: &mut Rig, arguments: Value| call(p, "create_pull_request", arguments).unwrap_err();
    assert!(refused(&mut p, json!({})).contains("title"));
    assert!(refused(&mut p, json!({ "title": "  " })).starts_with("empty-title:"));
    assert!(refused(&mut p, json!({ "title": "One\nTwo" })).starts_with("invalid-title:"));
    assert!(refused(&mut p, json!({ "title": "T", "force": true })).contains("unknown argument \"force\""));
    assert!(refused(&mut p, json!({ "title": "T", "draft": "yes" })).contains("draft"));
    assert!(refused(&mut p, json!({ "title": "T", "base": "--x" })).starts_with("invalid-base:"));
    assert!(refused(&mut p, json!({ "title": "T", "head": "ghost" })).starts_with("not-found:"));
    assert!(refused(&mut p, json!({ "title": "T", "head": "--delete" })).starts_with("invalid-name:"));
    assert!(refused(&mut p, json!({ "title": "T", "base": "fix" })).starts_with("same-branch:"));
    // A remote that is not github.com over https: another host, ssh, a local folder.
    for url in ["https://gitlab.com/ada/x.git", "git@github.com:ada/x.git", "../bare.git"] {
        sh(&ws, &["remote", "set-url", "origin", url]);
        let error = refused(&mut p, json!({ "title": "T", "base": "main" }));
        assert!(error.starts_with("not-github:") && error.contains("only on github.com"), "{url}: {error}");
    }
    // One that pushes to a fork.
    sh(&ws, &["remote", "set-url", "origin", "https://github.com/ada/x.git"]);
    sh(&ws, &["remote", "set-url", "--push", "origin", "https://github.com/bob/x.git"]);
    assert!(refused(&mut p, json!({ "title": "T", "base": "main" })).starts_with("two-repositories:"));
    sh(&ws, &["remote", "remove", "origin"]);
    assert!(refused(&mut p, json!({ "title": "T", "base": "main" })).starts_with("no-remote:"));
    sh(&ws, &["switch", "-q", "--detach"]);
    let error = refused(&mut p, json!({ "title": "T" }));
    assert!(error.starts_with("detached:") && error.contains("(head)"), "{error}");
    assert!(seen.borrow().is_empty() && runs.borrow().is_empty(), "{:?} {:?}", seen.borrow(), runs.borrow());
}

#[test]
fn a_pull_request_open_already_is_named_with_its_page_and_the_push_is_said() {
    let lab = with_fix();
    let exists = json!({ "message": "Validation Failed", "errors": [{ "resource": "PullRequest", "code": "custom", "message": "A pull request already exists for ada:fix." }] });
    let listed = |base: &str| json!([{ "number": 7, "html_url": "https://github.com/ada/x/pull/7", "head": { "ref": "fix", "label": "ada:fix" }, "base": { "ref": base } }]);
    // Each call: the POST's answer, then the list's.
    let answers = vec![
        answer(422, exists.clone()),
        answer(200, listed("main")),
        answer(422, exists.clone()),
        answer(422, exists.clone()),
        answer(422, exists),
        answer(200, listed("release")),
    ];
    let (mut p, seen, _) = rig(&lab, false, answers);
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap_err();
    assert!(error.starts_with("exists:") && error.contains("https://github.com/ada/x/pull/7"), "{error}");
    assert!(error.contains("fix was pushed to origin"), "{error}");
    assert_eq!(seen.borrow()[1].url, "https://api.github.com/repos/ada/x/pulls?head=ada%3Afix&base=main&state=open&per_page=1");
    // The push went although GitHub then refused: the views read again.
    assert_eq!((notices(&mut p, "changes"), notices(&mut p, "branch")), (1, 1));
    // When GitHub does not say which one, the refusal goes without its page; nothing to push now.
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap_err();
    assert!(error.starts_with("exists:") && !error.contains("/pull/") && !error.contains("was pushed"), "{error}");
    // Nor when the one it lists goes into another base.
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap_err();
    assert!(error.starts_with("exists:") && !error.contains("/pull/"), "{error}");
}

#[test]
fn a_push_that_is_refused_is_the_tools_refusal_and_github_is_not_asked_to_open_anything() {
    let lab = with_fix();
    // The https URL resolves to a folder: the push's own options stop it, as for git.push.
    let (mut p, seen, runs) = rig(&lab, true, Vec::new());
    let error = call(&mut p, "create_pull_request", json!({ "title": "Fix", "base": "main" })).unwrap_err();
    assert!(error.contains("transport 'file' not allowed"), "{error}");
    assert!(!runs.borrow().is_empty() && seen.borrow().is_empty());
    assert_eq!(notices(&mut p, "changes"), 0);
}
