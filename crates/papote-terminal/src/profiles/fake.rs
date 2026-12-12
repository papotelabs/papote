//! A fake machine for the detection tests: files, links, folders, environment and the
//! output of each probe, all in memory.

use super::System;
use async_trait::async_trait;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Default)]
pub(crate) struct FakeSystem {
    env: HashMap<String, String>,
    executables: HashSet<PathBuf>,
    files: HashMap<PathBuf, String>,
    links: HashMap<PathBuf, PathBuf>,
    dirs: HashMap<PathBuf, Vec<String>>,
    probes: HashMap<PathBuf, Vec<u8>>,
    /// Every probe run, as `program args…`, to check a probe is skipped when it should be.
    pub probed: Mutex<Vec<String>>,
}

impl FakeSystem {
    pub fn env(mut self, name: &str, value: &str) -> Self {
        self.env.insert(name.to_owned(), value.to_owned());
        self
    }

    /// An executable file (also a file).
    pub fn exe(mut self, path: &str) -> Self {
        self.executables.insert(path.into());
        self.files.entry(path.into()).or_default();
        self
    }

    /// A file that is not executable, with its text.
    pub fn file(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.into(), text.to_owned());
        self
    }

    /// `path` resolves to `target` (a symbolic link, or another spelling of one path).
    pub fn link(mut self, path: &str, target: &str) -> Self {
        self.links.insert(path.into(), target.into());
        self
    }

    pub fn dir(mut self, path: &str, names: &[&str]) -> Self {
        let names = names.iter().map(|n| (*n).to_owned()).collect();
        self.dirs.insert(path.into(), names);
        self
    }

    /// `program` exits with success and prints `out`; a program with no entry fails.
    pub fn probe_output(mut self, program: &str, out: &[u8]) -> Self {
        self.probes.insert(program.into(), out.to_vec());
        self
    }

    pub fn probed(&self) -> Vec<String> {
        self.probed.lock().map(|p| p.clone()).unwrap_or_default()
    }
}

#[async_trait]
impl System for FakeSystem {
    fn env_var(&self, name: &str) -> Option<String> {
        self.env.get(name).cloned()
    }

    async fn is_executable_file(&self, path: &Path) -> bool {
        self.executables.contains(path)
    }

    async fn is_file(&self, path: &Path) -> bool {
        self.files.contains_key(path)
    }

    async fn canonical(&self, path: &Path) -> Option<PathBuf> {
        let exists = self.files.contains_key(path) || self.links.contains_key(path);
        exists.then(|| self.links.get(path).cloned().unwrap_or_else(|| path.into()))
    }

    async fn read_to_string(&self, path: &Path) -> Option<String> {
        self.files.get(path).cloned()
    }

    async fn read_dir_names(&self, path: &Path) -> Vec<String> {
        self.dirs.get(path).cloned().unwrap_or_default()
    }

    async fn probe(&self, program: &Path, args: &[&str], _timeout: Duration) -> Option<Vec<u8>> {
        if let Ok(mut probed) = self.probed.lock() {
            probed.push(format!("{} {}", program.display(), args.join(" ")));
        }
        self.probes.get(program).cloned()
    }
}
