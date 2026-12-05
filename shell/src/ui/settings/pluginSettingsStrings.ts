// A plugin's settings page's words, by key, in one place (the shell has no i18n layer yet: wiki,
// UI component guidelines, "What exists"). Names and text from the manifest (a title, a
// description) are the plugin's and are shown as they are; these are the chrome around them.

const EN = {
  "nav.plugins": "Plugins in {workspace}",
  "page.lede": "Settings of {plugin} in {workspace}. Each workspace keeps its own.",
  "page.loading": "Loading {plugin}'s settings…",
  "page.failed": "{plugin}'s settings could not be loaded: {message}",
  "page.retry": "Try again",
  "page.notAdded": "{plugin} is not added to {workspace}, so it has no settings here.",
  "page.storePage": "Its store page",
  "page.none": "{plugin} has no settings.",
  "page.file": "Saved in {file}, in the workspace's folder: only what differs from the defaults. A text value here is plain text in a file that may be committed.",
  "page.fileError": "{file}: {reason} Its values are ignored until it is fixed; Papote does not rewrite a file you are editing.",
  "page.noFolder": "This workspace has no folder, so these settings cannot be saved.",
  "page.folderGone": "This workspace's folder is gone: the values last read stay in use and cannot be changed.",
  "page.settings": "Settings",
  "page.save": "Save",
  "page.saving": "Saving…",
  "page.saved": "Saved.",
  "page.unchanged": "Nothing to save: these are the values in use.",
  "page.fix": "Some values were not saved: see the fields marked.",
  "page.advanced.one": "{count} setting",
  "page.advanced.other": "{count} settings",
  "field.reset": "Reset to default",
  "field.default": "Default: {value}",
  "field.noDefault": "No default",
  "field.issue": "The file's value {value} is ignored: {reason}",
  "field.unknown": "{key} in the file is no setting of this plugin: kept, and ignored.",
  "field.approve": "Approve",
  "field.needsApproval": "The file sets {value}. It applies only once you approve it, because a value from the repository could run something.",
  "field.secret": "A secret: kept in Papote's secret store, not in this file. It is set where the plugin asks for it.",
  "field.unsupported": "This kind of setting cannot be edited here yet; edit {file} instead.",
  "list.add": "Add",
  "list.addLabel": "Add to {title}",
  "list.remove": "Remove {entry}",
  "list.empty": "None.",
  "list.browse": "Browse…",
  "list.browseLabel": "Browse… {title}",
  "list.glob": "Each line is a glob: * matches within a name, ** across folders, a trailing / a folder.",
  "list.already": "{entry} is in the list already.",
  "list.noFolder": "Set the workspace folder to browse for entries.",
  "list.dialog": "Add to {title}",
  "list.dialogConfirm": "Add",
  "path.label": "{title}, entry {n}",
  "lends.h": "What it lends {workspace}",
  "lends.loading": "Reading what {plugin} lends…",
  "lends.failed": "What {plugin} lends could not be read: {message}",
  "lends.none": "{plugin} lends nothing: no tab, pane, card, command, tool or agent.",
  "lends.more": "+{count} more",
  "touch.h": "What it may touch",
  "touch.lede": "Granted in {workspace} when it was added, with what you allowed since.",
  "touch.none.files": "Files: none",
  "touch.none.network": "Network: none",
  "touch.none.programs": "Programs: none",
  "touch.none.secrets": "Secrets: none",
  "touch.foundAt": "Found at {path}",
  "touch.notFound": "Not found when last detected",
  "touch.revokeLabel": "Revoke {entry}",
  "touch.confirmTitle": "Revoke {entry}?",
  "touch.confirm": "Revoke",
  "touch.cancel": "Cancel",
  "touch.revoking": "Revoking…",
  "touch.stops.files.read": "{plugin} will no longer be able to read {entry}.",
  "touch.stops.files.write": "{plugin} will no longer be able to read or write {entry}.",
  "touch.stops.files.cache": "{plugin} will no longer be able to use {entry} as a cache or config folder.",
  "touch.stops.network": "{plugin} will no longer be able to reach {entry}.",
  "touch.stops.programs.always": "{plugin} will no longer be able to run {entry}, which it needs in every workspace: what depends on it stops working here.",
  "touch.stops.programs.detect": "{plugin} will no longer be able to run {entry}.",
  "touch.stops.embed": "{plugin}'s pages will no longer be able to embed pages from {entry}.",
  "touch.stops.secret": "{plugin} will no longer be given the secret {entry}.",
  "touch.stops.host": "{plugin} will no longer be allowed to ask Papote: {entry}.",
  "touch.revoked": "Revoked {entry}.",
  "touch.restarted": "{plugin} was restarted so this applies.",
  "users.h": "Who uses it",
  "users.workspaces": "Workspaces it is added to",
  "users.here": "this page",
  "users.open": "Settings",
  "users.openLabel": "{plugin}'s settings in {workspace}",
  "users.loading": "Reading the workspaces…",
  "users.failed": "The workspaces could not be read: {message}",
  "users.plugins": "Plugins in {workspace} that need it",
  "users.pluginBadge": "plugin",
  "users.noPlugins": "No plugin in {workspace} needs it.",
  "log.h": "See its log",
  "log.lede": "Every address, program, secret and file {plugin} used or was refused in {workspace}, in the Activity pane.",
  "log.open": "Open {plugin}'s Activity",
} as const;

export type SettingsStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function st(key: SettingsStringKey, values: Record<string, string | number> = {}): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? new Intl.NumberFormat().format(value) : value;
  });
}

/** "1 setting", "3 settings", in the plural form the locale's rules pick. */
export function settingsCount(count: number): string {
  return st(new Intl.PluralRules().select(count) === "one" ? "page.advanced.one" : "page.advanced.other", { count });
}
