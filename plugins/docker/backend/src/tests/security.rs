//! The slot `security.container`: each op, and each refusal the handler enforces by itself.

use serde_json::json;

use super::*;

pub(super) const TAG: &str = "papote-security-scanners:0123456789abcdef";

pub(super) fn call(setup: &mut Setup, args: Value) -> Result<Value, String> {
    // The first run sweeps leftover scanner containers: none, unless a test answered `docker ps`.
    if args["op"] == "run" && !setup.answers.lock().unwrap().contains_key("docker ps") {
        setup.on("docker ps", Ok((0, "", "")));
    }
    setup.call("security_container", json!({ "workspace": WS, "slot": "security.container", "args": args }))
}

pub(super) fn run_args(extra: Value) -> Value {
    let mut args = json!({ "op": "run", "tag": TAG, "argv": ["gitleaks", "detect"], "network": false, "timeoutMs": 60_000 });
    for (key, value) in extra.as_object().unwrap() {
        args[key] = value.clone();
    }
    args
}

pub(super) fn started(setup: &Setup) -> Vec<(Run, Vec<u8>)> {
    setup.started.lock().unwrap().clone()
}

fn ended(stdout: &[u8], stderr: &[u8]) -> Ended {
    Ended { exit_code: Some(0), stdout: stdout.to_vec(), stderr: stderr.to_vec(), ..Ended::default() }
}

#[test]
fn only_the_slot_security_container_is_answered() {
    let mut setup = Setup::new(&[]);
    for slot in ["security.other", "files.save", ""] {
        let params = json!({ "workspace": WS, "slot": slot, "args": { "op": "probe" } });
        assert!(setup.call("security_container", params).is_err(), "{slot}");
    }
    assert!(setup.call("security_container", json!({ "args": { "op": "probe" } })).is_err());
    assert!(call(&mut setup, json!({ "op": "pull" })).unwrap_err().contains("unknown op"));
    assert!(setup.runs.lock().unwrap().is_empty() && started(&setup).is_empty());
}

#[test]
fn probe_says_whether_the_engine_answers() {
    let mut setup = Setup::new(&[]);
    setup.on("docker version", Ok((0, "27.3.1\n", "")));
    assert_eq!(call(&mut setup, json!({ "op": "probe" })).unwrap(), json!({ "available": true, "version": "27.3.1" }));
    assert_eq!(setup.runs.lock().unwrap()[0].args, ["version", "--format", "{{.Server.Version}}"]);
    assert!(setup.runs.lock().unwrap()[0].timeout_ms <= 4_000);

    let mut setup = Setup::new(&[]);
    setup.on("docker version", Ok((1, "", "Cannot connect to the Docker daemon at unix:///var/run/docker.sock")));
    let answer = call(&mut setup, json!({ "op": "probe" })).unwrap();
    assert_eq!(answer["available"], false);
    assert!(answer["why"].as_str().unwrap().contains("not running"));

    let mut setup = Setup::new(&[]);
    setup.plugin.settings = json!({ "command": "podman" });
    setup.on("podman version", Ok((0, "5.2.0", "")));
    assert_eq!(call(&mut setup, json!({ "op": "probe" })).unwrap()["version"], "5.2.0");
    setup.plugin.settings = json!({ "command": "sh" });
    assert_eq!(call(&mut setup, json!({ "op": "probe" })).unwrap()["available"], false);
}

#[test]
fn image_says_whether_the_tag_exists_and_refuses_other_tags() {
    let mut setup = Setup::new(&[]);
    setup.on("docker image", Ok((0, "sha256:abc\n", "")));
    assert_eq!(call(&mut setup, json!({ "op": "image", "tag": TAG })).unwrap(), json!({ "exists": true }));
    assert_eq!(setup.runs.lock().unwrap()[0].args, ["image", "inspect", "--format", "{{.Id}}", TAG]);

    let mut setup = Setup::new(&[]);
    setup.on("docker image", Ok((1, "", "Error response from daemon: No such image: papote-security-scanners:0123456789abcdef")));
    assert_eq!(call(&mut setup, json!({ "op": "image", "tag": TAG })).unwrap(), json!({ "exists": false }));
    setup.answers.lock().unwrap().clear();
    setup.on("docker image", Ok((1, "", "error during connect: open //./pipe/dockerDesktopLinuxEngine")));
    assert!(call(&mut setup, json!({ "op": "image", "tag": TAG })).is_err());
}

#[test]
fn only_security_scanner_tags_are_accepted() {
    for tag in [
        "alpine:3",
        "papote-security-scanners:latest",
        "papote-security-scanners:0123456789a",
        "papote-security-scanners:0123456789ABCDEF",
        "papote-security-scanners:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0",
        "papote-security-scanners:0123456789abcdef --privileged",
        "docker.io/papote-security-scanners:0123456789abcdef",
        "papote-security-scanners@sha256:0123456789abcdef",
        "-v",
        "",
    ] {
        assert!(!crate::security::valid_tag(tag), "{tag:?}");
        let mut setup = Setup::new(&[]);
        assert!(call(&mut setup, json!({ "op": "image", "tag": tag })).is_err(), "image {tag:?}");
        assert!(call(&mut setup, json!({ "op": "build", "tag": tag, "dockerfile": "FROM alpine" })).is_err(), "build {tag:?}");
        assert!(call(&mut setup, run_args(json!({ "tag": tag }))).is_err(), "run {tag:?}");
        assert!(setup.runs.lock().unwrap().is_empty() && started(&setup).is_empty(), "{tag:?} reached docker");
    }
    assert!(crate::security::valid_tag(TAG));
    assert!(crate::security::valid_tag(&format!("papote-security-scanners:{}", "f".repeat(64))));
}

#[test]
fn build_sends_the_dockerfile_on_stdin_and_never_pulls_by_itself() {
    let mut setup = Setup::new(&[]);
    setup.on("docker build", Ok((0, "", "")));
    let answer = call(&mut setup, json!({ "op": "build", "tag": TAG, "dockerfile": "FROM alpine:3\nRUN true\n" })).unwrap();
    assert_eq!(answer.as_object().unwrap().len(), 1);
    let handle = answer["handle"].as_str().unwrap().to_owned();
    assert!(handle.len() >= 32);
    let (run, stdin) = started(&setup).remove(0);
    assert_eq!(run.args, ["build", "-t", TAG, "-"]);
    assert_eq!(stdin, b"FROM alpine:3\nRUN true\n");
    let done = call(&mut setup, json!({ "op": "poll", "handle": handle })).unwrap();
    assert_eq!((done["running"].clone(), done["exitCode"].clone(), done["more"].clone()), (json!(false), json!(0), json!(false)));
    let huge = "x".repeat(64 * 1024 + 1);
    for dockerfile in ["", "   \n", huge.as_str()] {
        assert!(call(&mut setup, json!({ "op": "build", "tag": TAG, "dockerfile": dockerfile })).is_err());
    }
    assert!(call(&mut setup, json!({ "op": "build", "tag": TAG, "dockerfile": 5 })).is_err());
    assert_eq!(started(&setup).len(), 1);
}

#[test]
fn run_starts_the_fixed_docker_command_around_the_callers_argv() {
    let mut setup = Setup::new(&[]);
    setup.on("docker run", Ok((0, "[]", "")));
    let answer =
        call(&mut setup, run_args(json!({ "workdir": "/src", "cache": { "volume": "papote-security-trivy", "target": "/home/scanner/.cache/trivy" } })))
            .unwrap();
    assert!(answer["handle"].as_str().unwrap().len() >= 32);
    let (run, _) = started(&setup).remove(0);
    let name = run.args[3].clone();
    assert!(name.starts_with("papote-security-") && name.len() >= 24, "{name}");
    assert_eq!(
        run.args,
        [
            "run",
            "--rm",
            "--name",
            &name,
            "--label",
            "papote.scanner=1",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges",
            "--pids-limit=512",
            "-v",
            "${workspace}:/src:ro",
            "-v",
            "papote-security-trivy:/home/scanner/.cache/trivy",
            "--network=none",
            "-w",
            "/src",
            TAG,
            "gitleaks",
            "detect"
        ]
    );
    assert_eq!(run.timeout_ms, 60_000);

    // With a network and no cache or workdir: no `--network=none`, no `-w`, one mount.
    let mut setup = Setup::new(&[]);
    call(&mut setup, run_args(json!({ "network": true }))).unwrap();
    let args = started(&setup).remove(0).0.args;
    assert!(!args.iter().any(|a| a.starts_with("--network") || a == "-w"));
    assert_eq!(args.iter().filter(|a| *a == "-v").count(), 1);
    assert!(args.iter().all(|a| !a.contains("docker.sock")));
}

#[test]
fn programs_outside_the_list_are_refused_and_argv_is_never_a_docker_flag() {
    for program in crate::security::PROGRAMS {
        let mut setup = Setup::new(&[]);
        call(&mut setup, run_args(json!({ "argv": [program, "--version"] }))).unwrap_or_else(|e| panic!("{program}: {e}"));
        let args = started(&setup)[0].0.args.clone();
        assert_eq!(args[args.len() - 3..], [TAG, program, "--version"]);
    }
    // After the image, argv is the image's command: `--privileged` there is the scanner's argument.
    let mut setup = Setup::new(&[]);
    call(&mut setup, run_args(json!({ "argv": ["gitleaks", "--privileged"] }))).unwrap();
    let args = started(&setup)[0].0.args.clone();
    assert_eq!(args[args.len() - 3..], [TAG, "gitleaks", "--privileged"]);
    assert!(!args[..args.len() - 3].iter().any(|a| a.contains("privileged")));
    let mut setup = Setup::new(&[]);
    for argv in [
        json!(["sh", "-c", "id"]),
        json!(["/usr/bin/gitleaks"]),
        json!(["gitleaks-x"]),
        json!(["Gitleaks"]),
        json!([]),
        json!("gitleaks"),
        json!(["gitleaks", 5]),
        json!(["--privileged", "gitleaks"]),
        json!(["gitleaks", "a\0b"]),
    ] {
        assert!(call(&mut setup, run_args(json!({ "argv": argv }))).is_err(), "{argv}");
    }
    assert!(call(&mut setup, json!({ "op": "run", "tag": TAG, "network": false, "timeoutMs": 1000 })).is_err());
    assert!(started(&setup).is_empty());
}

#[test]
fn the_cache_and_workdir_are_confined() {
    for (volume, target, fine) in [
        ("papote-security-trivy", "/home/scanner/.cache", true),
        ("papote-security-a", "/home/scanner/x/y_z-1.2", true),
        ("papote-security-", "/home/scanner/.cache", false),
        ("papote-security-UP", "/home/scanner/.cache", false),
        ("papote-security-a_b", "/home/scanner/.cache", false),
        ("trivy", "/home/scanner/.cache", false),
        ("/var/run", "/home/scanner/.cache", false),
        ("papote-security-trivy", "/etc", false),
        ("papote-security-trivy", "/home/scanner", false),
        ("papote-security-trivy", "/home/scanner/", false),
        ("papote-security-trivy", "/home/scanner/../../etc", false),
        ("papote-security-trivy", "/home/scanner/a:rw", false),
        ("papote-security-trivy", "/home/scanner/a,b", false),
        ("papote-security-trivy", "/home/scannerx/a", false),
        ("papote-security-trivy", "/src", false),
    ] {
        let mut setup = Setup::new(&[]);
        let answer = call(&mut setup, run_args(json!({ "cache": { "volume": volume, "target": target } })));
        assert_eq!(answer.is_ok(), fine, "{volume} {target}");
        assert_eq!(started(&setup).len(), usize::from(fine));
    }
    assert!(crate::security::valid_volume(&format!("papote-security-{}", "a".repeat(40))));
    assert!(!crate::security::valid_volume(&format!("papote-security-{}", "a".repeat(41))));
    let mut setup = Setup::new(&[]);
    for workdir in [json!("/"), json!("/etc"), json!("/src/x"), json!(5)] {
        assert!(call(&mut setup, run_args(json!({ "workdir": workdir }))).is_err(), "{workdir}");
    }
    assert!(call(&mut setup, run_args(json!({ "workdir": null }))).is_ok());
}

#[test]
fn the_timeout_is_capped_and_required() {
    let mut setup = Setup::new(&[]);
    *setup.hold.lock().unwrap() = true;
    call(&mut setup, run_args(json!({ "timeoutMs": 999_999_999_999u64 }))).unwrap();
    assert_eq!(started(&setup)[0].0.timeout_ms, 240 * 60 * 1000);
    for timeout in [json!(0), json!(-5), json!("60"), json!(null)] {
        assert!(call(&mut setup, run_args(json!({ "timeoutMs": timeout }))).is_err(), "{timeout}");
    }
}

#[test]
fn at_most_four_runs_or_builds_at_once() {
    let mut setup = Setup::new(&[]);
    *setup.hold.lock().unwrap() = true;
    let mut handles = Vec::new();
    for _ in 0..4 {
        handles.push(call(&mut setup, run_args(json!({}))).unwrap()["handle"].as_str().unwrap().to_owned());
    }
    assert!(call(&mut setup, run_args(json!({}))).unwrap_err().contains("at most 4"));
    assert!(call(&mut setup, json!({ "op": "build", "tag": TAG, "dockerfile": "FROM alpine" })).unwrap_err().contains("at most 4"));
    assert_eq!(handles.iter().collect::<std::collections::BTreeSet<_>>().len(), 4);
    // One ends: there is room again.
    *setup.hold.lock().unwrap() = false;
    setup.on("docker run", Ok((0, "", "")));
    setup.on("docker rm", Ok((0, "", "")));
    call(&mut setup, json!({ "op": "poll", "handle": handles[0] })).unwrap();
    *setup.hold.lock().unwrap() = true;
    assert_eq!(started(&setup).len(), 4);
    call(&mut setup, run_args(json!({}))).unwrap();
}

#[test]
fn poll_answers_running_then_the_ended_output() {
    let mut setup = Setup::new(&[]);
    *setup.hold.lock().unwrap() = true;
    let handle = call(&mut setup, run_args(json!({}))).unwrap()["handle"].as_str().unwrap().to_owned();
    assert_eq!(call(&mut setup, json!({ "op": "poll", "handle": handle })).unwrap(), json!({ "running": true }));
    *setup.hold.lock().unwrap() = false;
    *setup.ending.lock().unwrap() = Some(Ended { exit_code: Some(1), stdout: "leak ✓".as_bytes().to_vec(), stderr: b"warn".to_vec(), ..Ended::default() });
    let done = call(&mut setup, json!({ "op": "poll", "handle": handle })).unwrap();
    assert_eq!(
        done,
        json!({ "running": false, "exitCode": 1, "timedOut": false, "killed": false, "stdout": "leak ✓", "stderr": "warn", "more": false, "offset": 12 })
    );
    // Read to the end: forgotten.
    assert_eq!(
        call(&mut setup, json!({ "op": "poll", "handle": handle })).unwrap(),
        json!({ "running": false, "killed": true, "exitCode": null, "stdout": "", "stderr": "", "more": false })
    );
}

#[test]
fn a_long_output_is_read_in_pieces_with_the_offset() {
    let mut setup = Setup::new(&[]);
    let stdout = "é".repeat(500_000); // 1 000 000 bytes, two per character
    let stderr = "e".repeat(10);
    *setup.ending.lock().unwrap() = Some(ended(stdout.as_bytes(), stderr.as_bytes()));
    let handle = call(&mut setup, run_args(json!({}))).unwrap()["handle"].as_str().unwrap().to_owned();
    let (mut out, mut err, mut offset, mut pieces) = (String::new(), String::new(), 0u64, 0);
    loop {
        let answer = call(&mut setup, json!({ "op": "poll", "handle": handle, "offset": offset })).unwrap();
        assert_eq!(answer["running"], false, "{answer}");
        let (o, e) = (answer["stdout"].as_str().unwrap(), answer["stderr"].as_str().unwrap());
        assert!(o.len() + e.len() <= 700 * 1024);
        assert!(!o.contains('\u{fffd}'), "a character was cut");
        out.push_str(o);
        err.push_str(e);
        offset = answer["offset"].as_u64().unwrap();
        pieces += 1;
        if !answer["more"].as_bool().unwrap() {
            break;
        }
    }
    assert!(pieces >= 2);
    assert_eq!((out, err, offset), (stdout, stderr, 1_000_010));
}

/// Binary output (a run of continuation bytes, a cut in the middle of a character) must not stall
/// the paging: each poll moves the offset forward and the whole output is read.
#[test]
fn binary_output_is_paged_with_progress_at_every_poll() {
    let mut setup = Setup::new(&[]);
    let mut stdout = vec![0x80u8; 1_500_000];
    stdout.extend("é".as_bytes());
    let stderr = vec![0xBFu8; 10];
    *setup.ending.lock().unwrap() = Some(ended(&stdout, &stderr));
    let handle = call(&mut setup, run_args(json!({}))).unwrap()["handle"].as_str().unwrap().to_owned();
    let (mut offset, mut pieces, total) = (0u64, 0, (stdout.len() + stderr.len()) as u64);
    loop {
        let answer = call(&mut setup, json!({ "op": "poll", "handle": handle, "offset": offset })).unwrap();
        let next = answer["offset"].as_u64().unwrap();
        assert!(next > offset, "no progress at {offset}: {answer}");
        offset = next;
        pieces += 1;
        assert!(pieces < 100, "stuck");
        if !answer["more"].as_bool().unwrap() {
            break;
        }
    }
    assert_eq!(offset, total);
    // An offset in the middle of a character still moves on.
    let mut setup = Setup::new(&[]);
    *setup.ending.lock().unwrap() = Some(ended("éé".as_bytes(), b""));
    let handle = call(&mut setup, run_args(json!({}))).unwrap()["handle"].as_str().unwrap().to_owned();
    let answer = call(&mut setup, json!({ "op": "poll", "handle": handle, "offset": 1 })).unwrap();
    assert_eq!(answer["offset"], 4);
}

#[test]
fn kill_stops_the_run_and_removes_its_container() {
    let mut setup = Setup::new(&[]);
    *setup.hold.lock().unwrap() = true;
    setup.on("docker rm", Ok((0, "", "")));
    let handle = call(&mut setup, run_args(json!({}))).unwrap()["handle"].as_str().unwrap().to_owned();
    let name = started(&setup)[0].0.args[3].clone();
    assert_eq!(call(&mut setup, json!({ "op": "kill", "handle": handle })).unwrap(), json!({ "killed": true }));
    assert!(started(&setup).iter().any(|(run, _)| run.args == ["rm", "-f", &name]), "removed in the background");
    // Gone: the poll says killed, and a second kill has nothing to stop.
    let after = call(&mut setup, json!({ "op": "poll", "handle": handle })).unwrap();
    assert_eq!((after["running"].clone(), after["killed"].clone()), (json!(false), json!(true)));
    assert_eq!(call(&mut setup, json!({ "op": "kill", "handle": handle })).unwrap(), json!({ "killed": false }));
}

#[test]
fn a_run_that_timed_out_has_its_container_removed() {
    let mut setup = Setup::new(&[]);
    *setup.ending.lock().unwrap() = Some(Ended { timed_out: true, killed: true, ..Ended::default() });
    setup.on("docker rm", Ok((0, "", "")));
    let handle = call(&mut setup, run_args(json!({}))).unwrap()["handle"].as_str().unwrap().to_owned();
    let name = started(&setup)[0].0.args[3].clone();
    let done = call(&mut setup, json!({ "op": "poll", "handle": handle })).unwrap();
    assert_eq!((done["timedOut"].clone(), done["killed"].clone(), done["exitCode"].clone()), (json!(true), json!(true), json!(null)));
    assert!(started(&setup).iter().any(|(run, _)| run.args == ["rm", "-f", &name]), "removed in the background");
}

#[test]
fn an_unknown_handle_is_a_killed_run_with_no_output() {
    let mut setup = Setup::new(&[]);
    let nothing = json!({ "running": false, "killed": true, "exitCode": null, "stdout": "", "stderr": "", "more": false });
    for handle in ["", "1", "0000", "ffffffffffffffffffffffffffffffff"] {
        assert_eq!(call(&mut setup, json!({ "op": "poll", "handle": handle })).unwrap(), nothing, "{handle:?}");
        assert_eq!(call(&mut setup, json!({ "op": "kill", "handle": handle })).unwrap(), json!({ "killed": false }));
    }
    assert!(setup.runs.lock().unwrap().is_empty());
}

#[test]
fn compose_images_lists_the_images_of_a_workspace_compose_file_only() {
    let mut setup = Setup::new(&[("docker/compose.yml", "services:\n  a:\n    image: redis:7\n")]);
    setup.on("docker compose", Ok((0, "redis:7\nnginx:1.27\nredis:7\n\n", "")));
    let answer = call(&mut setup, json!({ "op": "composeImages", "file": "docker/compose.yml" })).unwrap();
    assert_eq!(answer, json!({ "images": ["redis:7", "nginx:1.27"] }));
    let run = setup.runs.lock().unwrap()[0].clone();
    assert_eq!(run.args, ["compose", "-f", "${workspace}/docker/compose.yml", "config", "--images"]);
    assert_eq!(run.cwd, "/workspace/docker");
    let before = setup.runs.lock().unwrap().len();
    for file in ["../compose.yml", "/etc/compose.yml", "docker/other.yml", "missing/compose.yml", "-f", "docker\\compose.yml", "C:/compose.yml", ""] {
        assert!(call(&mut setup, json!({ "op": "composeImages", "file": file })).is_err(), "{file:?}");
    }
    assert_eq!(setup.runs.lock().unwrap().len(), before);
    setup.answers.lock().unwrap().clear();
    setup.on("docker compose", Ok((1, "", "invalid compose project")));
    assert!(call(&mut setup, json!({ "op": "composeImages", "file": "docker/compose.yml" })).is_err());
}

#[test]
fn the_sweep_lists_and_removes_only_what_carries_the_scanner_label() {
    use crate::security_sweep::{list_args, remove_args};
    assert_eq!(list_args(), ["ps", "-aq", "--no-trunc", "--filter", "label=papote.scanner=1"]);
    assert_eq!(remove_args(&["abc", "def"]), ["rm", "-f", "abc", "def"]);
}

#[test]
fn the_first_run_removes_the_leftover_scanner_containers_once() {
    let id = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let mut setup = Setup::new(&[]);
    // The engine's output is not trusted: a line that is no container id is never passed on.
    setup.on("docker ps", Ok((0, &format!("{id}\n--privileged\n"), "")));
    setup.on("docker rm", Ok((0, "", "")));
    setup.on("docker run", Ok((0, "[]", "")));

    call(&mut setup, run_args(json!({}))).unwrap();
    call(&mut setup, run_args(json!({}))).unwrap();

    // The scanner containers themselves are spawned, and polled through the same fake.
    let runs: Vec<Run> = setup.runs.lock().unwrap().iter().filter(|run| run.args[0] != "run").cloned().collect();
    let firsts: Vec<&str> = runs.iter().map(|run| run.args[0].as_str()).collect();
    assert_eq!(firsts, ["ps", "rm"], "swept once, before the containers started");
    assert_eq!(runs[1].args, ["rm", "-f", id]);
    assert_eq!(started(&setup).len(), 2);
}

#[test]
fn a_sweep_the_engine_could_not_answer_is_tried_again_by_the_next_run() {
    let mut setup = Setup::new(&[]);
    setup.on("docker ps", Ok((1, "", "Cannot connect to the Docker daemon")));
    setup.on("docker run", Ok((0, "[]", "")));
    call(&mut setup, run_args(json!({}))).unwrap();
    setup.answers.lock().unwrap().get_mut("docker ps").unwrap().clear();
    setup.on("docker ps", Ok((0, "", "")));
    call(&mut setup, run_args(json!({}))).unwrap();
    let pings = setup.runs.lock().unwrap().iter().filter(|run| run.args[0] == "ps").count();
    assert_eq!(pings, 2);
}

#[test]
fn the_manifest_fills_the_slot_with_this_handler() {
    let manifest: Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    assert_eq!(manifest["contribute"]["security.container"], json!([{ "id": "scanners", "handler": "security_container" }]));
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
}
