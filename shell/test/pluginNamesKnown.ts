// The exceptions of test/pluginNames.test.ts (core front-end code names no shipped plugin). A row
// whose file no longer names its id fails the test. KNOWN can only shrink: a new case is not added
// to it to silence the test (make the code general instead: a manifest field, a slot, a contract
// component). OTHER_SENSE takes a new row only when the word truly means something else in that
// file, with why. The Rust guard (crates/papote-guards/tests/guards/plugin_names_known.rs) has its
// own two tables, of the same two kinds.

import type { Row } from "./pluginNamesScan";

const row = (file: string, ids: string[], why: string): Row => ({ file, ids, why });

/** The word is not the plugin there: a store key or permission kind, browser mode, a host capability, a language, an icon, a settings category, an i18n key prefix. */
export const OTHER_SENSE: Row[] = [
  row("packages/plugin-common/src/diagnostics/panel.ts", ["files"], "the plural word `files` of the localized strings (w.plural(\"files\", n))"),
  row("packages/plugin-common/src/diagnostics/strings.ts", ["files"], "the plural keys `files.one` / `files.other` of the strings"),
  row("packages/plugin/src/components.ts", ["browser"], "the `browser` look of `ui-tabs` (a tab strip drawn like a browser's), not the Browser plugin"),
  row("packages/plugin/src/forms.ts", ["monitor", "terminal"], "Lucide icon names offered in COMMON_ICONS"),
  row("packages/plugin/src/lucideNames.ts", ["calendar", "files", "map", "monitor", "terminal"], "Lucide icon names (the library's catalogue)"),
  row("shell/src/api/launch.ts", ["browser"], "the i18n keys `browser.notHttps` and `browser.signIn` of the launch strings"),
  row("shell/src/api/launchStrings.ts", ["browser"], "the i18n keys `browser.signIn` and `browser.notHttps`"),
  row("shell/src/editor/languages.ts", ["rust", "typescript"], "language names of the editor"),
  row("shell/src/state/activity.ts", ["files"], "permission reasons `files.read`, `files.write`, `files.cache`"),
  row("shell/src/state/draftFiles.ts", ["files"], "the `files` key of the drafts store"),
  row("shell/src/state/external.ts", ["browser"], "browser mode (opening a link in the browser), as opposed to the desktop app"),
  row("shell/src/state/fileCardStrings.ts", ["typescript"], "a MIME subtype that names a language"),
  row("shell/src/state/hostLines.ts", ["browser", "terminal"], "host capabilities `browser.person` and `terminal.person`"),
  row("shell/src/state/investigate.ts", ["terminal"], "the name of an error surface (`InvestigateError surface`)"),
  row("shell/src/state/levelRules.ts", ["files"], "the permission kinds `files.read`, `files.write`, `files.cache`"),
  row("shell/src/state/markdown.ts", ["wiki"], "the Markdown `wiki` node type: the chip of any plugin's link scheme"),
  row("shell/src/state/markdownHtml.ts", ["wiki"], "the Markdown `wiki` node type"),
  row("shell/src/state/markdownNodes.ts", ["wiki"], "the Markdown `wiki` node type"),
  row("shell/src/state/pageCode.ts", ["browser"], "browser mode, as opposed to a remote page"),
  row("shell/src/state/pluginAdmin.ts", ["files", "monitor"], "the grant row key `files` and the icon `monitor`"),
  row("shell/src/state/pluginPage.ts", ["files"], "the permission kind `files` (TouchKind)"),
  row("shell/src/state/pluginRevoke.ts", ["files"], "permission kinds `files.read`, `files.write`, `files.cache`"),
  row("shell/src/state/promptStrings.ts", ["files"], "the keys `files` and `files.none` of the prompt parts' strings"),
  row("shell/src/state/riskSizes.ts", ["files"], "permission kinds `files.read`, `files.write`, `files.cache`"),
  row("shell/src/state/settingsCategories.ts", ["security"], "the `security` category of Settings"),
  row("shell/src/state/signIn.ts", ["browser"], "the i18n key `browser.notHttps`"),
  row("shell/src/state/storePage.ts", ["files", "monitor"], "permission rows `files.read`, `files.write`, `files.cache` and the icon `monitor`"),
  row("shell/src/state/usage.ts", ["files"], "the `files` usage row key"),
  row("shell/src/state/wikiLinks.ts", ["wiki"], "the Markdown `wiki` node type"),
  row("shell/src/terminal/TerminalWidget.tsx", ["terminal"], "the error surface name (`InvestigateError surface`)"),
  row("shell/src/terminal/harness.tsx", ["terminal"], "a `data-harness` label of the test page"),
  row("shell/src/terminal/keptTerminal.ts", ["terminal"], "the kept names `terminal.zoom` and `terminal.find` of the terminal widget (`ui-terminal`, drawn by any plugin's view), as `editor.find` and `log.ui` name theirs"),
  row("shell/src/ui/SignIn.tsx", ["browser"], "the i18n key `browser.notHttps`"),
  row("shell/src/ui/brand/agentLook.ts", ["typescript"], "a language name: the alias of `ts` and `js`"),
  row("shell/src/ui/dock/PromptSourcesButton.tsx", ["files"], "the prompt strings keys `files` and `files.none`"),
  row("shell/src/ui/lib/MarkdownTree.tsx", ["wiki"], "the Markdown `wiki` node type"),
  row("shell/src/ui/lib/PathField.tsx", ["browser"], "the `browser` prop of the path field (its folder browser)"),
  row("shell/src/ui/lib/Tabs.tsx", ["browser"], "the `browser` look of the tab strip"),
  row("shell/src/ui/lib/pluginViewIcons.tsx", ["calendar", "map"], "Lucide icon names: the table is keyed by icon name (`map`, `calendar`, `git-merge`…), not by plugin"),
  row("shell/src/ui/lib/textMenu.ts", ["email"], "an HTML input type"),
  row("shell/src/ui/plugins/GrantList.tsx", ["files"], "the grant row key `files`"),
  row("shell/src/ui/plugins/RemoteTabs.tsx", ["browser"], "the `browser` look of `ui-tabs`"),
  row("shell/src/ui/settings/PapoteCard.tsx", ["browser"], "browser mode, as opposed to the desktop app"),
  row("shell/src/ui/settings/PreparedInsert.tsx", ["monitor"], "an icon name"),
  row("shell/src/ui/settings/RemoteLines.tsx", ["security"], "a `data-part` name of a card"),
  row("shell/src/ui/settings/StoreSections.tsx", ["files"], "the permission row keys `files.read`, `files.write`, `files.cache`"),
];

/** The code means that plugin, or works only with it: plugin-specific code still to make general. */
export const KNOWN: Row[] = [
  row("packages/plugin-common/src/diagnostics/model.ts", ["files"], "links a problem to the Files tab (`workspaceLink([\"files\", …path])`)"),
  row("packages/plugin-common/src/diagnostics/panel.ts", ["rust", "typescript"], "NAMES: the display name of a plugin by its id, for the TypeScript and Rust plugins (else the id with a capital)"),
  row("packages/plugin/src/view/util.ts", ["files"], "`fileLink` builds a link to the Files tab"),
  row("shell/src/editor/askAboutStart.ts", ["git"], "GIT_PLUGIN: calls the Git plugin's `owners` handler to find who wrote the lines"),
  row("shell/src/plugins/slots.ts", ["claude", "dashboard", "diagrams", "files", "gemini", "git", "mammouth", "mistral", "mockups", "monitor", "openai", "runner", "security", "terminal", "wiki"], "PROVIDER_PLUGINS (the provider plugins) and CORE_TAB_PLUGINS (the plugins whose tabs come first, in that order)"),
  row("shell/src/state/levelRules.ts", ["docker", "git"], "RULE_KINDS' example targets name the Git plugin's tool (`git.push`) and the Docker plugin (`plugin.add` → `docker`); the fix is neutral examples"),
  row("shell/src/state/newWorkspaceFlow.ts", ["dashboard", "files", "git", "terminal"], "ALL_TICKED: a `StarterId` record, the starters the New workspace dialog ticks at first"),
  row("shell/src/state/noProvider.ts", ["anthropic"], "NP_PROVIDERS: the no-provider guide names the Anthropic plugin's provider id"),
  row("shell/src/state/pame.ts", ["anthropic", "mammouth", "mistral", "ollama", "openai"], "PROVIDER_NAMES: the display name of each provider by its id, which is its plugin's id"),
  row("shell/src/state/providerProblem.ts", ["ollama"], "a not-found Ollama with no model is a `no-model` problem"),
  row("shell/src/state/providerRows.ts", ["ollama"], "the why of an unusable Ollama row: it is not running"),
  row("shell/src/state/providers.ts", ["anthropic", "mammouth", "mistral", "ollama", "openai"], "the advice for an Ollama that is not found, and KEY_VARIABLES: the environment variable each key-based provider reads first, by its id"),
  row("shell/src/state/slotWords.ts", ["dashboard", "files", "security"], "the words of the slots `dashboard.panel`, `security.container` and the `files.*` slots, which those plugins own"),
  row("shell/src/state/starterStrings.ts", ["dashboard", "files", "git", "terminal"], "the name and line of each starter's plugin"),
  row("shell/src/state/starters.ts", ["dashboard", "files", "git", "terminal"], "STARTERS: the plugins the New workspace dialog offers to start with"),
  row("shell/src/state/webLinks.ts", ["browser"], "BROWSER_SCHEME: web links open in the tab of the plugin owning the Browser plugin's `browser:` scheme; to become a role of the contract"),
  row("shell/src/state/workspaceImages.ts", ["files"], "FILES_PLUGIN: images in Markdown are read through the Files plugin's `file.image` handler (the constant is also used by promptText.ts and DiffView.tsx)"),
];
