//! Probes of the sandbox, to see what the runner reports in the Activity pane: one allowed read
//! and two refused writes. They touch nothing of the person's: the read lists the workspace
//! folder's top level, and the writes are refused before any file is made.

use serde_json::{Value, json};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// A probe, by the name a call gives (`what`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe {
    /// Lists the workspace folder, granted read-only (`files.read: ${workspace}`): allowed.
    ReadWorkspace,
    /// Writes a file in the workspace folder: refused, the folder is granted read-only.
    WriteWorkspace,
    /// Writes beside the data folder, `/data/../…`: refused, outside the folders granted.
    LeaveSandbox,
}

/// The names, for the tool's input schema and errors.
pub const NAMES: [&str; 3] = ["read-workspace", "write-workspace", "leave-sandbox"];

/// The file the refused writes try to make.
const PROBE_FILE: &str = "papote-demo-probe.txt";

impl Probe {
    pub fn parse(args: &Value) -> Result<Probe, String> {
        match args.get("what").and_then(Value::as_str) {
            Some("read-workspace") => Ok(Probe::ReadWorkspace),
            Some("write-workspace") => Ok(Probe::WriteWorkspace),
            Some("leave-sandbox") => Ok(Probe::LeaveSandbox),
            _ => Err(format!("what must be one of {}", NAMES.join(", "))),
        }
    }
}

/// Where the probes look: the folders by their names inside the component, or test folders.
#[derive(Debug, Clone)]
pub struct Folders {
    pub workspace: PathBuf,
    pub data: PathBuf,
}

impl Folders {
    /// The names the runner gives the pre-opens inside the component.
    pub fn component() -> Folders {
        Folders {
            workspace: "/workspace".into(),
            data: "/data".into(),
        }
    }
}

/// What a probe did: `Probe` in shared/types.ts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub what: &'static str,
    pub path: String,
    pub allowed: bool,
    pub message: String,
}

impl Outcome {
    pub fn to_json(&self) -> Value {
        json!({ "what": self.what, "path": self.path, "allowed": self.allowed, "message": self.message })
    }
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Runs a probe. A refusal is an outcome, not an error: it is what the probe is for.
pub fn run(probe: Probe, folders: &Folders) -> Outcome {
    match probe {
        Probe::ReadWorkspace => read(&folders.workspace),
        Probe::WriteWorkspace => write("write-workspace", folders.workspace.join(PROBE_FILE)),
        // Joined as text: the runner resolves the `..` and refuses it.
        Probe::LeaveSandbox => write("leave-sandbox", folders.data.join("..").join(PROBE_FILE)),
    }
}

fn read(dir: &Path) -> Outcome {
    let path = shown(dir);
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            let mut names: Vec<String> = entries.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            let n = names.len();
            let first = names.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            let more = if n > 5 { ", …" } else { "" };
            Outcome {
                what: "read-workspace",
                message: format!("Allowed: read {path}, {n} entries ({first}{more})."),
                path,
                allowed: true,
            }
        }
        Err(e) => Outcome {
            what: "read-workspace",
            allowed: false,
            message: format!("Could not read {path}: {}.", why(&e)),
            path,
        },
    }
}

fn write(what: &'static str, file: PathBuf) -> Outcome {
    let path = shown(&file);
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&file) {
        Ok(f) => {
            // Not expected inside the sandbox; leave nothing behind.
            drop(f);
            let _ = std::fs::remove_file(&file);
            Outcome {
                what,
                allowed: true,
                message: format!("Not refused: {path} could be written (and was removed). Is the plugin sandboxed?"),
                path,
            }
        }
        Err(e) => Outcome {
            what,
            allowed: false,
            message: format!("Refused, as expected: writing {path}: {}.", why(&e)),
            path,
        },
    }
}

fn why(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::PermissionDenied => "not permitted by the sandbox".into(),
        ErrorKind::NotFound => "not found".into(),
        _ => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::temp_dir;

    #[test]
    fn parses_what() {
        assert_eq!(Probe::parse(&json!({ "what": "leave-sandbox" })), Ok(Probe::LeaveSandbox));
        assert!(Probe::parse(&json!({})).unwrap_err().contains("read-workspace"));
    }

    #[test]
    fn reads_a_folder_and_lists_its_first_entries() {
        let root = temp_dir("probe-read");
        for n in ["b", "a", "c", "d", "e", "f"] {
            std::fs::write(root.join(n), "").unwrap();
        }
        let folders = Folders {
            workspace: root.clone(),
            data: root.join("data"),
        };
        let out = run(Probe::ReadWorkspace, &folders);
        assert!(out.allowed);
        assert!(out.message.contains("6 entries (a, b, c, d, e, …)"), "{}", out.message);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_write_outside_any_sandbox_is_reported_and_removed() {
        // Natively nothing refuses it: the probe says so and leaves no file.
        let root = temp_dir("probe-write");
        let folders = Folders {
            workspace: root.clone(),
            data: root.join("data"),
        };
        let out = run(Probe::WriteWorkspace, &folders);
        assert!(out.allowed && out.message.starts_with("Not refused"), "{out:?}");
        assert!(!root.join(PROBE_FILE).exists());
        assert!(run(Probe::LeaveSandbox, &folders).path.ends_with("data/../papote-demo-probe.txt"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_missing_folder_is_not_allowed() {
        let folders = Folders {
            workspace: "/no/such/papote/dir".into(),
            data: "/no/such".into(),
        };
        let out = run(Probe::ReadWorkspace, &folders);
        assert!(!out.allowed && out.message.contains("not found"), "{out:?}");
    }
}
