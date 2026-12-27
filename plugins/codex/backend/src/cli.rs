//! The Codex CLI's state from `codex --version` (run and read by `papote-cli-provider-plugin`):
//! found or not, its version, or why it could not be read. The path is the one Papote recorded when
//! the plugin was granted `codex`; the component cannot read it. Nothing about the sign-in: see
//! lib.rs.

use papote_cli_provider_plugin::Cli;
use papote_cli_provider_plugin::cli::is_version;

/// The program's granted name.
pub const PROGRAM: &str = "codex";
/// `codex --version`, the one run the plugin makes.
pub const CLI: Cli = Cli::new(PROGRAM, "Codex", version_of);

/// `codex-cli 0.98.0` → `0.98.0`: the first word that is a version, without its `v`.
pub fn version_of(stdout: &[u8]) -> Option<String> {
    String::from_utf8_lossy(stdout)
        .split_whitespace()
        .map(|w| w.strip_prefix('v').unwrap_or(w))
        .find(|w| is_version(w))
        .map(str::to_owned)
}
