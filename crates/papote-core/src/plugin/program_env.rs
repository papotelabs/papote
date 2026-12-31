//! The environment of a program a sandboxed plugin runs (wiki: Plugin sandbox › The clean
//! environment) and the proxy variables a native plugin is started with too; the known list of
//! large permissions is [`super::large`]. Pure: the runner makes the folders, resolves secrets
//! and starts the program.
//!
//! The environment is **built, never inherited**:
//!
//! | Variable | Value |
//! |---|---|
//! | `PATH` | Only the folders of the granted programs. |
//! | `HOME`, `USERPROFILE` | A folder under `${data}`, per run, removed after (a plugin's program). The core's command tool sets none here and passes the person's own instead ([`crate::command::runner::host_homes`]). |
//! | `TEMP`, `TMP`, `TMPDIR` | A folder under `${data}`, per run, removed after. |
//! | `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` | The core proxy, with the plugin's credential. |
//! | `SystemRoot` (Windows only) | The OS folder: without it Windows' own network and crypto libraries fail to load in the program. `papote-process` keeps it, `SystemDrive` and `windir` in any cleared environment too (`Spec::env_clear`): without `SystemDrive`, PowerShell makes a `%SystemDrive%` folder where it runs. |
//! | The plugin's `env` | Any name off the denylist ([`check_name`]), and the two compiler wrappers of [`ALLOWED_EMPTY`] set empty, which turns them off ([`check_variable`]); its value read by [`classify`]: a `secret:` reference resolved by the runner, a folder that must lie in a read-write root, or a literal passed as is. |
//! | `PATHEXT`, `ComSpec` (Windows only) | Absent for a plugin's program. The core's command tool passes the server's own, or Windows' defaults, so its commands can start `.cmd` shims and `cmd.exe` ([`crate::command::runner::host_windows_shell`]). |
//! | Anything else | Absent. |
//!
//! Lowercase twins of the proxy variables are set too outside Windows (curl reads only
//! `http_proxy` in lowercase); Windows' variables ignore case.

use super::permissions::HostOs;
use super::sandbox::ProxyAccess;
use super::secrets::REFERENCE_PREFIX;
use std::path::PathBuf;

/// Variables a plugin's `env` cannot set, compared without letter case: those the runner sets
/// itself (a plugin replacing them would undo the clean environment: `PATH` to reach a program
/// not granted, the home or temporary folder outside `${data}`), every proxy variable (a
/// program told to use another proxy, or none for some hosts, would leave the core proxy's log),
/// the variables by which Windows programs find the OS and its shell, those that change what a
/// program trusts (its certificate authorities, whether it checks them), loads or runs before
/// its own code (`GCONV_PATH`, as the `LD_` prefix does; `NODE_OPTIONS`, `BASH_ENV`) or writes
/// where told (`SSLKEYLOGFILE`, the keys of its TLS sessions), and Papote's own.
pub const DENIED: [&str; 35] = [
    // Set by the runner.
    "PATH",
    "HOME",
    "USERPROFILE",
    "TEMP",
    "TMP",
    "TMPDIR",
    "SystemRoot",
    // The proxy variables.
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "FTP_PROXY",
    "SOCKS_PROXY",
    "SOCKS5_PROXY",
    // Where a Windows program finds the OS, its programs and its shell.
    "PATHEXT",
    "windir",
    "SystemDrive",
    "ComSpec",
    "HOMEDRIVE",
    "HOMEPATH",
    // What a program trusts.
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "CURL_CA_BUNDLE",
    "REQUESTS_CA_BUNDLE",
    "NODE_EXTRA_CA_CERTS",
    "NODE_TLS_REJECT_UNAUTHORIZED",
    "GIT_SSL_NO_VERIFY",
    // What it loads or runs before its own code.
    "GCONV_PATH",
    "NODE_OPTIONS",
    "BASH_ENV",
    "PYTHONSTARTUP",
    "PERL5OPT",
    // What it writes where told: the keys of its TLS sessions.
    "SSLKEYLOGFILE",
    // Papote's own (also covered by the prefix).
    "PAPOTE_WORKSPACE",
    "PAPOTE_PLUGIN",
];

/// Variables that make a program run code or another program: the shell's start-up files and
/// prompt hooks, the editor and pager a tool starts, the build tools' flags and class paths.
/// Denied, without letter case, whatever the program: a program granted as medium must not turn
/// into a shell by its environment.
pub const DENIED_INJECTION: [&str; 34] = [
    // Where a tool reads a configuration of the caller's choosing (`rg`'s `--pre`, curl's
    // `.curlrc`, the XDG config of Git, npm…), and which toolchain a launcher downloads and runs.
    "XDG_CONFIG_HOME",
    "XDG_CONFIG_DIRS",
    "RIPGREP_CONFIG_PATH",
    "CURL_HOME",
    "RUSTUP_TOOLCHAIN",
    "GOTOOLCHAIN",
    "GOENV",
    "ENV",
    "CDPATH",
    "IFS",
    "SHELL",
    "SHELLOPTS",
    "BASHOPTS",
    "PROMPT_COMMAND",
    "PS4",
    "EDITOR",
    "VISUAL",
    "PAGER",
    "MANPAGER",
    "LESSOPEN",
    "BROWSER",
    "SSH_ASKPASS",
    "MAKEFLAGS",
    "MAKEFILES",
    "CLASSPATH",
    "GOFLAGS",
    "RUSTFLAGS",
    "RUSTC_WRAPPER",
    "PHPRC",
    "LUA_INIT",
    "TCL_LIBRARY",
    "MSBUILDENABLEALLPROPERTYFUNCTIONS",
    "ZDOTDIR",
    "INPUTRC",
];

/// Prefixes of denied variables, without letter case: the dynamic loader's (`LD_PRELOAD`,
/// `LD_LIBRARY_PATH`, macOS' `DYLD_INSERT_LIBRARIES`), which load code into the program before
/// it runs, Papote's own, and the families by which a tool is told to run code or read a
/// configuration of the caller's choosing: Git (`GIT_SSH_COMMAND`, `GIT_CONFIG_*`,
/// `GIT_EXEC_PATH`), Python (`PYTHONPATH`), Java (`JAVA_TOOL_OPTIONS`, `_JAVA_OPTIONS`,
/// `JDK_JAVA_OPTIONS`), .NET (`DOTNET_STARTUP_HOOKS`), Node (`NODE_OPTIONS`), npm, Yarn, Corepack,
/// Cargo, rustc, rustup (`RUSTUP_TOOLCHAIN` too: a name can make rustup download a
/// toolchain, a path run the programs in it), MSBuild,
/// Perl (`PERL5OPT`), Ruby (`RUBYOPT`) and Bash (`BASH_ENV`, `BASH_FUNC_*`). Only the empty
/// compiler wrappers of [`ALLOWED_EMPTY`] pass ([`check_variable`]).
pub const DENIED_PREFIXES: [&str; 26] = [
    // Yarn and Corepack (`YARN_*` settings, `COREPACK_*` package-manager downloads), rustup, and
    // MSBuild, which reads every variable as a property and some as tasks' inputs.
    "YARN_",
    "COREPACK_",
    "RUSTUP_",
    "MSBUILD",
    "LD_",
    "DYLD_",
    "PAPOTE_",
    "GIT_",
    "PYTHON",
    "JAVA",
    "_JAVA",
    "JDK_JAVA",
    "DOTNET_",
    "COREHOST_",
    "CORECLR_",
    "COMPLUS_",
    "NODE_",
    "NPM_CONFIG_",
    "CARGO_",
    "RUSTC",
    "PERL",
    "RUBY",
    "GEM_",
    "BASH_",
    "BUNDLE_",
    "PIP_",
];

/// Variables of a denied family that a plugin may still set, without letter case: each only
/// makes its program do less (never prompt, never take an optional lock) and names no code,
/// path or configuration. The Git plugin sets the first two on every run of git.
/// `GIT_PLUGIN_TOKEN` is read by the Git plugin's own inline credential helper, never by git
/// itself, so it names no code, path or configuration either.
pub const ALLOWED_IN_DENIED_FAMILIES: [&str; 3] = [
    "GIT_TERMINAL_PROMPT",
    "GIT_OPTIONAL_LOCKS",
    "GIT_PLUGIN_TOKEN",
];

/// Denied variables a plugin may still set to the empty value, and to no other, by these exact
/// names: cargo reads an empty `RUSTC_WRAPPER` or `RUSTC_WORKSPACE_WRAPPER` as "no wrapper",
/// over any configuration, so that value only turns a wrapper off and names no program. The
/// Rust plugin sets both on cargo and rust-analyzer while a project is not trusted, so a
/// wrapper its `.cargo/config.toml` gains after it was read is not run. Any other value, a
/// path or a program, would run that program on every compile; other casings stay denied.
pub const ALLOWED_EMPTY: [&str; 2] = ["RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"];

/// The user name in the proxy URLs; the proxy reads only the password, the credential.
pub const PROXY_USER: &str = "papote";

/// What the environment of one run is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramEnv {
    /// The OS it is built for (the separator of `PATH`, `SystemRoot`).
    pub os: HostOs,
    /// The folders of the granted programs, in grant order.
    pub program_dirs: Vec<PathBuf>,
    /// The run's home folder, under `${data}`, set as `HOME` and `USERPROFILE`; `None` sets
    /// neither (the core's command tool, which passes the person's own in `extra`).
    pub home: Option<PathBuf>,
    /// The run's temporary folder, under `${data}`.
    pub temp: PathBuf,
    /// The core proxy and the plugin's credential, when there is a proxy.
    pub proxy: Option<ProxyAccess>,
    /// Windows' `SystemRoot`, when known.
    pub system_root: Option<PathBuf>,
    /// The plugin's own variables, already checked ([`check_variable`], [`classify`]) and resolved:
    /// folders, literals and secret values. For the core's command tool: the person's home
    /// folders and Windows' `PATHEXT` and `ComSpec`.
    pub extra: Vec<(String, String)>,
}

/// The variables of the run, in a stable order; nothing else is passed.
pub fn clean_environment(env: &ProgramEnv) -> Vec<(String, String)> {
    let mut dirs: Vec<String> = Vec::new();
    for dir in &env.program_dirs {
        let text = dir.to_string_lossy().into_owned();
        if !dirs.contains(&text) {
            dirs.push(text);
        }
    }
    let separator = match env.os {
        HostOs::Windows => ";",
        HostOs::Unix => ":",
    };
    let temp = env.temp.to_string_lossy().into_owned();
    let mut out = vec![
        ("PATH".to_owned(), dirs.join(separator)),
        ("TEMP".to_owned(), temp.clone()),
        ("TMP".to_owned(), temp.clone()),
        ("TMPDIR".to_owned(), temp),
    ];
    if let Some(home) = &env.home {
        let home = home.to_string_lossy().into_owned();
        out.push(("HOME".to_owned(), home.clone()));
        out.push(("USERPROFILE".to_owned(), home));
    }
    if env.os == HostOs::Windows
        && let Some(root) = &env.system_root
    {
        out.push(("SystemRoot".to_owned(), root.to_string_lossy().into_owned()));
    }
    if let Some(proxy) = &env.proxy {
        out.extend(proxy_variables(env.os, proxy));
    }
    for (name, value) in &env.extra {
        out.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        out.push((name.clone(), value.clone()));
    }
    out
}

/// `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY` pointing at the core proxy with `proxy`'s
/// credential, and their lowercase twins outside Windows. For the programs of a wasm plugin
/// and for a native plugin's own process alike; advisory for both (a program may connect
/// directly, wiki: Threat model › Accepted risks for the MVP).
pub fn proxy_variables(os: HostOs, proxy: &ProxyAccess) -> Vec<(String, String)> {
    let (http, socks) = proxy_urls(proxy);
    let mut vars = vec![
        ("HTTPS_PROXY", http.clone()),
        ("HTTP_PROXY", http.clone()),
        ("ALL_PROXY", socks.clone()),
    ];
    if os == HostOs::Unix {
        vars.extend([
            ("https_proxy", http.clone()),
            ("http_proxy", http),
            ("all_proxy", socks),
        ]);
    }
    vars.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// `http://papote:<credential>@<address>` for `HTTPS_PROXY` and `HTTP_PROXY`, and
/// `socks5h://…` for `ALL_PROXY` (the `h`: the proxy resolves names, so it checks the name).
pub fn proxy_urls(proxy: &ProxyAccess) -> (String, String) {
    let auth = format!("{PROXY_USER}:{}@{}", proxy.credential, proxy.address);
    (format!("http://{auth}"), format!("socks5h://{auth}"))
}

/// Refuses a variable name a plugin may not set: not `[A-Za-z_][A-Za-z0-9_]*`, or one of
/// [`DENIED`] or [`DENIED_INJECTION`], or starting with one of [`DENIED_PREFIXES`] and not one of
/// [`ALLOWED_IN_DENIED_FAMILIES`], without letter case.
pub fn check_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let shape = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !shape {
        return Err(format!("{name:?} is not a variable name"));
    }
    let upper = name.to_ascii_uppercase();
    if DENIED.iter().any(|d| d.eq_ignore_ascii_case(name))
        || DENIED_INJECTION
            .iter()
            .any(|d| d.eq_ignore_ascii_case(name))
        || (DENIED_PREFIXES.iter().any(|p| upper.starts_with(p))
            && !ALLOWED_IN_DENIED_FAMILIES
                .iter()
                .any(|a| a.eq_ignore_ascii_case(name)))
    {
        return Err(format!(
            "{name} is set by Papote or denied, and cannot be set"
        ));
    }
    Ok(())
}

/// Refuses a variable of a plugin's program by its name and value: what [`check_name`]
/// refuses, except one of [`ALLOWED_EMPTY`], written so, with the empty value. The runner
/// applies it to every variable of a request before reading the value ([`classify`]).
pub fn check_variable(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty() && ALLOWED_EMPTY.contains(&name) {
        return Ok(());
    }
    check_name(name)
}

/// What the value of a plugin's variable is, by its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvValue<'a> {
    /// `secret:<plugin>/<id>`: resolved by the runner, refused unless the plugin declared it.
    Secret(&'a str),
    /// An absolute path (`/…`, `\…`, `C:…`): a folder as the component names it, which must
    /// lie in a read-write pre-open and is given to the program as the host folder. A host
    /// path the component cannot see is refused this way.
    Folder(&'a str),
    /// Anything else (`1`, `debug`, `https://example.org`): passed as is.
    Literal(&'a str),
}

/// Reads `value`; refuses a NUL, which no environment can hold.
pub fn classify(value: &str) -> Result<EnvValue<'_>, String> {
    if value.contains('\0') {
        return Err("a value cannot hold a NUL character".into());
    }
    if value.starts_with(REFERENCE_PREFIX) {
        return Ok(EnvValue::Secret(value));
    }
    let bytes = value.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if value.starts_with('/') || value.starts_with('\\') || drive {
        return Ok(EnvValue::Folder(value));
    }
    Ok(EnvValue::Literal(value))
}

#[cfg(test)]
#[path = "program_env_tests.rs"]
mod tests;
