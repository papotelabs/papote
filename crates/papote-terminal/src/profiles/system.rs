//! What detection reads of the machine, behind one trait so the tables are tested with fakes.

use async_trait::async_trait;
use papote_process::{Limits, Spec};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The probes' output cap: `wsl -l -q` and `vswhere` print a few KiB at most.
const PROBE_MAX_OUTPUT: usize = 1 << 20;

/// The file system, the environment and the probing commands, as detection sees them. Every
/// method answers "nothing" (`false`, `None`, empty) rather than an error: a shell that cannot
/// be checked is a shell not listed.
#[async_trait]
pub trait System: Send + Sync {
    /// The server's environment variable `name`, when set and Unicode.
    fn env_var(&self, name: &str) -> Option<String>;

    /// Whether `path` is a regular file that this user may run (on Windows: a file).
    async fn is_executable_file(&self, path: &Path) -> bool;

    /// Whether `path` is a file (a script or module a profile loads).
    async fn is_file(&self, path: &Path) -> bool;

    /// `path` with links resolved, to list a shell found twice once.
    async fn canonical(&self, path: &Path) -> Option<PathBuf>;

    /// The file's text, when it exists and is UTF-8.
    async fn read_to_string(&self, path: &Path) -> Option<String>;

    /// The names of the entries of the folder `path`.
    async fn read_dir_names(&self, path: &Path) -> Vec<String>;

    /// Runs `program args` to completion within `timeout` and returns its standard output
    /// when it exited with success; `None` when it could not start, failed or timed out.
    async fn probe(&self, program: &Path, args: &[&str], timeout: Duration) -> Option<Vec<u8>>;
}

/// The machine itself: tokio's file system and `papote-process` for the probes.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealSystem;

#[async_trait]
impl System for RealSystem {
    fn env_var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    async fn is_executable_file(&self, path: &Path) -> bool {
        let Ok(meta) = tokio::fs::metadata(path).await else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            meta.is_file() && meta.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            meta.is_file()
        }
    }

    async fn is_file(&self, path: &Path) -> bool {
        tokio::fs::metadata(path)
            .await
            .is_ok_and(|meta| meta.is_file())
    }

    async fn canonical(&self, path: &Path) -> Option<PathBuf> {
        tokio::fs::canonicalize(path).await.ok()
    }

    async fn read_to_string(&self, path: &Path) -> Option<String> {
        tokio::fs::read_to_string(path).await.ok()
    }

    async fn read_dir_names(&self, path: &Path) -> Vec<String> {
        let mut names = Vec::new();
        let Ok(mut dir) = tokio::fs::read_dir(path).await else {
            return names;
        };
        while let Ok(Some(entry)) = dir.next_entry().await {
            if let Some(name) = entry.file_name().to_str() {
                names.push(name.to_owned());
            }
        }
        names
    }

    async fn probe(&self, program: &Path, args: &[&str], timeout: Duration) -> Option<Vec<u8>> {
        let spec = Spec::new(program).args(args);
        let limits = Limits {
            timeout,
            max_output: PROBE_MAX_OUTPUT,
        };
        let finished = papote_process::run(&spec, limits).await.ok()?;
        match finished.status {
            Some(status) if status.success() => Some(finished.stdout),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{Platform, detect};

    /// Detection on the machine that runs the tests. The rows found vary by machine, so it
    /// asserts only what every machine of the platform has, and prints the rest.
    #[tokio::test]
    async fn detects_this_machine() {
        let found = detect(&RealSystem, Platform::current()).await;
        for p in &found.profiles {
            println!("{:<40} {:<45} {:?}", p.id, p.name, p.argv);
        }
        println!("login shell: {:?}", found.login_shell);
        if cfg!(windows) {
            assert!(found.profiles.iter().any(|p| p.id.as_str() == "cmd"));
            assert!(found.profiles.iter().any(|p| p.id.as_str() == "powershell"));
        }
    }
}
