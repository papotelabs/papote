//! The cases `plugin_names_md.rs` accepts today (2027-01-02). An entry is a matched text
//! (`files.read`, `tool:files.write`) or a plugin id (every case of that plugin in the file). An
//! entry that matches nothing, or whose file is not scanned, fails the check. `KNOWN` only
//! shrinks: no case is added to it to pass, the text is made general instead. `OTHER_SENSE` takes
//! a new row only when the words truly mean something else in that file, with why.

use super::plugin_names::Row;

/// Files whose words are not the plugin there: a permission kind, a host capability, an OAuth
/// scope.
pub const OTHER_SENSE: &[Row] = &[(
    "crates/papote-core/src/plugin_authoring.md",
    &[
        "files.read",
        "files.write",
        "files.cache",
        "calendar.readonly",
        "browser.person",
        "terminal.person",
    ],
    "permission kinds (`files.read`…), a Google OAuth scope (`calendar.readonly`) and host \
     capabilities (`browser.person`, `terminal.person`), not the plugins of those names",
)];

/// Files whose text names the plugin: plugin-specific text still to make general. The reason
/// names the pull request of the plan (`design/core-without-plugin-specific-code`, "Suggested
/// order") that removes it.
pub const KNOWN: &[Row] = &[
    (
        "crates/papote-core/src/agents/agent-writer.md",
        &[
            "git.status",
            "git.diff",
            "git.log",
            "git.show",
            "Files plugin",
        ],
        "its tools and the sentence on the plugin that provides them; PR 8 (roles)",
    ),
    (
        "crates/papote-core/src/agents/teacher.md",
        &[
            "files.read",
            "files.search",
            "files__read",
            "files__search",
            "Files plugin",
        ],
        "its tools and the sentence on the plugin that provides them; PR 8 (roles)",
    ),
    (
        "crates/papote-core/src/agents/workspace-configurator.md",
        &["dashboard", "runner"],
        "names the Dashboard's panels and the Runner's tool and tab; PR 9 (recipes and plugin \
         knowledge out of the core)",
    ),
    (
        "crates/papote-core/src/permissions.md",
        &["tool:files.write"],
        "the `tool:files.write` condition that came with #429; PR 8 (roles)",
    ),
    (
        "crates/papote-core/src/workspace_recipes.md",
        &["dashboard", "browser"],
        "the recipes name the plugins that serve them; PR 9 (recipes and plugin knowledge out of \
         the core)",
    ),
    (
        "docs/use-cases/personal-budget.md",
        &["dashboard", "ollama"],
        "a use case naming its plugins; PR 9 (recipes and plugin knowledge out of the core)",
    ),
    (
        "docs/use-cases/software-project.md",
        &["git", "dashboard", "runner", "docker", "typescript"],
        "a use case naming its plugins; PR 9 (recipes and plugin knowledge out of the core)",
    ),
    (
        "docs/use-cases/trip-planning.md",
        &["email"],
        "a use case naming its plugin; PR 9 (recipes and plugin knowledge out of the core)",
    ),
];
