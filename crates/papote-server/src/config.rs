//! Command line of the sidecar. The token is not an argument (process lists show arguments):
//! it is the first line of standard input.

use crate::auth::TAURI_ORIGINS;
use crate::network::{Network, RawNetwork};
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
    /// Where it listens and what it serves there (`--listen`, `--tls-cert`, ...): the local
    /// sidecar on `127.0.0.1:<port>` unless told otherwise.
    pub network: Network,
    /// `--experimental remote-backend` was given: the remote backend is on for this start
    /// whatever `experimental.json` says ([`crate::experimental::check_remote_backend`]).
    pub remote_backend: bool,
}

/// Usage text for `--help` and errors.
pub const USAGE: &str =
    "usage: papote-server --data-dir <dir> [--port <n>] [--allow-origin <origin>]... \
[--provider anthropic|claude-code|codex|gemini-cli|openai|mistral|mammouth|ollama|demo] [--provider-reason <text>] \
[--claude-path <path>] [--model <id>] [--anthropic-base-url <url>] [--exit-on-stdin-close] \
[--plugins-dir <dir>]... [--catalogue-url <url>] [--catalogue-root <file>] [--dev-loop]
[--listen <ip>:<port>] [--tls-cert <file.pem> --tls-key <file.pem> | --behind-tls-proxy]
[--public-origin <https://host[:port]>] [--trusted-proxy <ip|ip/len>]... [--shell-dir <dir>]
[--experimental remote-backend]...
Remote backend (experimental, off by default): it starts only when remoteBackend is on in
<data-dir>/experimental.json (Settings > Experimental) or --experimental remote-backend is given;
the flag is read at start, turning it off later does not stop a running server. Any of --listen on
a non-loopback address, --public-origin, --shell-dir, --tls-cert/--tls-key, --behind-tls-proxy and
--trusted-proxy is remote mode; the local sidecar on 127.0.0.1 needs nothing. --listen on a non-loopback address needs TLS (--tls-cert and --tls-key) or
--behind-tls-proxy (a TLS proxy in front terminates it). A non-loopback --listen, TLS and
--behind-tls-proxy each need --public-origin (the address people open: the only Host and Origin
accepted besides the desktop app's). --shell-dir serves the built
shell (shell/dist) over HTTP(S) on the same port. --trusted-proxy (an IP or a range such as
10.0.0.0/8) names the peers whose X-Forwarded-For is read for rate limiting; --behind-tls-proxy
always needs it (127.0.0.1 for a proxy on this machine), and on a non-loopback --listen no other
peer is served. --listen replaces --port (default 127.0.0.1:<port>).
--plugins-dir defaults to the repository's plugins/ in debug builds.
--allow-origin, --catalogue-url, --catalogue-root, --anthropic-base-url and --dev-loop are accepted
by debug builds only: the second and third replace the Papote catalogue's address and root.json,
which the build gives; the fourth is where ANTHROPIC_API_KEY is sent; --dev-loop says Papote runs in its dev loop, which rebuilds and relaunches it, so
agents may ask the person for a restart (papote.request_restart).
The per-launch token is read from the first line of standard input.
--provider forces the default provider; without it the server chooses, at start and on each
Detect (Settings > Providers & models): PAPOTE_PROVIDER, else the saved default if it is
available, else an Anthropic API key (the anthropic plugin's secret apiKey, else
ANTHROPIC_API_KEY), else a usable claude, else a signed-in codex, else a signed-in gemini, else
an OpenAI key, else a Mistral key, else a Mammouth key, else an Ollama that answers on
127.0.0.1:11434 with a model, else the demo. Anthropic is offered too
when it has a key, Claude Code when claude is usable (--claude-path names the one to check),
Codex CLI when codex is found and signed in, Gemini CLI when gemini is found and signed in,
OpenAI, Mistral and Mammouth when their key is set (their variable, else their plugin's secret
apiKey), Ollama when it answers with a model, and a debug build offers the demo provider too.
Environment: ANTHROPIC_API_KEY (provider anthropic), OPENAI_API_KEY (provider openai),
MISTRAL_API_KEY (provider mistral), MAMMOUTH_API_KEY (provider mammouth), PAPOTE_MODEL (default
model), PAPOTE_PROVIDER, PAPOTE_CLAUDE_PATH, PAPOTE_CODEX_PATH, PAPOTE_GEMINI_PATH.";

/// The model of new conversations on `provider` when none is named.
pub fn default_model(provider: Picked) -> &'static str {
    match provider {
        Picked::Anthropic => "claude-sonnet-5-5",
        Picked::ClaudeCode => papote_provider_claude_code::DEFAULT_MODEL,
        Picked::Codex => papote_provider_codex::DEFAULT_MODEL,
        Picked::GeminiCli => papote_provider_gemini_cli::DEFAULT_MODEL,
        Picked::OpenAi => papote_provider_openai::DEFAULT_MODEL,
        Picked::Mistral => papote_provider_mistral::DEFAULT_MODEL,
        Picked::Mammouth => papote_provider_mammouth::DEFAULT_MODEL,
        // None: Ollama's models are the ones the person pulled. The factory takes the first
        // listed when nothing is named (`--model`, a conversation's choice).
        Picked::Ollama => "",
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
        exit_on_stdin_close: false,
        plugin_dirs: Vec::new(),
        catalogue_url: None,
        catalogue_root: None,
        dev_loop: false,
        network: Network::local(0),
        remote_backend: false,
    };
    let mut raw_network = RawNetwork::default();
    let mut port_given = None;
    let mut data_dir = None;
    let mut model = model_env;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--data-dir" => data_dir = Some(PathBuf::from(value()?)),
            "--port" => {
                port_given = Some(
                    value()?
                        .parse()
                        .map_err(|_| "--port takes a number".to_owned())?,
                )
            }
            "--listen" => raw_network.listen = Some(value()?),
            "--tls-cert" => raw_network.tls_cert = Some(PathBuf::from(value()?)),
            "--tls-key" => raw_network.tls_key = Some(PathBuf::from(value()?)),
            "--behind-tls-proxy" => raw_network.behind_tls_proxy = true,
            "--public-origin" => raw_network.public_origin = Some(value()?),
            "--trusted-proxy" => raw_network.trusted_proxies.push(value()?),
            "--shell-dir" => raw_network.shell_dir = Some(PathBuf::from(value()?)),
            "--experimental" => match value()?.as_str() {
                crate::experimental::REMOTE_BACKEND_ARG => out.remote_backend = true,
                other => {
                    return Err(format!(
                        "unknown experimental feature {other:?}; the features: {}",
                        crate::experimental::REMOTE_BACKEND_ARG
                    ));
                }
            },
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
            "--catalogue-url" | "--catalogue-root" | "--dev-loop" | "--anthropic-base-url" => {
                return Err(format!("{flag} is accepted only by debug builds"));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    out.data_dir = data_dir.ok_or("--data-dir is required")?;
    out.model = model;
    out.network = raw_network.finish(port_given)?;
    out.port = out.network.listen.port();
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
    fn experimental_names_the_remote_backend_and_refuses_other_words() {
        let a = parse(args(&["--data-dir", "d"]), None).unwrap();
        assert!(!a.remote_backend);
        let twice = [
            "--data-dir",
            "d",
            "--experimental",
            "remote-backend",
            "--experimental",
            "remote-backend",
        ];
        assert!(parse(args(&twice), None).unwrap().remote_backend);
        for bad in ["teleport", "remoteBackend", ""] {
            let e = parse(args(&["--data-dir", "d", "--experimental", bad]), None);
            assert!(e.unwrap_err().contains("unknown experimental"), "{bad}");
        }
        assert!(parse(args(&["--data-dir", "d", "--experimental"]), None).is_err());
    }

    #[test]
    fn errors() {
        assert!(parse(args(&[]), None).is_err());
        assert!(parse(args(&["--data-dir"]), None).is_err());
        assert!(parse(args(&["--data-dir", "d", "--token", "x"]), None).is_err());
        assert!(parse(args(&["--data-dir", "d", "--port", "x"]), None).is_err());
        assert!(parse(args(&["--data-dir", "d", "--provider", "llama"]), None).is_err());
        let ollama = parse(args(&["--data-dir", "d", "--provider", "ollama"]), None).unwrap();
        assert_eq!(ollama.provider, Some(Picked::Ollama));
        assert_eq!(ollama.model_for(Picked::Ollama), "", "the person picks it");
        let openai = parse(args(&["--data-dir", "d", "--provider", "openai"]), None).unwrap();
        assert_eq!(openai.provider, Some(Picked::OpenAi));
        assert_eq!(openai.model_for(Picked::OpenAi), "gpt-5.1");
    }
}
