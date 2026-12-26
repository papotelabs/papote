//! The parts of a CLI command every provider builds the same way: the variable that carries the
//! credential, the inherited environment and the `--model` flag.

use std::ffi::OsString;
use std::path::Path;

/// The variable the MCP config's `Authorization` header is expanded from: the credential never
/// appears in an argument nor in a file.
pub const CREDENTIAL_VAR: &str = "PAPOTE_MCP_CREDENTIAL";

/// Variables every CLI may inherit from the sidecar's environment: the system's own, the
/// proxy and certificate settings, the language.
const COMMON_ALLOWED: &[&str] = &[
    "PATH",
    "SystemRoot",
    "windir",
    "ComSpec",
    "PATHEXT",
    "TEMP",
    "TMP",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "NODE_EXTRA_CA_CERTS",
    "LANG",
];

/// The allowlisted variables of `vars` (the sidecar's environment): those of the common list,
/// those of `extra` (the CLI's own: its key, its config folder) and `LC_*`. Names compare
/// without case on Windows, where the environment ignores it.
pub fn allowed_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
    extra: &[&str],
) -> Vec<(OsString, OsString)> {
    vars.into_iter()
        .filter(|(k, _)| {
            let Some(k) = k.to_str() else { return false };
            k.starts_with("LC_")
                || COMMON_ALLOWED.iter().chain(extra).any(|a| {
                    if cfg!(windows) {
                        a.eq_ignore_ascii_case(k)
                    } else {
                        *a == k
                    }
                })
        })
        .collect()
}

/// The `--model` for a Papote model id: none for `default` (the CLI's own choice) nor for an
/// empty id.
pub fn model_flag<'a>(model: &'a str, default: &str) -> Option<&'a str> {
    (model != default && !model.is_empty()).then_some(model)
}

/// A `.cmd` or `.bat` launcher (Windows' npm install of a CLI).
pub fn is_batch(program: &Path) -> bool {
    program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_cmd_or_bat_file_is_a_batch_launcher() {
        assert!(is_batch(Path::new("C:\\npm\\tool.CMD")));
        assert!(is_batch(Path::new("tool.bat")));
        assert!(!is_batch(Path::new("C:\\x\\tool.exe")));
        assert!(!is_batch(Path::new("tool")));
    }

    fn var(k: &str) -> (OsString, OsString) {
        (k.into(), "v".into())
    }

    #[test]
    fn the_environment_keeps_the_common_the_extra_and_the_locale_variables_only() {
        let vars = [
            var("PATH"),
            var("MY_CLI_KEY"),
            var("LC_ALL"),
            var("AWS_SECRET_ACCESS_KEY"),
        ];
        let kept: Vec<_> = allowed_env(vars, &["MY_CLI_KEY"])
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(kept, ["PATH", "MY_CLI_KEY", "LC_ALL"]);
    }

    #[test]
    fn the_default_model_and_an_empty_one_pass_no_flag() {
        assert_eq!(model_flag("default", "default"), None);
        assert_eq!(model_flag("", "default"), None);
        assert_eq!(model_flag("fast", "default"), Some("fast"));
    }
}
