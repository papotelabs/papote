//! What runs longer than a call may: `docker compose up --detach` on a compose file, a
//! Connections scan of a compose project, and the engine and container actions (`actions.rs`).
//! Each is a program started in the background and polled by the runner timer `jobs`; kept in
//! memory (wiki: Docker plugin › Open questions, a).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::actions::{Action, Actions};
use crate::host::{Ended, Host, Run};
use crate::sockets::{self, Table, Target};

pub const TIMER: &str = "jobs";
pub const TICK_MS: u32 = 1_000;
/// A compose up may build images for long.
const UP_TIMEOUT_MS: u32 = 60 * 60 * 1000;
/// One pass's program; the first may pull the helper image.
const PASS_TIMEOUT_MS: u32 = 5 * 60 * 1000;
/// The output of a run kept for the tab.
const TAIL: usize = 16 * 1024;

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Running,
    Done,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpRun {
    pub file: String,
    pub state: State,
    pub started_at: u64,
    pub ended_at: Option<u64>,
    /// What compose printed (its progress goes to stderr), the end of it.
    pub output: String,
    pub message: Option<String>,
    /// Its failure was told in the bell, whose toast the person saw: the tab does not tell it again.
    pub noticed: bool,
    #[serde(skip)]
    handle: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Pid,
    Netns,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub project: String,
    pub state: State,
    pub method: Method,
    pub started_at: u64,
    pub until: u64,
    pub passes: u32,
    /// `(from, to, port)` with how many passes saw it.
    #[serde(serialize_with = "seen_list")]
    pub seen: BTreeMap<(String, String, u16), u32>,
    pub notes: Vec<String>,
    pub message: Option<String>,
    #[serde(skip)]
    program: String,
    #[serde(skip)]
    image: String,
    #[serde(skip)]
    targets: Vec<Target>,
    /// The pass under way: its runs still to start (netns: one per target), the one running and
    /// the tables read so far.
    #[serde(skip)]
    queue: Vec<Run>,
    #[serde(skip)]
    running: Option<(u64, Option<String>)>,
    #[serde(skip)]
    tables: BTreeMap<String, Table>,
}

fn seen_list<S: serde::Serializer>(seen: &BTreeMap<(String, String, u16), u32>, serializer: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(seen.len()))?;
    for ((from, to, port), passes) in seen {
        seq.serialize_element(&serde_json::json!({ "from": from, "to": to, "port": port, "passes": passes }))?;
    }
    seq.end()
}

#[derive(Default)]
pub struct Jobs {
    pub ups: BTreeMap<String, UpRun>,
    pub scans: BTreeMap<String, Scan>,
    pub actions: Actions,
}

impl Jobs {
    pub fn is_running(&self) -> bool {
        self.ups.values().any(|run| run.state == State::Running) || self.scans.values().any(|scan| scan.state == State::Running) || self.actions.is_running()
    }

    /// Starts `compose -f <file> up --detach` for a workspace compose file (`file` relative,
    /// `/`-separated), unless one runs already.
    pub fn up(&mut self, host: &mut dyn Host, program: &str, file: &str) -> Result<UpRun, String> {
        if let Some(run) = self.ups.get(file).filter(|run| run.state == State::Running) {
            return Ok(run.clone());
        }
        let dir = match file.rsplit_once('/') {
            Some((dir, _)) => format!("{}/{dir}", crate::host::WORKSPACE),
            None => crate::host::WORKSPACE.to_owned(),
        };
        let run = Run {
            program: program.to_owned(),
            args: ["compose", "-f", &format!("${{workspace}}/{file}"), "up", "--detach"].map(str::to_owned).to_vec(),
            cwd: dir,
            timeout_ms: UP_TIMEOUT_MS,
        };
        let mut up = UpRun {
            file: file.to_owned(),
            state: State::Running,
            started_at: now(),
            ended_at: None,
            output: String::new(),
            message: None,
            noticed: false,
            handle: None,
        };
        match host.spawn(&run) {
            Ok(handle) => up.handle = Some(handle),
            Err(error) => {
                up.state = State::Failed;
                up.ended_at = Some(now());
                up.message = Some(error.sentence(program, "Docker", &run.cwd));
            }
        }
        self.ups.insert(file.to_owned(), up.clone());
        Ok(up)
    }

    /// Starts a scan of `project`'s `targets` for `seconds` (0: one pass).
    pub fn scan(&mut self, host: &mut dyn Host, program: &str, image: &str, project: &str, targets: Vec<Target>, seconds: u64) -> Scan {
        if let Some(scan) = self.scans.get(project).filter(|scan| scan.state == State::Running) {
            return scan.clone();
        }
        let started = now();
        let mut scan = Scan {
            project: project.to_owned(),
            state: State::Running,
            method: Method::Pid,
            started_at: started,
            until: started + seconds,
            passes: 0,
            seen: BTreeMap::new(),
            notes: Vec::new(),
            message: None,
            program: program.to_owned(),
            image: image.to_owned(),
            targets,
            queue: Vec::new(),
            running: None,
            tables: BTreeMap::new(),
        };
        if scan.targets.is_empty() {
            scan.state = State::Failed;
            scan.message = Some(format!("No container of {project} is running: bring its services up first."));
        } else {
            scan.next_pass(host);
        }
        self.scans.insert(project.to_owned(), scan.clone());
        scan
    }

    /// Stops `project`'s scan (none named: the only one running).
    pub fn stop_scan(&mut self, host: &mut dyn Host, project: Option<&str>) -> Result<Scan, String> {
        let running: Vec<String> = self.scans.values().filter(|scan| scan.state == State::Running).map(|scan| scan.project.clone()).collect();
        let project = match project {
            Some(project) => project.to_owned(),
            None if running.len() == 1 => running[0].clone(),
            None => return Err("name the project whose scan to stop".to_owned()),
        };
        let scan = self.scans.get_mut(&project).filter(|scan| scan.state == State::Running).ok_or(format!("no scan of {project} is running"))?;
        if let Some((handle, _)) = scan.running.take() {
            host.kill(handle);
        }
        scan.queue.clear();
        scan.state = State::Stopped;
        Ok(scan.clone())
    }

    /// Follows every job once; answers the actions that failed now, for the bell.
    pub fn tick(&mut self, host: &mut dyn Host) -> Vec<Action> {
        for up in self.ups.values_mut().filter(|run| run.state == State::Running) {
            let Some(handle) = up.handle else { continue };
            let (stdout, stderr) = host.output(handle, TAIL);
            up.output = tail(&stdout, &stderr);
            if let Some(ended) = host.poll(handle) {
                up.output = tail(&ended.stdout, &ended.stderr);
                up.ended_at = Some(now());
                up.handle = None;
                if ended.exit_code == Some(0) {
                    up.state = State::Done;
                } else {
                    up.state = State::Failed;
                    up.message = Some(if ended.timed_out { "compose did not finish within an hour".to_owned() } else { last_line(&ended.stderr) });
                }
            }
        }
        for scan in self.scans.values_mut().filter(|scan| scan.state == State::Running) {
            scan.tick(host);
        }
        self.actions.tick(host)
    }
}

impl Scan {
    /// Queues one pass's runs and starts the first.
    fn next_pass(&mut self, host: &mut dyn Host) {
        self.tables.clear();
        self.queue = match self.method {
            Method::Pid => {
                let mut args: Vec<String> =
                    ["run", "--rm", "--pid=host", "--network", "none", &self.image, "sh", "-c", sockets::HELPER_SCRIPT, "sh"].map(str::to_owned).to_vec();
                args.extend(self.targets.iter().map(|target| target.pid.to_string()));
                vec![self.run(args)]
            }
            Method::Netns => self
                .targets
                .iter()
                .map(|target| {
                    let network = format!("container:{}", target.id);
                    self.run(["run", "--rm", "--network", &network, &self.image, "cat", "/proc/net/tcp", "/proc/net/tcp6"].map(str::to_owned).to_vec())
                })
                .rev()
                .collect(),
        };
        self.start_next(host);
    }

    fn run(&self, args: Vec<String>) -> Run {
        Run { program: self.program.clone(), args, cwd: crate::host::WORKSPACE.to_owned(), timeout_ms: PASS_TIMEOUT_MS }
    }

    fn start_next(&mut self, host: &mut dyn Host) {
        let Some(run) = self.queue.pop() else { return };
        // netns: which target this run reads, by its `container:<id>` argument.
        let target = run.args.iter().find_map(|arg| arg.strip_prefix("container:")).map(str::to_owned);
        match host.spawn(&run) {
            Ok(handle) => self.running = Some((handle, target)),
            Err(error) => self.fail(error.sentence(&self.program, "Docker", &run.cwd)),
        }
    }

    fn fail(&mut self, message: String) {
        self.state = State::Failed;
        self.message = Some(message);
        self.queue.clear();
        self.running = None;
    }

    fn tick(&mut self, host: &mut dyn Host) {
        let Some((handle, target)) = self.running.clone() else { return };
        let Some(ended) = host.poll(handle) else { return };
        self.running = None;
        let read = self.read(&ended, target.as_deref());
        if let Err(message) = read {
            if self.method == Method::Pid && self.passes == 0 {
                self.notes.push(format!("The helper could not see the host's processes ({message}); reading each container's network instead."));
                self.method = Method::Netns;
                self.next_pass(host);
            } else {
                self.fail(message);
            }
            return;
        }
        if !self.queue.is_empty() {
            self.start_next(host);
            return;
        }
        self.passes += 1;
        for link in sockets::links(&self.targets, &self.tables) {
            *self.seen.entry(link).or_default() += 1;
        }
        if now() < self.until {
            self.next_pass(host);
        } else {
            self.state = State::Done;
        }
    }

    fn read(&mut self, ended: &Ended, target: Option<&str>) -> Result<(), String> {
        let stdout = String::from_utf8_lossy(&ended.stdout);
        if ended.exit_code != Some(0) && stdout.trim().is_empty() {
            return Err(if ended.timed_out { "the helper container did not finish in time".to_owned() } else { last_line(&ended.stderr) });
        }
        match target {
            Some(id) => {
                self.tables.insert(id.to_owned(), sockets::parse_table(&stdout));
            }
            None => {
                let sections = sockets::split_by_pid(&stdout);
                for target in &self.targets {
                    if let Some(text) = sections.get(&target.pid) {
                        self.tables.insert(target.id.clone(), sockets::parse_table(text));
                    }
                }
                if self.tables.is_empty() {
                    return Err("the helper read no socket table".to_owned());
                }
            }
        }
        Ok(())
    }

    /// The links seen, without counts.
    pub fn links(&self) -> BTreeSet<(String, String, u16)> {
        self.seen.keys().cloned().collect()
    }
}

fn tail(stdout: &[u8], stderr: &[u8]) -> String {
    let mut text = String::from_utf8_lossy(stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(stderr));
    if text.len() > TAIL {
        let mut cut = text.len() - TAIL;
        while !text.is_char_boundary(cut) {
            cut += 1;
        }
        text.drain(..cut);
    }
    text
}

fn last_line(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    text.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("it failed and said nothing").trim().to_owned()
}
