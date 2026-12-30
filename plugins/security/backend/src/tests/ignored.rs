//! The folders git ignores (`jobs/ignored.rs`): the scanners that walk the workspace folder do not
//! read them. Trivy skips them; a container does not see them (the Docker plugin's `hide`); Semgrep
//! in Docker reads a copy of what git lists (the image's `papote-semgrep`).

use serde_json::{Value, json};

use super::docker::FakeDocker;
use super::inspection::{ran, slow_plugin_with};
use super::{Lab, call, commit_all, plugin_docker, plugin_with, printed, repo, run_scanner, scan_state, tick, write};
use crate::container::DOCKERFILE;

/// What each scanner prints: a SARIF report with nothing found.
const EMPTY: &str = r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"scanner","rules":[]}},"results":[]}]}"#;

/// The ignored folders of [`ignoring`], as Security names them: the shallowest first.
const HIDDEN: [&str; 3] = ["target", ".papote/work", "web/node_modules"];

/// A repository whose `.gitignore` covers build output, dependencies and agents' worktrees, each
/// holding a file, and an ignored file, which is not a folder. `.papote` and `web` hold a tracked
/// file, else git would name them whole.
fn ignoring() -> Lab {
    let lab = repo();
    write(&lab, ".gitignore", "target/\n.papote/work/\nnode_modules/\n*.log\n");
    write(&lab, ".papote/wiki.json", "{}\n");
    write(&lab, "web/index.js", "\n");
    commit_all(&lab);
    for file in ["target/debug/out.bin", ".papote/work/agent/src/a.rs", "web/node_modules/p/index.js", "build.log"] {
        write(&lab, file, "x\n");
    }
    lab
}

fn run_all(p: &mut papote_plugin_sdk::Server<crate::plugin::SecurityPlugin>) -> Value {
    call(p, "run_all", json!({ "history": false })).unwrap();
    for _ in 0..12 {
        tick(p);
    }
    call(p, "scan", json!({ "history": false })).unwrap()
}

fn skip_dirs(argv: &[&str]) -> String {
    let at = argv.iter().position(|arg| *arg == "--skip-dirs").expect("--skip-dirs");
    argv[at + 1].to_owned()
}

#[test]
fn in_docker_the_scanners_that_walk_the_folder_do_not_see_what_git_ignores() {
    let lab = ignoring();
    let docker = FakeDocker::ready().prints("gitleaks", printed(EMPTY)).prints("trivy", printed(EMPTY)).prints("papote-semgrep", printed(EMPTY));
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "gitleaks": true, "trivyConfig": true, "semgrep": true }), &[], docker);

    let after = run_all(&mut p);

    assert!(spawned.borrow().is_empty(), "no program started here");
    for id in ["gitleaks", "trivyConfig", "semgrep"] {
        assert_eq!(scan_state(&after, id)["state"], "done", "{id}: {after}");
    }
    let runs: Vec<Value> = fake.borrow().of("run").into_iter().cloned().collect();
    let run = |program: &str, first: &str| -> Value {
        runs.iter().find(|run| run["argv"][0] == program && run["argv"][1] == first).unwrap_or_else(|| panic!("{program} {first}: {runs:?}")).clone()
    };
    assert_eq!(run("gitleaks", "git").get("hide"), None, "the history reads .git, which git never ignores");
    for (program, first) in [("gitleaks", "dir"), ("trivy", "config"), ("papote-semgrep", "scan")] {
        assert_eq!(run(program, first)["hide"], json!(HIDDEN), "{program}");
    }
    let trivy = run("trivy", "config");
    let argv: Vec<&str> = trivy["argv"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(skip_dirs(&argv), "**/node_modules,**/target,**/dist,**/.git,target,.papote/work,web/node_modules");
    // Semgrep's container starts the image's copy of it, in /src, with the same arguments.
    let semgrep = run("papote-semgrep", "scan");
    assert_eq!(semgrep["workdir"], "/src");
    assert_eq!(semgrep["argv"].as_array().unwrap().last().unwrap(), ".");
}

#[test]
fn here_trivy_skips_what_git_ignores_and_semgrep_is_the_program_itself() {
    let lab = ignoring();
    let (mut p, spawned) = plugin_with(&lab, json!({ "trivyConfig": true, "semgrep": true }), &[("trivy", printed(EMPTY)), ("semgrep", printed(EMPTY))]);

    let after = run_all(&mut p);

    assert_eq!(scan_state(&after, "trivyConfig")["state"], "done", "{after}");
    let calls = spawned.borrow();
    let trivy = calls.iter().find(|spawn| spawn.program == "trivy").unwrap();
    let argv: Vec<&str> = trivy.args.iter().map(String::as_str).collect();
    assert_eq!(skip_dirs(&argv), "**/node_modules,**/target,**/dist,**/.git,target,.papote/work,web/node_modules");
    assert!(calls.iter().any(|spawn| spawn.program == "semgrep"), "semgrep runs here as itself: it reads .gitignore through git");
}

#[test]
fn trivy_gets_ninety_percent_of_the_scanners_time_limit_and_skips_build_folders() {
    let lab = repo();
    let (mut p, spawned) = plugin_with(&lab, json!({ "trivyConfig": true, "trivyConfigTimeout": 10 }), &[("trivy", printed("{}"))]);

    run_scanner(&mut p, "trivyConfig");

    let calls = spawned.borrow();
    let args = &calls[0].args;
    assert!(args.windows(2).any(|w| w == ["--timeout", "540s"]), "{args:?}");
    assert!(args.windows(2).any(|w| w == ["--skip-dirs", "**/node_modules,**/target,**/dist,**/.git"]), "nothing ignored, nothing more: {args:?}");
    assert_eq!(args.last().map(String::as_str), Some("."));
}

#[test]
fn without_an_ignored_folder_nothing_is_hidden() {
    let lab = repo();
    let docker = FakeDocker::ready().prints("papote-semgrep", printed(EMPTY));
    let (mut p, _, fake) = plugin_docker(&lab, json!({ "semgrep": true }), &[], docker);

    let after = run_all(&mut p);

    assert_eq!(scan_state(&after, "semgrep")["state"], "done", "{after}");
    assert_eq!(fake.borrow().of("run")[0].get("hide"), None);
}

/// A repository with a new folder, untracked, that holds a file git reads and dependencies it
/// ignores (`ls-files --directory` names none of them), and an `out/` whose files are each ignored
/// (`status` names its subfolder, `ls-files` the folder).
fn mixed() -> Lab {
    let lab = repo();
    write(&lab, ".gitignore", "node_modules/\nout/*\n");
    commit_all(&lab);
    for file in ["new/src/a.js", "new/node_modules/p/i.js", "new/deep/er/node_modules/q/j.js", "out/a.txt", "out/sub/b.txt"] {
        write(&lab, file, "x\n");
    }
    lab
}

#[test]
fn an_ignored_folder_in_an_untracked_one_that_holds_other_files_is_skipped_too() {
    let lab = mixed();
    let (mut p, spawned) = plugin_with(&lab, json!({ "trivyConfig": true }), &[("trivy", printed(EMPTY))]);

    let after = run_scanner(&mut p, "trivyConfig");

    assert_eq!(scan_state(&after, "trivyConfig")["state"], "done", "{after}");
    let calls = spawned.borrow();
    let argv: Vec<&str> = calls[0].args.iter().map(String::as_str).collect();
    assert_eq!(skip_dirs(&argv), "**/node_modules,**/target,**/dist,**/.git,out,new/node_modules,new/deep/er/node_modules", "out/sub is in out");
}

#[test]
fn a_listing_that_fails_leaves_the_other_ones_folders_and_a_note() {
    let only_ls_files = "**/node_modules,**/target,**/dist,**/.git,out";
    let only_status = "**/node_modules,**/target,**/dist,**/.git,new/node_modules,out/sub,new/deep/er/node_modules";
    let status = |args: &[String]| ran(args, "--ignored=matching");
    let ls_files = |args: &[String]| ran(args, "--no-empty-directory");
    for (slow, skipped) in [(status as fn(&[String]) -> bool, only_ls_files), (ls_files, only_status)] {
        let lab = mixed();
        let (mut p, _, spawned) = slow_plugin_with(&lab, 1, slow, json!({ "trivyConfig": true }), &[("trivy", printed(EMPTY))]);

        let after = run_scanner(&mut p, "trivyConfig");

        assert_eq!(scan_state(&after, "trivyConfig")["state"], "done", "the scan ran all the same: {after}");
        let calls = spawned.borrow();
        let argv: Vec<&str> = calls[0].args.iter().map(String::as_str).collect();
        assert_eq!(skip_dirs(&argv), skipped);
        let notes = after["notes"].to_string();
        assert!(notes.contains("Security could not list every folder git ignores") && notes.contains("took longer"), "{notes}");
    }
}

/// What the containers of Gitleaks's files and of Semgrep were given, run in Docker on `lab`.
fn gitleaks_and_semgrep(lab: &Lab) -> (Value, Value) {
    let docker = FakeDocker::ready().prints("gitleaks", printed(EMPTY)).prints("papote-semgrep", printed(EMPTY));
    let (mut p, _, fake) = plugin_docker(lab, json!({ "gitleaks": true, "semgrep": true }), &[], docker);
    let after = run_all(&mut p);
    assert_eq!(scan_state(&after, "semgrep")["state"], "done", "{after}");
    let runs: Vec<Value> = fake.borrow().of("run").into_iter().cloned().collect();
    let run = |program: &str, first: &str| -> Value {
        runs.iter().find(|run| run["argv"][0] == program && run["argv"][1] == first).unwrap_or_else(|| panic!("{program} {first}: {runs:?}")).clone()
    };
    (run("gitleaks", "dir"), run("papote-semgrep", "scan"))
}

fn semgrep_config(run: &Value) -> String {
    let argv: Vec<&str> = run["argv"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    argv[argv.iter().position(|arg| *arg == "--config").expect("--config") + 1].to_owned()
}

#[test]
fn semgrep_in_docker_sees_the_projects_rules_folder_though_git_ignores_it() {
    // The whole folder ignored; then a tracked folder with an ignored subfolder.
    for (ignore, rules, hidden) in [(".semgrep/", ".semgrep/rules.yml", ".semgrep"), (".semgrep/local/", ".semgrep/local/mine.yml", ".semgrep/local")] {
        let lab = repo();
        write(&lab, ".gitignore", &format!("{ignore}\nnode_modules/\n"));
        write(&lab, "web/index.js", "\n");
        write(&lab, ".semgrep/shared.yml", "rules: []\n");
        commit_all(&lab);
        write(&lab, rules, "rules: []\n");
        write(&lab, "web/node_modules/p/index.js", "x\n");

        let (gitleaks, semgrep) = gitleaks_and_semgrep(&lab);

        assert_eq!(gitleaks["hide"], json!([hidden, "web/node_modules"]), "the other scanners do not see it");
        assert_eq!(semgrep["hide"], json!(["web/node_modules"]), "{ignore}");
        assert_eq!(semgrep_config(&semgrep), ".semgrep");
    }
}

#[test]
fn an_ignored_semgrep_yml_is_the_config_semgrep_gets() {
    let lab = repo();
    write(&lab, ".gitignore", ".semgrep.yml\nnode_modules/\n");
    write(&lab, "web/index.js", "\n");
    commit_all(&lab);
    write(&lab, ".semgrep.yml", "rules: []\n");
    write(&lab, "web/node_modules/p/index.js", "x\n");

    let (_, semgrep) = gitleaks_and_semgrep(&lab);

    assert_eq!(semgrep_config(&semgrep), ".semgrep.yml");
    assert_eq!(semgrep["hide"], json!(["web/node_modules"]));
}

#[test]
fn the_image_runs_semgrep_on_a_copy_of_what_git_lists() {
    let script = DOCKERFILE.split("> /usr/local/bin/papote-semgrep").next().unwrap();
    let script = &script[script.rfind("RUN printf").expect("the script is written with printf")..];
    let listed = script.find("'  git -C /src ls-files -z --cached --others --exclude-standard > \"$list\"'").unwrap_or_else(|| panic!("{script}"));
    // The project's rules are copied even when git ignores them: Semgrep's `--config` names them.
    let rules = script
        .find("'  git -C /src ls-files -z --others --ignored --exclude-standard -- .semgrep.yml .semgrep >> \"$list\"'")
        .unwrap_or_else(|| panic!("{script}"));
    let tar = script.find("'  tar -C /src").unwrap_or_else(|| panic!("{script}"));
    assert!(listed < rules && rules < tar, "{script}");
    assert!(script.contains("'cd \"$copy\"'") && script.trim_end().ends_with("'exec semgrep \"$@\"' \\"), "{script}");
    let chmod = DOCKERFILE.find("chmod 0755 /usr/local/bin/papote-semgrep").unwrap();
    assert!(chmod < DOCKERFILE.find("USER scanner").unwrap(), "written as root, before the user switches");
}
