//! What keeps a repository from making git run a program. A repository's own config, picked by
//! its `.gitattributes`, can name programs git runs as the person, outside the sandbox: a filter's
//! `clean`, `smudge` or `process`, a diff driver's `textconv` or `command`, a merge driver, a hook,
//! a remote's `uploadpack`, a transport (`ext::`), a URL rewritten to one. So:
//! - every run carries [`OPTIONS`]: hooks from an empty folder of the plugin's own, no transport
//!   but https and local folders, no submodule recursion, no fsmonitor, no credential helper and
//!   no askpass program;
//! - `log`, `show` and `diff` get `--no-textconv --no-ext-diff`, `blame` `--no-textconv`
//!   ([`command_options`]);
//! - before the first command of a call that could run a program ([`needs_check`]), the
//!   repository's own config is read with [`CONFIG_LIST`] (reading config runs nothing), and the
//!   call is refused when it sets a key [`refused_key`] names.
//!
//! The same file is in the Git and the Security plugins (`plugins/git`, `plugins/security`): change
//! both.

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

/// The options added right after `command`: a diff driver's `textconv` or `command`, picked by
/// `.gitattributes`, is a program git would run.
pub fn command_options(command: &str) -> &'static [&'static str] {
    match command {
        "log" | "show" | "diff" => &["--no-textconv", "--no-ext-diff"],
        "blame" => &["--no-textconv"],
        _ => &[],
    }
}

/// Whether `command` could run a program the repository names, so its config is read first.
/// `rev-parse`, `config` and `check-ref-format` only read.
pub fn needs_check(command: &str) -> bool {
    !matches!(command, "rev-parse" | "config" | "check-ref-format")
}

/// The first key of the repository's own config (scopes `local` and `worktree`, as [`CONFIG_LIST`]
/// prints them) that names a program git would run, a transport, or a URL rewrite; None when it
/// sets none. The system's config (Git for Windows names Git LFS's filters there) is the
/// machine's, not the repository's, and is not looked at.
pub fn refused_key(listing: &[u8]) -> Option<(String, String)> {
    let text = String::from_utf8_lossy(listing);
    let mut fields = text.split('\0');
    while let Some(scope) = fields.next() {
        let Some(entry) = fields.next() else { break };
        if !matches!(scope, "local" | "worktree") {
            continue;
        }
        let key = entry.split_once('\n').map_or(entry, |(key, _)| key);
        if is_refused(key) {
            return Some((scope.to_owned(), key.to_owned()));
        }
    }
    None
}

/// Whether `key` (`section[.subsection].name`) is one [`refused_key`] refuses. `core.hooksPath`
/// and `credential.helper` are not: [`OPTIONS`] sets both on every run, which wins.
fn is_refused(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let (section, rest) = lower.split_once('.').unwrap_or((lower.as_str(), ""));
    let (subsection, name) = match rest.rsplit_once('.') {
        Some((subsection, name)) => (Some(subsection), name),
        None => (None, rest),
    };
    matches!(
        (section, subsection.is_some(), name),
        ("filter", true, "clean" | "smudge" | "process")
            | ("diff", true, "textconv" | "command")
            | ("diff", false, "external")
            | ("merge", true, "driver")
            | ("remote", true, "uploadpack" | "receivepack")
            | ("core", false, "sshcommand" | "gitproxy" | "alternaterefscommand")
            | ("url", true, "insteadof" | "pushinsteadof")
            | ("protocol", _, _)
            | ("gpg", _, "program")
            | ("include", false, "path")
            | ("includeif", true, "path")
    )
}

/// The refusal of a call in a repository whose config sets `key`, in `scope`.
pub fn refusal(plugin: &str, scope: &str, key: &str) -> String {
    let key: String = key.chars().filter(|c| !c.is_control()).take(200).collect();
    format!(
        "{plugin} does not run git in this repository: its config (.git/config, or a file it includes) sets {key}, which can make git run a program as you, outside Papote's sandbox. If you did not put it there, remove it (git config --{scope} --unset-all {key}) and try again"
    )
}
