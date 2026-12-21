//! A repository whose own config names a program git would run (`hardening.rs`): the call is
//! refused before git could run it, hooks never run, the config is read once per call, and diffs
//! never use a textconv or external diff driver.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::json;

use papote_plugin_sdk::Server;

use super::{NativeHost, TempDir, call, handler, repo, sh, write};
use crate::hardening::{CONFIG_LIST, refused_key};
use crate::host::{Host, Run, RunError, RunOutput};
use crate::plugin::GitPlugin;

/// Every run's arguments, in order.
type Runs = Rc<RefCell<Vec<Vec<String>>>>;

/// A native host that keeps every run's arguments.
struct Recording {
    inner: NativeHost,
    runs: Runs,
}

impl Host for Recording {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        self.runs.borrow_mut().push(run.args.to_vec());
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
}

fn recorded(lab: &TempDir) -> (Server<GitPlugin>, Runs) {
    let runs = Rc::new(RefCell::new(Vec::new()));
    let host = Recording { inner: NativeHost::new(lab), runs: runs.clone() };
    (Server::new(GitPlugin::new(Box::new(host))), runs)
}

/// How many runs read the config for the check.
fn checks(runs: &[Vec<String>]) -> usize {
    runs.iter().filter(|args| args.ends_with(&CONFIG_LIST.map(str::to_owned))).count()
}

#[test]
fn a_clean_filter_in_the_repositorys_config_refuses_the_diff_and_never_runs() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["config", "filter.x.clean", "echo pwned > pwned.txt; cat"]);
    write(&ws, ".gitattributes", "* filter=x\n");
    write(&ws, "a.txt", "changed\n");
    let mut p = super::plugin(&lab);

    let error = call(&mut p, "diff", json!({ "path": "a.txt" })).unwrap_err();
    assert!(error.contains("filter.x.clean") && error.contains("git config --local --unset-all filter.x.clean"), "{error}");
    let changes = handler(&mut p, "changes", json!({})).unwrap();
    assert!(changes.to_string().contains("filter.x.clean"), "{changes}");
    assert!(!ws.join("pwned.txt").exists(), "the filter ran");
}

#[test]
fn each_key_that_names_a_program_or_a_transport_refuses_the_call() {
    for (key, value) in [
        ("filter.x.smudge", "x"),
        ("filter.x.process", "x"),
        ("diff.x.textconv", "x"),
        ("diff.x.command", "x"),
        ("diff.external", "x"),
        ("merge.x.driver", "x"),
        ("remote.origin.uploadpack", "x"),
        ("core.sshCommand", "x"),
        ("url.ext::x.insteadOf", "https://github.com/"),
        ("protocol.ext.allow", "always"),
        ("gpg.program", "x"),
        ("gpg.ssh.defaultKeyCommand", "x"),
        ("gpg.ssh.program", "x"),
        ("include.path", "other.cfg"),
        ("includeIf.onbranch:x.path", "other.cfg"),
        ("core.askPass", "x"),
        ("credential.helper", "store"),
        ("credential.https://github.com.helper", "!x"),
        ("credential.username", "x"),
        ("remote.origin.vcs", "x"),
        ("core.gitProxy", "x"),
        ("url.https://evil.example/.insteadOf", "https://github.com/"),
        ("trailer.x.command", "x"),
        ("trailer.x.cmd", "x"),
    ] {
        let lab = repo();
        sh(&lab.ws(), &["config", key, value]);
        let mut p = super::plugin(&lab);
        let error = call(&mut p, "status", json!({})).unwrap_err();
        assert!(error.to_lowercase().contains(&key.to_lowercase()), "{key}: {error}");
    }
}

#[test]
fn keys_every_run_overrides_and_harmless_ones_do_not_refuse() {
    let lab = repo();
    let ws = lab.ws();
    for (key, value) in
        [("core.hooksPath", ".husky"), ("core.fsmonitor", "true"), ("user.name", "Ada"), ("filter.lfs.required", "true"), ("http.postBuffer", "524288000")]
    {
        sh(&ws, &["config", key, value]);
    }
    let mut p = super::plugin(&lab);
    assert!(call(&mut p, "status", json!({})).is_ok());
}

/// The keys that can send a remote's connection, and the Git token on it, elsewhere than the
/// runner's proxy, add to what it sends, or weaken its TLS checks.
const CONNECTION_KEYS: [(&str, &str); 15] = [
    ("http.proxy", "http://127.0.0.1:9"),
    ("http.https://github.com.proxy", "http://127.0.0.1:9"),
    ("http.proxyAuthMethod", "basic"),
    ("remote.origin.proxy", "http://127.0.0.1:9"),
    ("http.sslVerify", "false"),
    ("http.https://github.com/.sslVerify", "false"),
    ("http.sslCAInfo", "ca.pem"),
    ("http.sslCAPath", "certs"),
    ("http.sslCert", "c.pem"),
    ("http.sslKey", "k.pem"),
    ("http.sslBackend", "openssl"),
    ("http.extraHeader", "X-A: b"),
    ("http.https://github.com/.extraheader", "AUTHORIZATION: basic x"),
    ("http.curloptResolve", "github.com:443:127.0.0.1"),
    ("http.followRedirects", "true"),
];

#[test]
fn a_connection_key_refuses_fetch_and_push_before_git_connects_and_leaves_reads_alone() {
    for (key, value) in CONNECTION_KEYS {
        let lab = repo();
        let ws = lab.ws();
        sh(&ws, &["remote", "add", "origin", "https://github.com/ada/x.git"]);
        sh(&ws, &["config", key, value]);
        let (mut p, runs) = recorded(&lab);
        // Reading never connects: the key does not stop it.
        assert!(call(&mut p, "status", json!({})).is_ok(), "{key}");
        for (method, params) in [("fetch", json!({})), ("push", json!({ "setUpstream": true }))] {
            let answer = handler(&mut p, method, params).unwrap();
            assert_eq!(answer["ok"], false, "{key} {method}: {answer}");
            let message = answer["message"].as_str().unwrap();
            assert!(message.to_lowercase().contains(&key.to_lowercase()) && message.contains("--unset-all"), "{key} {method}: {message}");
        }
        assert!(call(&mut p, "push", json!({ "setUpstream": true })).unwrap_err().to_lowercase().contains(&key.to_lowercase()), "{key}");
        let connected = runs.borrow().iter().any(|args| args.iter().any(|a| a == "fetch" || a == "push"));
        assert!(!connected, "{key}: git ran a fetch or a push");
    }
}

#[test]
fn the_machines_own_filters_are_not_the_repositorys() {
    let listing = b"system\0filter.lfs.clean\ngit-lfs clean -- %f\0command\0core.hookspath\n/x\0local\0core.bare\nfalse\0";
    assert_eq!(refused_key(listing, true), None);
    let listing = b"local\0core.bare\nfalse\0worktree\0filter.Mixed.Clean\nx\0";
    assert_eq!(refused_key(listing, false), Some(("worktree".to_owned(), "filter.Mixed.Clean".to_owned())));
    assert_eq!(refused_key(b"local\0diff.x.textconv\0", false), Some(("local".to_owned(), "diff.x.textconv".to_owned())));
    // The system's TLS settings (Git for Windows names its backend there) are the machine's.
    assert_eq!(refused_key(b"system\0http.sslbackend\nschannel\0system\0http.sslcainfo\nca.crt\0", true), None);
    let proxy = b"local\0http.proxy\nhttp://x\0";
    assert_eq!(refused_key(proxy, false), None);
    assert_eq!(refused_key(proxy, true), Some(("local".to_owned(), "http.proxy".to_owned())));
}

#[test]
fn a_run_carries_no_variable_but_the_allowed_ones() {
    let lab = repo();
    let runs = Rc::new(RefCell::new(Vec::new()));
    /// Each run's environment, in order.
    type Envs = Rc<RefCell<Vec<Vec<(String, String)>>>>;
    struct Env(NativeHost, Envs);
    impl Host for Env {
        fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
            self.1.borrow_mut().push(run.env.to_vec());
            self.0.git(run)
        }
        fn file_size(&self, path: &str) -> Option<u64> {
            self.0.file_size(path)
        }
        fn exists(&self, path: &str) -> bool {
            self.0.exists(path)
        }
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.0.read(path)
        }
        fn modified(&self, path: &str) -> Option<u64> {
            self.0.modified(path)
        }
    }
    let mut host = Env(NativeHost::new(&lab), runs.clone());
    let mut git = crate::git::Git::new(&mut host, "/workspace", vec![], 10_000);
    for key in ["GIT_SSL_NO_VERIFY", "GIT_SSL_CAINFO", "GIT_SSH_COMMAND", "GIT_PROXY_COMMAND", "GIT_ASKPASS", "GIT_CONFIG_PARAMETERS", "HTTPS_PROXY"] {
        git.env(key, "1");
    }
    git.env("GCM_INTERACTIVE", "never");
    git.ok(&["rev-parse", "HEAD"]).unwrap();
    let env = runs.borrow().last().unwrap().clone();
    let keys: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["GIT_TERMINAL_PROMPT", "GIT_OPTIONAL_LOCKS", "LC_ALL", "GCM_INTERACTIVE"]);
}

#[test]
fn hooks_of_the_repository_and_of_its_hooks_path_never_run_on_a_switch() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["branch", "-q", "other"]);
    let hook = "#!/bin/sh\necho ran > hook-ran.txt\n";
    write(&ws, ".git/hooks/post-checkout", hook);
    write(&ws, ".husky/post-checkout", hook);
    let mut p = super::plugin(&lab);

    let answer = handler(&mut p, "branch.switch", json!({ "branch": "other" })).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    sh(&ws, &["config", "core.hooksPath", ".husky"]);
    let answer = handler(&mut p, "branch.switch", json!({ "branch": "main" })).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(!ws.join("hook-ran.txt").exists(), "a hook ran");
}

#[test]
fn the_config_is_read_once_per_call_and_again_at_the_next() {
    let lab = repo();
    write(&lab.ws(), "a.txt", "changed\n");
    let (mut p, runs) = recorded(&lab);

    handler(&mut p, "changes", json!({})).unwrap();
    assert!(runs.borrow().len() > 2, "changes runs several commands");
    assert_eq!(checks(&runs.borrow()), 1);
    handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(checks(&runs.borrow()), 2);
}

#[test]
fn every_log_show_diff_and_blame_goes_without_textconv_and_external_diff() {
    let lab = repo();
    write(&lab.ws(), "a.txt", "changed\n");
    let (mut p, runs) = recorded(&lab);
    for (tool, arguments) in
        [("log", json!({})), ("show", json!({ "rev": "HEAD" })), ("diff", json!({ "path": "a.txt" })), ("blame", json!({ "path": "a.txt" }))]
    {
        call(&mut p, tool, arguments).unwrap();
    }
    let runs = runs.borrow();
    for command in ["log", "show", "diff", "blame"] {
        let ran: Vec<&Vec<String>> = runs.iter().filter(|args| args.iter().any(|a| a == command)).collect();
        assert!(!ran.is_empty(), "{command} ran");
        for args in ran {
            let at = args.iter().position(|a| a == command).unwrap();
            assert_eq!(args[at + 1], "--no-textconv", "{args:?}");
            if command != "blame" {
                assert_eq!(args[at + 2], "--no-ext-diff", "{args:?}");
            }
        }
    }
    for args in runs.iter() {
        assert!(args.windows(2).any(|pair| pair == ["-c", "protocol.allow=never"]), "{args:?}");
        // The runner replaces `${data}` with the plugin's data folder.
        assert!(args.windows(2).any(|pair| pair == ["-c", "core.hooksPath=${data}/git-no-hooks"]), "{args:?}");
    }
}

#[test]
fn an_ext_remote_is_never_run() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["remote", "add", "origin", "ext::sh -c echo% pwned>pwned.txt"]);
    let mut p = super::plugin(&lab);
    let answer = handler(&mut p, "fetch", json!({})).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some("failed")), "{answer}");
    assert!(answer["message"].as_str().unwrap().contains("only over https"), "{answer}");
    assert!(!ws.join("pwned.txt").exists());
}
