//! The tools `setup` and `prepare`: what each scanner needs to run here, and the one thing that can
//! be done for it, building the scanners image now rather than at the first scan. `setup` only
//! reads (it runs `<program> --version` and asks Docker); `prepare` starts the build in the
//! background and answers at once.

use serde_json::{Value, json};

use crate::container::{self, Ensure, Reach};
use crate::host::Host;
use crate::jobs::{self, Jobs};
use crate::scanner::{Scanner, docker_allowed};

/// Per scanner: on or off, the programs found here, where it would run now; Docker and the image;
/// and `next`, what the person must do.
pub fn setup(host: &mut dyn Host, jobs: &mut Jobs, settings: &Value) -> Value {
    let allowed = docker_allowed(settings);
    let reach = jobs.engine().reach(host);
    let reachable = matches!(reach, Reach::Ready(_));
    let problem = reach.problem();

    let mut scanners = Vec::new();
    let mut next: Vec<String> = Vec::new();
    for scanner in Scanner::ALL {
        let on = scanner.is_on(settings);
        let programs: Vec<(&str, Result<(), String>)> =
            jobs::local_programs(scanner).into_iter().map(|(program, version)| (program, jobs.program_runs(host, program, version))).collect();
        let missing: Vec<&str> = programs.iter().filter(|(_, found)| found.is_err()).map(|(program, _)| *program).collect();
        let (runs_as, why) = where_it_runs(scanner, &missing, allowed, reachable, problem.as_deref());
        if on {
            next.extend(what_to_do(scanner, &missing, allowed, &reach, runs_as));
        }
        let programs: Vec<Value> = programs
            .iter()
            .map(|(program, found)| match found {
                Ok(()) => json!({ "name": program, "found": true }),
                Err(why) => json!({ "name": program, "found": false, "why": why }),
            })
            .collect();
        let mut entry = json!({ "id": scanner.id(), "label": scanner.label(), "on": on, "programs": programs, "runsAs": runs_as });
        if let Some(why) = why {
            entry["why"] = json!(why);
        }
        scanners.push(entry);
    }

    let docker = match &reach {
        Reach::Ready(version) => json!({ "setting": setting_name(allowed), "reachable": true, "version": version }),
        _ => json!({ "setting": setting_name(allowed), "reachable": false, "why": problem }),
    };
    let image = image_state(host, jobs, reachable);
    let needs_image = scanners.iter().any(|s| s["on"] == json!(true) && s["runsAs"] == json!("docker"));
    if needs_image && image["built"] == json!(false) && image["state"].is_null() {
        next.push("The scanners image is not built yet: the first scan builds it (about 1.5 GB, several minutes), or call prepare to build it now.".to_owned());
    }
    if !scanners.iter().any(|s| s["on"] == json!(true)) {
        next.insert(0, "No scanner is on: turn the ones you want on in Settings › Marketplace › Security.".to_owned());
    }
    if next.is_empty() {
        next.push("Nothing to do: every scanner that is on can run.".to_owned());
    }
    json!({ "scanners": scanners, "docker": docker, "image": image, "next": dedup(next) })
}

/// The scanners image: its tag, whether it is built (null when not known), and why not known.
fn image_state(host: &mut dyn Host, jobs: &mut Jobs, reachable: bool) -> Value {
    let mut image = json!({ "tag": container::tag(), "built": false });
    if jobs.engine().building() {
        image["state"] = json!("building");
        image["step"] = json!(container::BUILDING);
    } else if reachable {
        match jobs.engine().built(host) {
            Ok(built) => image["built"] = json!(built),
            Err(why) => {
                image["built"] = Value::Null;
                image["why"] = json!(why);
            }
        }
    } else {
        image["built"] = Value::Null;
    }
    image
}

fn setting_name(allowed: bool) -> &'static str {
    if allowed { "auto" } else { "never" }
}

fn dedup(list: Vec<String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for item in list {
        if !seen.contains(&item) {
            seen.push(item);
        }
    }
    seen
}

/// Where a scanner would run now: `local`, `docker` or `cannot` (with why).
fn where_it_runs(scanner: Scanner, missing: &[&str], allowed: bool, reachable: bool, problem: Option<&str>) -> (&'static str, Option<String>) {
    let docker_why = || problem.map_or_else(|| "Docker cannot be reached".to_owned(), str::to_owned);
    if scanner == Scanner::TrivyImage {
        // It reads Docker's images through the socket: trivy here, and Docker's compose.
        return if !missing.is_empty() {
            ("cannot", Some("it needs trivy installed on this machine: Docker's own image cannot read Docker's images".to_owned()))
        } else if !reachable {
            ("cannot", Some(format!("it needs Docker: {}", docker_why())))
        } else {
            ("local", None)
        };
    }
    if missing.is_empty() {
        return ("local", None);
    }
    let names = missing.join(", ");
    if !allowed {
        return ("cannot", Some(format!("{names} not found here, and running scanners in Docker is off (the setting Run scanners in Docker)")));
    }
    if !reachable {
        return ("cannot", Some(format!("{names} not found here, and Docker cannot run it: {}", docker_why())));
    }
    ("docker", Some(format!("{names} not found here: it runs in the scanners image")))
}

/// The sentences for what the person must do so `scanner`, which is on, can run.
fn what_to_do(scanner: Scanner, missing: &[&str], allowed: bool, reach: &Reach, runs_as: &str) -> Vec<String> {
    let mut out = Vec::new();
    if scanner == Scanner::TrivyImage && !missing.is_empty() {
        out.push("Install trivy on this machine for the image scans (Docker cannot lend it: it reads Docker's images through the socket, which Security never mounts).".to_owned());
    }
    let needs_docker = runs_as == "docker" || scanner == Scanner::TrivyImage || (runs_as == "cannot" && allowed);
    if needs_docker {
        match reach {
            Reach::Ready(_) => {}
            Reach::Plugin(_) => out.push("Add the Docker plugin to this workspace (Settings › Marketplace › Docker), and make sure it is on.".to_owned()),
            Reach::Down(_) => out.push("Start Docker (Docker Desktop, or the Docker engine).".to_owned()),
        }
    }
    if runs_as == "cannot" && !allowed && scanner != Scanner::TrivyImage {
        out.push(format!(
            "{} is not installed here: install {}, or turn Run scanners in Docker back on in Settings › Marketplace › Security.",
            scanner.label(),
            missing.join(", ")
        ));
    }
    out
}

/// Starts building the scanners image now when it is not built; answers at once, the build goes on
/// in the background (the jobs' timer reads it). `Err` when scanners may not run in Docker or
/// Docker cannot be reached.
pub fn prepare(host: &mut dyn Host, jobs: &mut Jobs, settings: &Value) -> Result<Value, String> {
    if !docker_allowed(settings) {
        return Err("Run scanners in Docker is set to Never in Security's settings, so the image would not be used: turn it back on first".to_owned());
    }
    let tag = container::tag();
    let was_building = jobs.engine().building();
    match jobs.engine().ensure(host) {
        Ensure::Ready => Ok(json!({ "started": false, "image": { "tag": tag, "built": true }, "says": "The scanners image is already built." })),
        Ensure::Wait => Ok(json!({
            "started": !was_building,
            "image": { "tag": tag, "built": false, "state": "building", "step": container::BUILDING },
            "says": if was_building {
                "The scanners image is already being built: it takes several minutes."
            } else {
                "Building the scanners image in the background: it takes several minutes (about 1.5 GB). `scan` shows it until it is done."
            },
        })),
        Ensure::Failed(why) => Err(why),
    }
}
