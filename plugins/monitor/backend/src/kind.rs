//! The kind of a process under `papote-server`, worked out from its name, its command line and
//! its parent's kind. These rules are the fallback: a process the core names an owner for gets
//! the kind its owner gives ([`crate::owners`]).
//!
//! The rules, first match wins:
//! 1. the tree's root is `server`;
//! 2. a console host (`conhost`, `OpenConsole`) is `other`, whatever its parent;
//! 3. a language server by name (`rust-analyzer`, `*-language-server`, `tsserver`…) is `lsp`;
//! 4. an agent session (`claude`, or `node` running Claude Code) is `agent`;
//! 5. a plugin process: `papote-plugin-runner`, Monitor itself, or a program run from a plugin's
//!    dev copy (`plugin-dev`, where the server starts every native backend) is `plugin`;
//! 6. a shell whose parent is the server is `terminal` (a Terminal plugin session);
//! 7. otherwise the parent's kind, so what an agent, a language server, a plugin or a terminal
//!    runs counts as theirs; a child of the server matching nothing is `other`.

/// A process's kind, as the tools and handlers name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Server,
    Agent,
    Lsp,
    Plugin,
    Terminal,
    Other,
}

impl Kind {
    /// Every kind, in the order the tab's chips show them.
    pub const ALL: [Kind; 6] = [
        Kind::Server,
        Kind::Agent,
        Kind::Lsp,
        Kind::Plugin,
        Kind::Terminal,
        Kind::Other,
    ];

    /// The name in JSON and in the `kinds` setting.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Server => "server",
            Kind::Agent => "agent",
            Kind::Lsp => "lsp",
            Kind::Plugin => "plugin",
            Kind::Terminal => "terminal",
            Kind::Other => "other",
        }
    }

    /// The kind a name stands for, if any.
    pub fn parse(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == name)
    }
}

/// What classification reads of one process.
#[derive(Debug, Clone, Copy)]
pub struct Seen<'a> {
    /// The program's name, as the system lists it (`rust-analyzer.exe`).
    pub name: &'a str,
    /// Its executable's path, when readable.
    pub exe: Option<&'a str>,
    /// Its arguments, the program first.
    pub cmd: &'a [String],
    /// Whether it is this very process (Monitor's backend).
    pub is_self: bool,
}

/// Language servers known by their program's name, without `.exe`, lowercase.
const LSP_NAMES: &[&str] = &[
    "rust-analyzer",
    "rust-analyzer-proc-macro-srv",
    "tsserver",
    "gopls",
    "clangd",
    "pyright",
    "pylsp",
    "jdtls",
    "omnisharp",
    "lua-language-server",
    "taplo",
];

/// Script names that make a `node` (or `bun`, `deno`) a language server.
const LSP_SCRIPTS: &[&str] = &[
    "tsserver",
    "language-server",
    "langserver",
    "pyright",
    "vtsls",
];

/// Shells a Terminal session runs.
const SHELLS: &[&str] = &[
    "pwsh",
    "powershell",
    "cmd",
    "bash",
    "zsh",
    "sh",
    "fish",
    "nu",
    "wsl",
];

/// Interpreters whose script, not their own name, says what they are.
const INTERPRETERS: &[&str] = &["node", "bun", "deno"];

/// The name without a trailing `.exe`, lowercase.
pub fn program(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

/// The kind of `seen`, whose parent's kind is `parent` (`None` for the tree's root).
pub fn classify(seen: &Seen<'_>, parent: Option<Kind>) -> Kind {
    let Some(parent) = parent else {
        return Kind::Server;
    };
    let name = program(seen.name);
    if name == "conhost" || name == "openconsole" {
        return Kind::Other;
    }
    if is_lsp(&name, seen.cmd) {
        return Kind::Lsp;
    }
    if is_agent(&name, seen.cmd) {
        return Kind::Agent;
    }
    if seen.is_self || name == "papote-plugin-runner" || in_plugin_copy(seen.exe) {
        return Kind::Plugin;
    }
    if parent == Kind::Server && SHELLS.contains(&name.as_str()) {
        return Kind::Terminal;
    }
    match parent {
        Kind::Server => Kind::Other,
        inherited => inherited,
    }
}

fn is_lsp(name: &str, cmd: &[String]) -> bool {
    if LSP_NAMES.contains(&name) || name.ends_with("-language-server") || name.ends_with("-ls") {
        return true;
    }
    INTERPRETERS.contains(&name)
        && script(cmd).is_some_and(|s| LSP_SCRIPTS.iter().any(|known| s.contains(known)))
}

fn is_agent(name: &str, cmd: &[String]) -> bool {
    if name == "claude" {
        return true;
    }
    INTERPRETERS.contains(&name)
        && cmd
            .iter()
            .skip(1)
            .any(|a| a.replace('\\', "/").contains("@anthropic-ai/claude-code"))
}

/// Whether `exe` lies in a plugin's dev copy (`<app data>/plugin-dev/<id>/…`), where the server
/// starts every native backend (`crates/papote-plugin-host/src/devcopy.rs`).
fn in_plugin_copy(exe: Option<&str>) -> bool {
    exe.is_some_and(|e| {
        e.replace('\\', "/")
            .to_ascii_lowercase()
            .contains("/plugin-dev/")
    })
}

/// What an interpreter runs, as a lowercase file name (`C:\…\tsserver.js` → `tsserver.js`): the
/// first argument that is not a flag and looks like a path (it has a separator or a script
/// extension), or the module `-m` names. It is never code: an argument given to `-c`, `-e`,
/// `--eval`, `-p` or `--print` (alone or last in a group of short flags, as `-pe`) is code that
/// may hold a token, and what follows it is that code's own arguments, so nothing is returned.
pub fn script(cmd: &[String]) -> Option<String> {
    let mut args = cmd.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-m" {
            return args.next().map(|module| module.to_ascii_lowercase());
        }
        if takes_code(arg) {
            return None;
        }
        if !arg.starts_with('-') && looks_like_path(arg) {
            let file = arg.rsplit(['/', '\\']).next().unwrap_or(arg);
            return Some(file.to_ascii_lowercase());
        }
    }
    None
}

/// Whether `flag` is followed by code to run or holds it: `-c`, `-e`, `--eval`, `-p`, `--print`
/// (`--eval=…` holds it); short flags grouped as `-pe` or `-Sc`, which end in one of those
/// letters; and `-c…` with the code attached. It errs towards hiding: `-Wignore` is taken for code.
fn takes_code(flag: &str) -> bool {
    if let Some(long) = flag.strip_prefix("--") {
        let name = long.split('=').next().unwrap_or(long);
        return name == "eval" || name == "print";
    }
    let Some(short) = flag.strip_prefix('-') else {
        return false;
    };
    let code = |c: char| matches!(c, 'c' | 'e' | 'p');
    short.chars().next().is_some_and(code) || short.chars().last().is_some_and(code)
}

/// The extensions of the scripts an interpreter runs.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx", "py", "pyw", "pyc",
];

/// A value that is a file's path, not a bare word or a token: it has a separator or a script
/// extension.
fn looks_like_path(arg: &str) -> bool {
    if arg.contains(['/', '\\']) {
        return true;
    }
    arg.rsplit_once('.')
        .is_some_and(|(_, ext)| SCRIPT_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

#[cfg(test)]
#[path = "kind_tests.rs"]
mod tests;
