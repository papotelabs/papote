//! Command line of the sidecar. The token is not an argument (process lists show arguments):
//! it is the first line of standard input.

use crate::auth::TAURI_ORIGINS;
use papote_core::provider_pick::Picked;
use std::path::PathBuf;

/// The parsed command line.
#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    /// Folder of `papote.db`.
    pub data_dir: PathBuf,
    /// Port on 127.0.0.1; 0 lets the OS choose (the chosen one is printed on the ready line).
    pub port: u16,
    /// Allowed `Origin` values; the Tauri ones by default. `--allow-origin` replaces them,
    /// and only a debug build accepts it.
    pub origins: Vec<String>,
    /// The forced default provider (`--provider`; the app passes `PAPOTE_PROVIDER` on as it);
    /// `None`: the sidecar chooses, at start and after each Detect (`PAPOTE_PROVIDER` › the
    /// saved default if available › `ANTHROPIC_API_KEY` › a usable `claude` › the demo).
    pub provider: Option<Picked>,
    /// Why it is forced (`--provider-reason`), for the shell; no secret in it. Tests and dev.
    pub provider_reason: Option<String>,
    /// The `claude` to check instead of looking for one (`--claude-path`). Tests and dev.
    pub claude_path: Option<PathBuf>,
    /// The model of new conversations: `--model`, else `PAPOTE_MODEL`; `None`: the
    /// provider's own default ([`default_model`]).
    pub model: Option<String>,
    /// The Anthropic API's address, where the API key goes: only debug builds take another.
    pub anthropic_base_url: String,
    /// The OpenAI API's address (`/v1` included), where `OPENAI_API_KEY` goes: only debug
    /// builds take another.
    pub openai_base_url: String,
    /// Exit when standard input closes: the parent (the Tauri app) is gone.
    pub exit_on_stdin_close: bool,
    /// Folders holding plugin folders (`<dir>/<plugin>/plugin.json`). Empty: a debug build
    /// uses the repository's `plugins/`, a release build none.
    pub plugin_dirs: Vec<PathBuf>,
    /// The Papote catalogue's address in place of the build's (`--catalogue-url`), to test
    /// against a local repository. Debug builds only.
    pub catalogue_url: Option<String>,
    /// The catalogue's trusted `root.json` in place of the build's (`--catalogue-root`).
    /// Debug builds only.
    pub catalogue_root: Option<PathBuf>,
    /// Papote runs in its dev loop (`--dev-loop`, passed by the app when its dev script asks
    /// for it): agents are offered `papote.request_restart`. Debug builds only.
    pub dev_loop: bool,
}

/// Usage text for `--help` and errors.
pub const USAGE: &str =
    "usage: papote-server --data-dir <dir> [--port <n>] [--allow-origin <origin>]... \
[--provider anthropic|claude-code|openai|demo] [--provider-reason <text>] \
[--claude-path <path>] [--model <id>] [--anthropic-base-url <url>] [--openai-base-url <url>] \
[--exit-on-stdin-close] [--plugins-dir <dir>]... [--catalogue-url <url>] [--catalogue-root <file>] \
[--dev-loop]
--plugins-dir defaults to the repository's plugins/ in debug builds.
--allow-origin, --catalogue-url, --catalogue-root, --anthropic-base-url, --openai-base-url and
--dev-loop are accepted by debug builds only: the second and third replace the Papote
catalogue's address and root.json, which the build gives; the fourth is where ANTHROPIC_API_KEY
is sent, the fifth where OPENAI_API_KEY is sent (with /v1); --dev-loop says Papote runs in its
dev loop, which rebuilds and relaunches it, so agents may ask the person for a restart
(papote.request_restart).
The per-launch token is read from the first line of standard input.
--provider forces the default provider; without it the server chooses, at start and on each
Detect (Settings > Providers & models): PAPOTE_PROVIDER, else the saved default if it is
available, else ANTHROPIC_API_KEY, else a usable claude, else OPENAI_API_KEY, else the demo.
Anthropic is offered too when ANTHROPIC_API_KEY is set, Claude Code when claude is usable
(--claude-path names the one to check), OpenAI when OPENAI_API_KEY is set, and a debug build
offers the demo provider too.
Environment: ANTHROPIC_API_KEY (provider anthropic), OPENAI_API_KEY (provider openai),
PAPOTE_MODEL (default model), PAPOTE_PROVIDER, PAPOTE_CLAUDE_PATH.";

/// The model of new conversations on `provider` when none is named.
pub fn default_model(provider: Picked) -> &'static str {
    match provider {
        Picked::Anthropic => "claude-sonnet-5-5",
        Picked::ClaudeCode => papote_provider_claude_code::DEFAULT_MODEL,
        Picked::OpenAi => papote_provider_openai_compat::openai::DEFAULT_MODEL,
        Picked::Demo => crate::demo::DEMO_MODEL,
    }
}

impl Args {
    /// The model of new conversations on `provider`: the one named, else its default.
    pub fn model_for(&self, provider: Picked) -> String {
        self.model
            .clone()
            .unwrap_or_else(|| default_model(provider).to_owned())
    }
}

/// Reads the arguments (without the program name). `model_env` is `PAPOTE_MODEL`.
pub fn parse(
    args: impl IntoIterator<Item = String>,
    model_env: Option<String>,
) -> Result<Args, String> {
    let mut out = Args {
        data_dir: PathBuf::new(),
        port: 0,
        origins: Vec::new(),
        provider: None,
        provider_reason: None,
        claude_path: None,
        model: None,
        anthropic_base_url: papote_provider_anthropic::DEFAULT_BASE_URL.into(),
        openai_base_url: papote_provider_openai_compat::openai::DEFAULT_BASE_URL.into(),
        exit_on_stdin_close: false,
        plugin_dirs: Vec::new(),
        catalogue_url: None,
        catalogue_root: None,
        dev_loop: false,
    };
    let mut data_dir = None;
    let mut model = model_env;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--data-dir" => data_dir = Some(PathBuf::from(value()?)),
            "--port" => {
                out.port = value()?
                    .parse()
                    .map_err(|_| "--port takes a number".to_owned())?
            }
            // A release build serves only the Tauri webview: another origin is a dev server.
            "--allow-origin" if cfg!(debug_assertions) => out.origins.push(value()?),
            "--allow-origin" => {
                return Err("--allow-origin is accepted only by debug builds".into());
            }
            "--provider" => {
                let named = value()?;
                out.provider = Some(
                    Picked::parse(&named).ok_or_else(|| format!("unknown provider {named:?}"))?,
                );
            }
            "--provider-reason" => out.provider_reason = Some(value()?),
            "--claude-path" => out.claude_path = Some(PathBuf::from(value()?)),
            "--model" => model = Some(value()?),
            "--exit-on-stdin-close" => out.exit_on_stdin_close = true,
            "--plugins-dir" => out.plugin_dirs.push(PathBuf::from(value()?)),
            // A release build trusts only the catalogue it was built with.
            "--catalogue-url" if cfg!(debug_assertions) => out.catalogue_url = Some(value()?),
            "--catalogue-root" if cfg!(debug_assertions) => {
                out.catalogue_root = Some(PathBuf::from(value()?))
            }
            "--dev-loop" if cfg!(debug_assertions) => out.dev_loop = true,
            // Where the API key is sent: a release build sends it only to Anthropic.
            "--anthropic-base-url" if cfg!(debug_assertions) => out.anthropic_base_url = value()?,
            // A release build sends OPENAI_API_KEY only to OpenAI.
            "--openai-base-url" if cfg!(debug_assertions) => out.openai_base_url = value()?,
            "--catalogue-url"
            | "--catalogue-root"
            | "--dev-loop"
            | "--anthropic-base-url"
            | "--openai-base-url" => {
                return Err(format!("{flag} is accepted only by debug builds"));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    out.data_dir = data_dir.ok_or("--data-dir is required")?;
    out.model = model;
    if out.origins.is_empty() {
        out.origins = TAURI_ORIGINS.iter().map(|o| (*o).to_owned()).collect();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn release_builds_refuse_other_origins() {
        let err = parse(
            args(&["--data-dir", "d", "--allow-origin", "http://x"]),
            None,
        );
        assert!(err.unwrap_err().contains("debug builds"));
        let err = parse(args(&["--data-dir", "d", "--dev-loop"]), None);
        assert!(err.unwrap_err().contains("debug builds"));
        for flag in [
            "--catalogue-url",
            "--catalogue-root",
            "--anthropic-base-url",
            "--openai-base-url",
        ] {
            let err = parse(args(&["--data-dir", "d", flag, "x"]), None);
            assert!(err.unwrap_err().contains("debug builds"), "{flag}");
        }
    }

    #[test]
    #[cfg(debug_assertions)]
    fn debug_builds_take_another_anthropic_address() {
        let a = parse(args(&["--data-dir", "d"]), None).unwrap();
        assert_eq!(
            a.anthropic_base_url,
            papote_provider_anthropic::DEFAULT_BASE_URL
        );
        let b = parse(
            args(&[
                "--data-dir",
                "d",
                "--anthropic-base-url",
                "http://127.0.0.1:9",
            ]),
            None,
        );
        assert_eq!(b.unwrap().anthropic_base_url, "http://127.0.0.1:9");
    }

    #[test]
    #[cfg(debug_assertions)]
    fn debug_builds_take_another_openai_address() {
        let a = parse(args(&["--data-dir", "d"]), None).unwrap();
        assert_eq!(a.openai_base_url, "https://api.openai.com/v1");
        let b = parse(
            args(&[
                "--data-dir",
                "d",
                "--openai-base-url",
                "http://127.0.0.1:9/v1",
            ]),
            None,
        );
        assert_eq!(b.unwrap().openai_base_url, "http://127.0.0.1:9/v1");
    }

    #[test]
    #[cfg(debug_assertions)]
    fn debug_builds_take_another_catalogue() {
        let a = parse(args(&["--data-dir", "d"]), None).unwrap();
        assert_eq!((a.catalogue_url, a.catalogue_root), (None, None));
        let b = parse(
            args(&[
                "--data-dir",
                "d",
                "--catalogue-url",
                "https://127.0.0.1:8443/repo",
                "--catalogue-root",
                "root.json",
            ]),
            None,
        )
        .unwrap();
        assert_eq!(
            b.catalogue_url.as_deref(),
            Some("https://127.0.0.1:8443/repo")
        );
        assert_eq!(b.catalogue_root, Some(PathBuf::from("root.json")));
    }

    #[test]
    #[cfg(debug_assertions)]
    fn defaults_and_flags() {
        let a = parse(args(&["--data-dir", "d"]), None).unwrap();
        assert_eq!(a.port, 0);
        assert_eq!(
            a.origins,
            vec!["http://tauri.localhost", "tauri://localhost"]
        );
        assert_eq!(a.model, None);
        assert_eq!(a.provider, None);
        assert_eq!(a.model_for(Picked::Anthropic), "claude-sonnet-5-5");
        assert_eq!(a.model_for(Picked::ClaudeCode), "default");
        assert_eq!(a.model_for(Picked::OpenAi), "gpt-5.1");
        let openai = parse(args(&["--data-dir", "d", "--provider", "openai"]), None).unwrap();
        assert_eq!(openai.provider, Some(Picked::OpenAi));

        let b = parse(
            args(&[
                "--data-dir",
                "d",
                "--port",
                "4100",
                "--allow-origin",
                "http://localhost:1420",
                "--provider",
                "demo",
                "--exit-on-stdin-close",
                "--plugins-dir",
                "p",
            ]),
            Some("claude-opus-5-5".into()),
        )
        .unwrap();
        assert_eq!(b.port, 4100);
        assert_eq!(b.origins, vec!["http://localhost:1420"]);
        assert_eq!(b.provider, Some(Picked::Demo));
        assert_eq!(b.model.as_deref(), Some("claude-opus-5-5"));
        assert!(b.exit_on_stdin_close);
        assert_eq!(b.plugin_dirs, vec![PathBuf::from("p")]);
        assert!(!b.dev_loop);
        let dev = parse(args(&["--data-dir", "d", "--dev-loop"]), None).unwrap();
        assert!(dev.dev_loop);

        let demo = parse(args(&["--data-dir", "d", "--provider", "demo"]), None).unwrap();
        assert_eq!(
            demo.model_for(Picked::Demo),
            "demo",
            "the demo provider's own default"
        );
        let cc = parse(
            args(&[
                "--data-dir",
                "d",
                "--provider",
                "claude-code",
                "--claude-path",
                "C:/c/claude.exe",
                "--provider-reason",
                "claude 2.1.319 at C:/c/claude.exe, signed in (claude.ai)",
            ]),
            None,
        )
        .unwrap();
        assert_eq!(cc.provider, Some(Picked::ClaudeCode));
        assert_eq!(cc.claude_path, Some(PathBuf::from("C:/c/claude.exe")));
        assert!(cc.provider_reason.unwrap().starts_with("claude 2.1.319"));
        let named = parse(
            args(&["--data-dir", "d", "--model", "claude-opus-5-5"]),
            Some("claude-fable-5-2".into()),
        )
        .unwrap();
        assert_eq!(
            named.model.as_deref(),
            Some("claude-opus-5-5"),
            "the flag beats the environment"
        );
    }

    #[test]
    fn errors() {
        assert!(parse(args(&[]), None).is_err());
        assert!(parse(args(&["--data-dir"]), None).is_err());
        assert!(parse(args(&["--data-dir", "d", "--token", "x"]), None).is_err());
        assert!(parse(args(&["--data-dir", "d", "--port", "x"]), None).is_err());
        assert!(parse(args(&["--data-dir", "d", "--provider", "mistral"]), None).is_err());
    }
}
