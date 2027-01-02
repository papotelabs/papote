//! The cases `plugin_names.rs` accepts today (2027-01-01). A row whose file no longer names its
//! ids, or is gone, fails the check. `KNOWN` only shrinks: no case is added to it to pass, the
//! code is made general instead. `OTHER_SENSE` takes a new row only when the word truly means
//! something else in that file, with why.

use super::plugin_names::Row;

/// Files whose word is not the plugin there: a program name, a host capability or its request
/// family, an OAuth scope, a permission kind, a language, a field or a key.
pub const OTHER_SENSE: &[Row] = &[
    (
        "crates/papote-artifacts/src/record.rs",
        &["security"],
        "a field of an artifact's record (`security: true`)",
    ),
    (
        "crates/papote-browser/src/input.rs",
        &["browser"],
        "the `browser.press` request in an error message: the host capability's request family",
    ),
    (
        "crates/papote-browser/src/pages_tabs.rs",
        &["browser"],
        "the `browser.tab_new` request in an error message: the host capability's request family",
    ),
    (
        "crates/papote-browser/src/profile.rs",
        &["browser"],
        "the browser service's own folder in the server's data folder (`<data>/browser/…`)",
    ),
    (
        "crates/papote-browser/src/service.rs",
        &["browser"],
        "the browser service's own folders in the server's data folder (`<data>/browser/…`)",
    ),
    (
        "crates/papote-browser/src/wheel.rs",
        &["browser"],
        "the `browser.wheel` request in an error message: the host capability's request family",
    ),
    (
        "crates/papote-core/src/accounts/catalogue.rs",
        &["calendar", "email"],
        "Google OAuth scopes (`calendar.readonly`, `email`)",
    ),
    (
        "crates/papote-core/src/command/compact.rs",
        &["git"],
        "the program `git`, whose output is summarised",
    ),
    (
        "crates/papote-core/src/conditions.rs",
        &["git"],
        "the condition term `git`: the workspace's folder is a Git repository, whatever plugins it has",
    ),
    (
        "crates/papote-core/src/engine/command_scope.rs",
        &["docker", "git"],
        "programs of the command tool's list",
    ),
    (
        "crates/papote-core/src/permission_items/item.rs",
        &["files"],
        "the permission kind `files.read`",
    ),
    (
        "crates/papote-core/src/permission_items/legacy.rs",
        &["files"],
        "the permission kind `files.read`, as the old format names it",
    ),
    (
        "crates/papote-core/src/permission_items/request.rs",
        &["browser", "terminal"],
        "host capabilities `browser.person` and `terminal.person`",
    ),
    (
        "crates/papote-core/src/permission_items/size.rs",
        &["files"],
        "the permission kind `files.write`",
    ),
    (
        "crates/papote-core/src/permission_items/words.rs",
        &["browser", "terminal"],
        "host capabilities, worded for the person",
    ),
    (
        "crates/papote-core/src/plugin/browser/mod.rs",
        &["browser"],
        "`browser.`, the host capability's request family",
    ),
    (
        "crates/papote-core/src/plugin/grant_log.rs",
        &["files"],
        "the permission kind `files.read`",
    ),
    (
        "crates/papote-core/src/plugin/host.rs",
        &["browser", "terminal"],
        "the host capabilities' names",
    ),
    (
        "crates/papote-core/src/plugin/large.rs",
        &["docker", "git"],
        "programs of the large-size list",
    ),
    (
        "crates/papote-core/src/plugin/revoke.rs",
        &["files"],
        "the permission kind `files.read`",
    ),
    (
        "crates/papote-core/src/plugin/settings/folder.rs",
        &["files"],
        "the permission kind `files.read`",
    ),
    (
        "crates/papote-core/src/plugin/terminal.rs",
        &["terminal"],
        "`terminal.`, the host capability's request family",
    ),
    (
        "crates/papote-core/src/tiers.rs",
        &["codex"],
        "a model-name fragment that puts a model in the balanced tier",
    ),
    (
        "crates/papote-plugin-common/src/tools.rs",
        &["files"],
        "a key of a tool's JSON answer",
    ),
    (
        "crates/papote-plugin-common/src/tools/diagnostics.rs",
        &["files"],
        "a key of a tool's JSON answer",
    ),
    (
        "crates/papote-plugin-host/src/requests_browser.rs",
        &["browser"],
        "a key of a request's values",
    ),
    (
        "crates/papote-plugin-host/src/requests_browser_save.rs",
        &["browser"],
        "the `browser.screenshot` request in an error message: the host capability's request family",
    ),
    (
        "crates/papote-plugin-host/src/requests_terminal_custom.rs",
        &["terminal"],
        "the name of an icon",
    ),
    (
        "crates/papote-provider-claude-code/src/detect.rs",
        &["claude", "email"],
        "the program `claude` and a field of its status output",
    ),
    (
        "crates/papote-provider-claude-code/src/output.rs",
        &["claude"],
        "the label of the `claude` program's output lines",
    ),
    (
        "crates/papote-provider-cli-common/src/fake.rs",
        &["files"],
        "a test-only fake (`#[cfg(test)] mod fake;` in lib.rs: the scanner does not follow that)",
    ),
    (
        "crates/papote-provider-codex/src/detect.rs",
        &["codex"],
        "the program file `codex.exe`",
    ),
    (
        "crates/papote-provider-gemini-cli/src/detect.rs",
        &["gemini"],
        "the program file `gemini.exe`",
    ),
    (
        "crates/papote-provider-gemini-cli/src/lib.rs",
        &["gemini"],
        "the program `gemini`",
    ),
    (
        "crates/papote-provider-gemini-cli/src/segment.rs",
        &["files"],
        "the label of the files written for a turn",
    ),
    (
        "crates/papote-server/src/automation_scheduler_world.rs",
        &["anthropic", "dashboard"],
        "a test-only world (`#[cfg(test)]` module of automation_scheduler.rs: the scanner does not follow that)",
    ),
    (
        "crates/papote-server/src/git_clone.rs",
        &["git"],
        "the program file `git.exe`",
    ),
    (
        "crates/papote-server/src/static_files.rs",
        &["map"],
        "the file extension `.map`",
    ),
    (
        "crates/papote-terminal/src/profiles/unix.rs",
        &["terminal"],
        "the kind of a shell profile",
    ),
    (
        "crates/papote-terminal/src/profiles/windows.rs",
        &["git"],
        "the program file `git.exe` (Git Bash)",
    ),
];

/// Files whose code means the plugin, or works only with it: plugin-specific code still to make
/// general. The reason says what the code does with it.
pub const KNOWN: &[Row] = &[
    (
        "crates/papote-core/src/agent_file/filter.rs",
        &["files"],
        "maps Claude Code's tool names (Read, Edit…) to the Files plugin's `files.*` tools",
    ),
    (
        "crates/papote-core/src/learn/mod.rs",
        &["files"],
        "the teacher's tool list names `files.read`",
    ),
    (
        "crates/papote-core/src/plugin/anthropic_status.rs",
        &["anthropic"],
        "the `anthropic.status` request, answered only for the Anthropic plugin",
    ),
    (
        "crates/papote-core/src/plugin/claude_status.rs",
        &["claude"],
        "the `claude.status` request, answered only for the Claude plugin",
    ),
    (
        "crates/papote-core/src/provider_pick.rs",
        &[
            "anthropic",
            "codex",
            "mammouth",
            "mistral",
            "ollama",
            "openai",
        ],
        "provider ids that are also plugin ids, and their `secret:<id>/apiKey` lookups",
    ),
    (
        "crates/papote-provider-anthropic/src/key.rs",
        &["anthropic"],
        "the secret of the Anthropic plugin that holds the API key",
    ),
    (
        "crates/papote-provider-anthropic/src/lib.rs",
        &["anthropic"],
        "the provider id, also the Anthropic plugin's id",
    ),
    (
        "crates/papote-provider-codex/src/lib.rs",
        &["codex"],
        "the provider id, also the Codex plugin's id",
    ),
    (
        "crates/papote-provider-mammouth/src/lib.rs",
        &["mammouth"],
        "the provider id, also the Mammouth plugin's id",
    ),
    (
        "crates/papote-provider-mistral/src/lib.rs",
        &["mistral"],
        "the provider id, also the Mistral plugin's id",
    ),
    (
        "crates/papote-provider-ollama/src/lib.rs",
        &["ollama"],
        "the provider id, also the Ollama plugin's id",
    ),
    (
        "crates/papote-provider-openai/src/lib.rs",
        &["codex", "openai"],
        "the provider ids, also the OpenAI and Codex plugins' ids",
    ),
];
