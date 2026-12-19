// The ids the view shares with plugin.json and the backend: the editor's slots Files offers, the
// items of its row and tab menus, and its commands. test/ids.test.ts keeps them equal to the
// manifest; the backend's own lists (extend.rs, actions.rs) are checked against it by cargo test.

/** The editor's slots Files offers, by full id: the widget asks each through `editor.extend`/`editor.live`. */
export const EDITOR_SLOTS = [
  "files.editor.gutter",
  "files.editor.diagnostics",
  "files.editor.lens",
  "files.editor.changes",
  "files.editor.hover",
  "files.editor.definition",
  "files.editor.type-definition",
  "files.editor.implementation",
  "files.editor.references",
  "files.editor.completion",
  "files.editor.signature",
  "files.editor.rename",
  "files.editor.actions",
  "files.editor.symbols",
  "files.editor.highlights",
  "files.editor.format",
  "files.editor.inlay-hints",
  "files.editor.folding",
] as const;

/** The `shell.menu` items whose handler is `menu.run` (the tree's row menu and the editor tabs' menu). */
export const MENU_ITEMS = [
  "open",
  "new-file",
  "new-folder",
  "copy",
  "paste",
  "rename",
  "delete",
  "tab-close",
  "tab-close-others",
  "tab-close-right",
  "tab-save",
  "tab-reveal",
] as const;

/** The `shell.command`s whose handler is `command.run`; a `do` hint of the address names one. */
export const COMMANDS = ["quick-open", "search-files", "new-file", "new-folder", "go-to-symbol", "go-back", "go-forward", "format-document", "rename-symbol", "quick-fix"] as const;
