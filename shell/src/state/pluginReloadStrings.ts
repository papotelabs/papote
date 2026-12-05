// The words of Reload on a source row and of the new-permissions confirmation, by key, in one
// place (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists"). Plugin
// and workspace names are shown as they are.

const EN = {
  // The source row
  "row.reload": "Reload",
  "row.reloading": "Reloading…",
  "row.reloadLabel": "Reload {source}",
  "row.reloadTitle": "Read each plugin's plugin.json again and restart it where it is added",
  "row.noPlugin": "No plugin to reload.",
  "row.done.one": "{count} plugin reloaded.",
  "row.done.other": "{count} plugins reloaded.",
  "row.kept": "Kept as before: {plugins}.",
  "row.waiting": "Some plugins ask for more than they were granted.",
  "row.review": "Review",
  // Why one plugin's reload was refused
  "err.invalid": "{plugin}: {message}",
  "err.notFound": "{plugin} is no longer among the plugins Papote found: restart Papote to read the folder again.",
  "err.disconnected": "Not connected to Papote's backend. Try again once it is back.",
  "err.other": "{plugin} could not be reloaded.",
  // The confirmation
  "dlg.title": "Grant what the reloaded plugins ask for?",
  "dlg.lede": "Their new manifests ask for more than they were granted. Until you grant it, each runs with what it had before, in each workspace.",
  "dlg.in": "in {workspace}",
  "dlg.grant": "Grant in {workspace}",
  "dlg.granting": "Granting…",
  "dlg.granted": "Granted in {workspace}.",
  "dlg.changed": "{plugin} changed since this was shown, so nothing was granted. Reload it to see what it asks for now.",
  "dlg.reloadAgain": "Reload {plugin} again",
  "dlg.nothingNew": "{plugin} was reloaded and asks for nothing new now.",
  "dlg.busy": "Another change to {workspace}'s plugins is under way. Try again in a moment.",
  "dlg.notAdded": "{plugin} is no longer added to {workspace}.",
  "dlg.failed": "{plugin} could not be granted this: {message}",
  "dlg.done": "Done",
  "dlg.notNow": "Not now",
} as const;

export type PluginReloadKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function rl(key: PluginReloadKey, values: Record<string, string | number> = {}): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? new Intl.NumberFormat().format(value) : value;
  });
}

/** The plural rules of the words above: English until there is a catalogue per locale. */
const PLURALS = new Intl.PluralRules("en");

/** "1 plugin reloaded.", "3 plugins reloaded.", in the plural form English picks (0 is plural). */
export function reloadedCount(count: number): string {
  return rl(PLURALS.select(count) === "one" ? "row.done.one" : "row.done.other", { count });
}
