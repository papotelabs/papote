//! The core's command tool `papote.run_trimmed` and its two output tools, `papote.trim_log` and
//! `papote.read_output` (wiki: Core tools and cards › `papote.run_trimmed`: the command tool;
//! Token savings › 1–3). They sit beside the other core tools and are offered only in a
//! workspace, whose folder is where commands run. Papote keeps no grant of its own: the
//! conversation's approval level, with its workspace's Always deny list, answers each program
//! and host (spec: Approval levels per workspace).
//!
//! The pieces, all pure: [`reach`] (the judge of a run's hosts), [`output`] (saved output and
//! reading it back), [`compact`] (`rtk`'s filters, its markers, head and tail), [`ansi`] (colour
//! codes out of every reply), [`vitest`] (Vitest's output summed up by Papote itself), [`log`]
//! (`papote.trim_log`), [`input`] (schemas and checks), [`missing`] (the hint for a program a
//! command started that was not found). The ports that act are in [`runner`];
//! the engine drives them (`engine::command`).

pub mod ansi;
pub mod compact;
pub mod input;
pub mod log;
pub mod missing;
pub mod output;
pub mod reach;
pub mod runner;
pub mod settings;
pub mod vitest;
mod vitest_block;
mod vitest_render;

#[cfg(test)]
mod log_tests;
#[cfg(test)]
mod vitest_pick_tests;
#[cfg(test)]
pub(crate) mod vitest_tests;

#[cfg(any(test, feature = "fakes"))]
pub mod fake;

use crate::plugin::permissions::HostOs;
use crate::plugin::root_paths::within;
use crate::provider::ToolSpec;
use crate::tools::wire_name;
use output::OutputStore;
use runner::{CommandRunner, Compactor};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The bounds of the command tools. The engine builds them per workspace from its settings
/// ([`CommandLimits::from_settings`]); [`CommandPorts::limits`] is the base they start from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLimits {
    /// A run's timeout when the call gives none.
    pub default_timeout: Duration,
    /// Bytes kept of standard output, and apart of standard error, per run: what is saved.
    pub max_output: usize,
    /// Lines of a result past which it is cut to head and tail.
    pub result_lines: usize,
    /// Characters of a result past which it is cut likewise.
    pub result_chars: usize,
    /// Lines kept from the head of a cut result; the rest of `result_lines` is the tail.
    pub head_lines: usize,
    /// Most lines of one `papote.read_output`.
    pub read_lines: usize,
    /// Error lines `papote.trim_log` shows when the call gives no `maxLines`.
    pub trim_lines: usize,
    /// Most bytes of a file `papote.trim_log` reads.
    pub log_bytes: usize,
}

impl CommandLimits {
    /// Characters of a digest (a Vitest run summed up, `papote.trim_log`'s answer): a quarter
    /// of a result's cap, 2,000 at least. Derived, so no setting of its own.
    pub fn digest_chars(&self) -> usize {
        (self.result_chars / 4).max(2_000)
    }
}

/// Most bytes of a file `papote.trim_log` reads: the one bound no setting names.
const LOG_BYTES: usize = 8 * 1024 * 1024;

/// The limits a workspace with default settings has: one source for the defaults
/// ([`settings`]), so the two cannot drift.
impl Default for CommandLimits {
    fn default() -> Self {
        Self::of_settings(
            &crate::conversation::WorkspaceSettings::default(),
            LOG_BYTES,
        )
    }
}

/// What the engine runs commands through. Without it ([`crate::engine::Engine::with_commands`]
/// not called) the three tools are not offered.
#[derive(Clone)]
pub struct CommandPorts {
    /// Starts the programs.
    pub runner: Arc<dyn CommandRunner>,
    /// The bundled `rtk`.
    pub compactor: Arc<dyn Compactor>,
    /// Saved outputs.
    pub outputs: Arc<dyn OutputStore>,
    /// The bounds.
    pub limits: CommandLimits,
}

/// The three command tools as the model is offered them, in a workspace whose engine has
/// command ports, beside the other core tools.
pub fn command_tools() -> Vec<ToolSpec> {
    use input::*;
    let tool = |name: &str, description: &str, input_schema| ToolSpec {
        name: wire_name(name),
        description: description.to_owned(),
        input_schema,
    };
    vec![
        tool(RUN_TRIMMED, RUN_TRIMMED_DESCRIPTION, run_trimmed_schema()),
        tool(TRIM_LOG, TRIM_LOG_DESCRIPTION, trim_log_schema()),
        tool(READ_OUTPUT, READ_OUTPUT_DESCRIPTION, read_output_schema()),
    ]
}

/// The folder a command runs in: `asked` (absolute, or relative to `working`), made plain
/// (`.` and `..` resolved without reading the disk) and checked to lie in `working`. The error
/// text goes to the model. Lexical only: a link inside the folder that leads out is not seen
/// here (the program runs as the person anyway: no OS wall, wiki: Plugin sandbox › Programs).
pub fn resolve_cwd(working: &Path, asked: Option<&str>, os: HostOs) -> Result<PathBuf, String> {
    resolve_cwd_or(working, working, asked, os)
}

/// [`resolve_cwd`] for a conversation with a working folder of its own: `asked` is relative to
/// `working`, and may lie in `working` or anywhere in `workspace`, the workspace's folder.
pub fn resolve_cwd_or(
    working: &Path,
    workspace: &Path,
    asked: Option<&str>,
    os: HostOs,
) -> Result<PathBuf, String> {
    let joined = match asked {
        None => working.to_path_buf(),
        Some(a) => working.join(a),
    };
    let mut plain = PathBuf::new();
    for part in joined.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !plain.pop() {
                    return Err(outside(asked));
                }
            }
            other => plain.push(other.as_os_str()),
        }
    }
    if within(&plain, working, os) || within(&plain, workspace, os) {
        Ok(plain)
    } else {
        Err(outside(asked))
    }
}

fn outside(asked: Option<&str>) -> String {
    format!(
        "bad cwd: {:?} is outside the working folder",
        asked.unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cwd_stays_in_the_working_folder() {
        let os = HostOs::current();
        let w = std::env::temp_dir().join("ws");
        assert_eq!(resolve_cwd(&w, None, os), Ok(w.clone()));
        assert_eq!(
            resolve_cwd(&w, Some("crates/./x"), os),
            Ok(w.join("crates").join("x"))
        );
        assert_eq!(resolve_cwd(&w, Some("a/../b"), os), Ok(w.join("b")));
        for bad in ["..", "../other", "a/../../x"] {
            assert!(resolve_cwd(&w, Some(bad), os).is_err(), "{bad}");
        }
        let elsewhere = std::env::temp_dir().join("elsewhere");
        let text = elsewhere.to_string_lossy().into_owned();
        assert!(resolve_cwd(&w, Some(&text), os).is_err());
        let inside = w.join("sub").to_string_lossy().into_owned();
        assert_eq!(resolve_cwd(&w, Some(&inside), os), Ok(w.join("sub")));
    }

    #[test]
    fn cwd_may_also_lie_in_the_workspace_folder() {
        let os = HostOs::current();
        let workspace = std::env::temp_dir().join("ws");
        let working = workspace.join(".papote").join("work").join("a");
        assert_eq!(
            resolve_cwd_or(&working, &workspace, None, os),
            Ok(working.clone())
        );
        // A sibling folder of the workspace is reached by `..`.
        assert_eq!(
            resolve_cwd_or(&working, &workspace, Some("../../../src"), os),
            Ok(workspace.join("src"))
        );
        for bad in ["../../../..", "../../../../other"] {
            assert!(
                resolve_cwd_or(&working, &workspace, Some(bad), os).is_err(),
                "{bad}"
            );
        }
        assert!(resolve_cwd(&working, Some("../../../src"), os).is_err());
    }

    /// Windows' drive-relative (`C:foo`) and root-relative (`\foo`) forms leave the folder.
    #[cfg(windows)]
    #[test]
    fn windows_relative_forms_stay_out() {
        let os = HostOs::current();
        let w = std::path::PathBuf::from(r"C:\work\ws");
        for bad in ["C:foo", r"\foo", "/foo", r"D:\ws", r"\\host\share"] {
            assert!(resolve_cwd(&w, Some(bad), os).is_err(), "{bad}");
        }
        assert_eq!(
            resolve_cwd(&w, Some(r"sub\x"), os),
            Ok(w.join("sub").join("x"))
        );
    }
}
