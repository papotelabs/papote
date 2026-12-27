//! The Gemini CLI's state from `gemini --version` (run and read by `papote-cli-provider-plugin`):
//! found or not, its version, or why it could not be read. The path is the one Papote recorded
//! when the plugin was granted `gemini`; the component cannot read it, so the views link to it.

use papote_cli_provider_plugin::Cli;
use papote_cli_provider_plugin::cli::is_version;

/// The program's granted name.
pub const PROGRAM: &str = "gemini";
/// `gemini --version`, the one run the plugin makes.
pub const CLI: Cli = Cli::new(PROGRAM, "Gemini", version_of);

/// The first line of `stdout` that is a version (`0.21.0`, `v0.21.0-preview.1`), without its `v`.
pub fn version_of(stdout: &[u8]) -> Option<String> {
    String::from_utf8_lossy(stdout)
        .lines()
        .map(str::trim)
        .map(|l| l.strip_prefix('v').unwrap_or(l))
        .find(|l| is_version(l))
        .map(str::to_owned)
}
