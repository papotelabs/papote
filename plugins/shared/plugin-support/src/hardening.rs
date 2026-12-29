//! What keeps a repository from making git run a program. A repository's own config, picked by
//! its `.gitattributes`, can name programs git runs as the person, outside the sandbox: a filter's
//! `clean`, `smudge` or `process`, a diff driver's `textconv` or `command`, a merge driver, a hook,
//! a remote's `uploadpack`, a transport (`ext::`), a URL rewritten to one, a trailer's `command`
//! (a commit's `--trailer` runs `git interpret-trailers`). So:
//! - every run carries [`OPTIONS`]: hooks from an empty folder of the plugin's own, no transport
//!   but https and local folders, no submodule recursion, no fsmonitor, no credential helper and
//!   no askpass program;
//! - `log`, `show` and `diff` get `--no-textconv --no-ext-diff`, `blame` `--no-textconv`; and
//!   since these commands also start git in each submodule's folder, a repository with a config of
//!   its own, `status` and `diff` leave out a submodule's edits not committed
//!   (`--ignore-submodules=dirty`) and `diff`, `log` and `show` show a submodule's change as its
//!   commits (`--submodule=short`), so they run no filter or diff driver a submodule's config
//!   names ([`command_options`]); [`global_options`] and [`with_command_options`] put them in
//!   place;
//! - before the first command of a call that could run a program ([`needs_check`]), the
//!   repository's own config is read with [`CONFIG_LIST`] (reading config runs nothing), and the
//!   call is refused when it sets a key [`refused_key`] names;
//! - a command that reaches a remote ([`is_network`]) is refused too when that config sets a key
//!   that can send the connection elsewhere than the runner's proxy or weaken its TLS checks
//!   (`http.proxy`, `http.sslVerify`, `remote.<name>.proxy`…): the Git token rides on that
//!   connection. Other commands still run with such a key, which they never read.
//!
//! The environment is not the repository's: the runner starts git with a clean one, and the plugin
//! adds only the variables of [`ENV_ALLOWED`], so `GIT_SSL_NO_VERIFY`, `GIT_SSH_COMMAND`,
//! `GIT_ASKPASS`, `GIT_CONFIG_*` and the like never reach it.
//!
//! One file for the Git and the Security plugins (`plugins/git`, `plugins/security`), each of
//! which re-exports it as its own `hardening` module.

/// The folder hooks are read from, by its name in the component: the plugin's own, under `/data`,
/// which no repository reaches. It stays empty.
pub const HOOKS_DIR: &str = "/data/git-no-hooks";

/// The `-c` options of every run, before the command. The runner replaces `${data}` with the
/// plugin's data folder. A key the command line sets wins over the repository's, and a
/// `protocol.<name>.allow` over `protocol.allow`, so `ext` is named too.
pub const OPTIONS: [&str; 9] = [
    "core.fsmonitor=false",
    "core.hooksPath=${data}/git-no-hooks",
    "credential.helper=",
    "core.askPass=",
    "protocol.allow=never",
    "protocol.ext.allow=never",
    "protocol.file.allow=always",
    "protocol.https.allow=always",
    "submodule.recurse=false",
];

/// The variables the plugin may add to a run's environment, beside the fixed `GIT_TERMINAL_PROMPT`,
/// `GIT_OPTIONAL_LOCKS` and `LC_ALL`: the Credential Manager's switch and the Git token's
/// reference (`network.rs`). None changes where git connects or what it trusts.
pub const ENV_ALLOWED: [&str; 2] = ["GCM_INTERACTIVE", "GIT_PLUGIN_TOKEN"];

/// Lists every config key with its scope, included files followed, NUL-separated:
/// `<scope>\0<key>\n<value>\0`.
pub const CONFIG_LIST: [&str; 5] = ["config", "--list", "--show-scope", "--includes", "-z"];

/// The command of a run's arguments: the first after any leading `-c <option>` pairs.
pub fn command<'a>(args: &[&'a str]) -> Option<(usize, &'a str)> {
    let mut index = 0;
    while args.get(index) == Some(&"-c") {
        index += 2;
    }
    args.get(index).map(|command| (index, *command))
}

/// The options added right after `command`, `--no-textconv` first: a diff driver's `textconv` or
/// `command`, picked by `.gitattributes`, is a program git would run. A submodule's folder holds a
/// repository with a config of its own, and git starts a second git there: to tell whether its
/// files hold edits not committed (`status`, `diff`), which runs its filters, and to show its
/// changes as a diff (`diff.submodule`), which runs its diff drivers and is not told
/// `--no-textconv`. So `status` and `diff` ignore those edits
/// (`--ignore-submodules=dirty`, which `.gitmodules` cannot override as it does a `-c`), and
/// `diff`, `log` and `show` show a submodule as the commits it moved between (`--submodule=short`).
/// A submodule at another commit than the one recorded is still listed as changed.
pub fn command_options(command: &str) -> &'static [&'static str] {
    match command {
        "status" => &["--ignore-submodules=dirty"],
        "diff" => &["--no-textconv", "--no-ext-diff", "--ignore-submodules=dirty", "--submodule=short"],
        "log" | "show" => &["--no-textconv", "--no-ext-diff", "--submodule=short"],
        "blame" => &["--no-textconv"],
        _ => &[],
    }
}

/// The options before the command of every run: `-c safe.directory=<folder>` for each of
/// `safe_folders` (never a wildcard), [`OPTIONS`], unquoted paths, no colour, and `--no-pager`.
pub fn global_options<'a>(safe_folders: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut options = Vec::with_capacity(2 * (OPTIONS.len() + 3) + 1);
    for folder in safe_folders {
        options.push("-c".to_owned());
        options.push(format!("safe.directory={folder}"));
    }
    for option in OPTIONS.iter().chain(&["core.quotePath=false", "color.ui=never"]) {
        options.push("-c".to_owned());
        options.push((*option).to_owned());
    }
    options.push("--no-pager".to_owned());
    options
}

/// `args` with the [`command_options`] of its command inserted right after it.
pub fn with_command_options(args: &[&str]) -> Vec<String> {
    let owned = |args: &[&str]| args.iter().map(|a| (*a).to_owned()).collect::<Vec<String>>();
    let Some((at, command)) = command(args) else { return owned(args) };
    let mut full = owned(&args[..=at]);
    full.extend(command_options(command).iter().map(|a| (*a).to_owned()));
    full.extend(owned(&args[at + 1..]));
    full
}

/// Runs git through the runner for the component: the folder [`HOOKS_DIR`] is made first. `cwd` is
/// a folder by its name in the component, `env` the variables added to the run's clean one.
#[cfg(target_arch = "wasm32")]
pub fn run_git(
    args: &[String],
    cwd: &str,
    env: &[(String, String)],
    stdin: Option<&[u8]>,
    timeout_ms: u32,
) -> Result<papote_plugin_sdk::programs::RunOutput, papote_plugin_sdk::programs::RunError> {
    // The empty folder `core.hooksPath` names; git finds no hook there even when it is
    // missing, so a failure here is not one of the run's.
    let _ = std::fs::create_dir_all(HOOKS_DIR);
    let request = papote_plugin_sdk::programs::Request {
        program: "git".to_owned(),
        args: args.to_vec(),
        cwd: Some(cwd.to_owned()),
        env: env.to_vec(),
        timeout_ms: Some(timeout_ms),
    };
    papote_plugin_sdk::programs::run(&request, stdin)
}

/// Whether `command` could run a program the repository names, so its config is read first.
/// `rev-parse`, `config` and `check-ref-format` only read.
pub fn needs_check(command: &str) -> bool {
    !matches!(command, "rev-parse" | "config" | "check-ref-format")
}

/// Whether `command` reaches a remote, so the connection keys of [`is_connection_key`] count.
pub fn is_network(command: &str) -> bool {
    matches!(command, "fetch" | "push" | "pull" | "ls-remote" | "clone")
}

/// The first key of the repository's own config (scopes `local` and `worktree`, as [`CONFIG_LIST`]
/// prints them) that names a program git would run, a transport, or a URL rewrite, and when
/// `network` one that changes or weakens the connection; None when it sets none. The system's
/// config (Git for Windows names Git LFS's filters and its TLS backend there) is the machine's,
/// not the repository's, and is not looked at.
pub fn refused_key(listing: &[u8], network: bool) -> Option<(String, String)> {
    let text = String::from_utf8_lossy(listing);
    let mut fields = text.split('\0');
    while let Some(scope) = fields.next() {
        let Some(entry) = fields.next() else { break };
        if !matches!(scope, "local" | "worktree") {
            continue;
        }
        let key = entry.split_once('\n').map_or(entry, |(key, _)| key);
        if is_refused(key) || (network && is_connection_key(key)) {
            return Some((scope.to_owned(), key.to_owned()));
        }
    }
    None
}

/// A key's section, whether it has a subsection, and its name, lowercased (a subsection may hold
/// dots: `http.https://github.com.sslverify`).
fn parts(key: &str) -> (String, bool, String) {
    let lower = key.to_ascii_lowercase();
    let (section, rest) = lower.split_once('.').unwrap_or((lower.as_str(), ""));
    match rest.rsplit_once('.') {
        Some((_, name)) => (section.to_owned(), true, name.to_owned()),
        None => (section.to_owned(), false, rest.to_owned()),
    }
}

/// Whether `key` (`section[.subsection].name`) is one [`refused_key`] always refuses: it names a
/// program (a credential helper and an askpass program included, though [`OPTIONS`] clears both),
/// a transport or a URL rewrite. `core.hooksPath` is not: [`OPTIONS`] sets it on every run, which
/// wins.
fn is_refused(key: &str) -> bool {
    let (section, sub, name) = parts(key);
    matches!(
        (section.as_str(), sub, name.as_str()),
        ("filter", true, "clean" | "smudge" | "process")
            | ("diff", true, "textconv" | "command")
            | ("diff", false, "external")
            | ("merge", true, "driver")
            | ("remote", true, "uploadpack" | "receivepack" | "vcs")
            | ("core", false, "sshcommand" | "gitproxy" | "alternaterefscommand" | "askpass")
            | ("url", true, "insteadof" | "pushinsteadof")
            | ("protocol", _, _)
            | ("credential", _, _)
            | ("trailer", true, "command" | "cmd")
            | ("gpg", _, "program" | "defaultkeycommand")
            | ("include", false, "path")
            | ("includeif", true, "path")
    )
}

/// The `http.*` names that only tune a connection git makes anyway; every other `http.*` key
/// (`proxy`, `sslVerify`, `sslCAInfo`, `sslCAPath`, `sslCert`, `sslKey`, `sslBackend`,
/// `extraHeader`, `curloptResolve`, `followRedirects`, `delegation`, and those git adds later) is
/// a connection key.
const HTTP_TUNING: [&str; 9] = ["postbuffer", "lowspeedlimit", "lowspeedtime", "version", "maxrequests", "minsessions", "noepsv", "useragent", "keepalive"];

/// Whether `key` can send a remote's connection elsewhere than the runner's proxy, add to what it
/// sends, or weaken its TLS checks: refused for the commands of [`is_network`].
pub fn is_connection_key(key: &str) -> bool {
    let (section, sub, name) = parts(key);
    match (section.as_str(), sub, name.as_str()) {
        ("http", _, name) => !HTTP_TUNING.contains(&name),
        ("remote", true, name) => name.starts_with("proxy"),
        _ => false,
    }
}

/// The refusal of a call in a repository whose config sets `key`, in `scope`.
pub fn refusal(plugin: &str, scope: &str, key: &str) -> String {
    let key: String = key.chars().filter(|c| !c.is_control()).take(200).collect();
    let why = if is_refused(&key) {
        format!(
            "{plugin} does not run git in this repository: its config (.git/config, or a file it includes) sets {key}, which can make git run a program as you, outside Papote's sandbox"
        )
    } else {
        format!(
            "{plugin} does not reach a remote from this repository: its config (.git/config, or a file it includes) sets {key}, which can send the connection, and the Git token, elsewhere than Papote's proxy, or weaken its TLS checks"
        )
    };
    format!("{why}. If you did not put it there, remove it (git config --{scope} --unset-all {key}) and try again")
}

#[cfg(test)]
mod tests;
