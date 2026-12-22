//! The bundled `rtk`, which compacts command output for the model (wiki: Token savings › The
//! core bundles the `rtk` binary).
//!
//! `rtk` is taken from **beside the server's executable** (beside the plugin runner), never
//! from `PATH`. Its output format is no contract, so one version is pinned per release
//! ([`RTK_VERSION`], fetched by `tools/rtk/fetch.mjs` against the SHA-256 in
//! `tools/rtk/pin.json`) and checked once, at start ([`RtkCompactor::check`]): a missing `rtk`,
//! one that does not answer `--version`, or another version is logged once and is
//! [`CompactError::Unavailable`] for the server's life, so command output is shown raw and
//! marked `[not compacted: rtk unavailable …]`.
//!
//! In a dev build, `tauri dev`'s `beforeDevCommand` runs `node tools/rtk/fetch.mjs debug
//! --optional` after its cargo build; with a plain `cargo build`, run that yourself to put
//! the pinned `rtk` in cargo's debug folder (`../papote-target/debug/`, beside the repository).

use crate::commands::COMMAND_RUNS;
use async_trait::async_trait;
use papote_core::command::runner::{CompactError, Compactor};
use papote_process::{Limits, Spec};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::OnceCell;

/// The `rtk` version this Papote is tested against; `tools/rtk/pin.json` pins the same one.
pub const RTK_VERSION: &str = "1.2.0";

/// How long `rtk` may take over one output before it counts as failed.
const RTK_TIMEOUT: Duration = Duration::from_secs(30);

/// How long `rtk --version` may take.
const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

/// `rtk`'s file name on this OS.
pub fn rtk_file_name() -> String {
    format!("rtk{}", std::env::consts::EXE_SUFFIX)
}

/// `rtk` as the core's compactor, its version checked now in the background when there is a
/// runtime (else on the first compaction), so a missing or wrong `rtk` is logged at start.
pub(crate) fn checked_at_start(rtk: RtkCompactor) -> std::sync::Arc<RtkCompactor> {
    let rtk = std::sync::Arc::new(rtk);
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        let checked = rtk.clone();
        runtime.spawn(async move {
            // A failure is logged by the check and kept for every later compaction.
            let _ = checked.check().await;
        });
    }
    rtk
}

/// The bundled `rtk`, used only once its version checked out.
pub struct RtkCompactor {
    rtk: PathBuf,
    runs: PathBuf,
    wanted: String,
    /// The check's outcome, made once: `Err` holds why `rtk` is unavailable.
    checked: OnceCell<Result<(), String>>,
}

impl RtkCompactor {
    /// `rtk` at `rtk` (beside the plugin runner: [`rtk_file_name`]), expected at
    /// [`RTK_VERSION`], with its home and temporary folders under `app_data`.
    pub fn new(rtk: PathBuf, app_data: &Path) -> Self {
        Self::expecting(rtk, app_data, RTK_VERSION)
    }

    /// As [`RtkCompactor::new`], expecting version `wanted` instead of the pinned one.
    pub fn expecting(rtk: PathBuf, app_data: &Path, wanted: &str) -> Self {
        Self {
            rtk,
            runs: app_data.join(COMMAND_RUNS).join("rtk"),
            wanted: wanted.to_owned(),
            checked: OnceCell::new(),
        }
    }

    /// Whether `rtk` is there at the expected version. Checked on the first call only, which
    /// logs a failure; every later call answers the same. The server calls it at start.
    pub async fn check(&self) -> Result<(), CompactError> {
        self.checked
            .get_or_init(|| async {
                let checked = self.check_now().await;
                if let Err(why) = &checked {
                    eprintln!(
                        "papote-server: rtk unavailable ({why}): command output is shown raw"
                    );
                }
                checked
            })
            .await
            .clone()
            .map_err(CompactError::Unavailable)
    }

    async fn check_now(&self) -> Result<(), String> {
        let shown = self.rtk.display().to_string();
        if !tokio::fs::metadata(&self.rtk)
            .await
            .is_ok_and(|m| m.is_file())
        {
            return Err(format!("not found at {shown}"));
        }
        let limits = Limits {
            timeout: VERSION_TIMEOUT,
            max_output: 4 * 1024,
        };
        let finished =
            papote_process::run_with_input(&self.spec(["--version"]).await?, None, limits)
                .await
                .map_err(|e| format!("{shown} did not start: {e}"))?;
        match finished.status {
            Some(s) if s.success() => {
                version_matches(&String::from_utf8_lossy(&finished.stdout), &self.wanted).map_err(
                    |said| format!("{shown} is {said}, this Papote needs rtk {}", self.wanted),
                )
            }
            Some(s) => Err(format!("{shown} --version failed: {s}")),
            None => Err(format!("{shown} --version gave no answer")),
        }
    }

    /// `rtk` with `args`, from an empty environment whose home and temporary folders are
    /// Papote's own, so it reads and writes nothing of the person's.
    async fn spec<const N: usize>(&self, args: [&str; N]) -> Result<Spec, String> {
        tokio::fs::create_dir_all(&self.runs)
            .await
            .map_err(|e| e.to_string())?;
        let runs = self.runs.to_string_lossy().into_owned();
        let mut spec = Spec::new(&self.rtk)
            .args(args)
            .env_clear()
            .env("HOME", &runs)
            .env("USERPROFILE", &runs)
            .env("TEMP", &runs)
            .env("TMP", &runs)
            .env("TMPDIR", &runs);
        if let Some(root) = std::env::var_os("SystemRoot") {
            spec = spec.env("SystemRoot", root);
        }
        Ok(spec)
    }
}

/// `Ok` when `rtk --version`'s output names `wanted`; else what it said instead.
fn version_matches(stdout: &str, wanted: &str) -> Result<(), String> {
    let said = stdout
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    match said.strip_prefix("rtk ") {
        Some(v) if v.trim() == wanted => Ok(()),
        Some(v) => Err(format!("rtk {}", v.trim())),
        None if said.is_empty() => Err("silent about its version".to_owned()),
        None => Err(format!("\"{said}\"")),
    }
}

#[async_trait]
impl Compactor for RtkCompactor {
    async fn compact(&self, filter: &str, raw: &str) -> Result<String, CompactError> {
        self.check().await?;
        let spec = self
            .spec(["pipe", "-f", filter])
            .await
            .map_err(CompactError::Unavailable)?;
        let limits = Limits {
            timeout: RTK_TIMEOUT,
            max_output: raw.len() + 64 * 1024,
        };
        let finished = papote_process::run_with_input(&spec, Some(raw.as_bytes().to_vec()), limits)
            .await
            .map_err(|e| CompactError::Unavailable(e.to_string()))?;
        match finished.status {
            None => Err(CompactError::Failed(format!(
                "no answer in {} s",
                RTK_TIMEOUT.as_secs()
            ))),
            Some(s) if !s.success() => Err(CompactError::Failed(format!(
                "{s}: {}",
                String::from_utf8_lossy(&finished.stderr).trim()
            ))),
            Some(_) => Ok(with_cut_marker(&finished.stdout, finished.cut)),
        }
    }
}

/// What `rtk` printed, with a marker line after it when its output was cut at the limit: the
/// model must not read a part for the whole.
fn with_cut_marker(stdout: &[u8], cut: bool) -> String {
    let mut text = String::from_utf8_lossy(stdout).into_owned();
    if cut {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(CUT_MARKER);
    }
    text
}

/// The line that marks a compaction cut at the output limit.
const CUT_MARKER: &str = "[rtk output cut here: it was longer than the limit]\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pinned_version_is_the_one_the_build_fetches() {
        let pin = include_str!("../../../tools/rtk/pin.json");
        let pin: serde_json::Value = serde_json::from_str(pin).unwrap_or_default();
        assert_eq!(pin["version"].as_str(), Some(RTK_VERSION));
    }

    #[test]
    fn output_cut_at_the_limit_is_marked_and_whole_output_is_not() {
        assert_eq!(with_cut_marker(b"a\nb\n", false), "a\nb\n");
        assert_eq!(
            with_cut_marker(b"a\nb\n", true),
            format!("a\nb\n{CUT_MARKER}")
        );
        assert_eq!(
            with_cut_marker(b"a\nb", true),
            format!("a\nb\n{CUT_MARKER}")
        );
    }

    #[test]
    fn only_the_wanted_version_passes() {
        assert_eq!(version_matches("rtk 1.2.0\n", "1.2.0"), Ok(()));
        assert_eq!(version_matches("\r\nrtk 1.2.0\r\n", "1.2.0"), Ok(()));
        assert_eq!(
            version_matches("rtk 1.3.0\n", "1.2.0"),
            Err("rtk 1.3.0".to_owned())
        );
        assert_eq!(
            version_matches("rtk 1.2.0-beta\n", "1.2.0"),
            Err("rtk 1.2.0-beta".to_owned())
        );
        assert_eq!(
            version_matches("ripgrep 14.1.0\n", "1.2.0"),
            Err("\"ripgrep 14.1.0\"".to_owned())
        );
        assert_eq!(
            version_matches("", "1.2.0"),
            Err("silent about its version".to_owned())
        );
    }
}

#[cfg(test)]
#[path = "rtk_tests.rs"]
mod stand_in_tests;
