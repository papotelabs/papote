// The words of Reload on a source row and of the new-permissions confirmation, by key, in one
// place (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists"). Plugin
// and workspace names are shown as they are.

import { catalogue } from "./catalog";

const EN = {
  // The source row
  "row.reload": "Reload",
  "row.reloading": "Reloading…",
  "row.reloadLabel": "Reload {source}",
  "row.theSource": "The source",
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
  "dlg.notAdded": "{plugin} is no longer added to {workspace}.",
  "dlg.failed": "{plugin} could not be granted this: {message}",
  "dlg.done": "Done",
  "dlg.notNow": "Not now",
  // The same confirmation after an install or an update
  "upd.title": "Grant what the updated plugins ask for?",
  "upd.lede": "Their new versions ask for more than they were granted. Until you grant it, each runs with what it had before, in each workspace.",
  // The same confirmation when the window connects: manifests changed while Papote was closed
  "start.title": "Updated plugins ask for more",
  "start.lede": "Some plugins were updated and ask for permissions they do not have yet. Until you grant them, parts of these plugins may not work.",
  "start.checkAgain": "Check {plugin} again",
  "start.checking": "Checking…",
  "start.nothingNew": "{plugin} asks for nothing new now.",
  "start.checkFailed": "{plugin} could not be checked again.",
  "dlg.none": "Nothing is left to grant.",
  // Said where closing dismisses what is left
  "dlg.later": "Not now leaves the rest ungranted and stops asking. You can still grant it later on the plugin's page, with Grant again.",
} as const;

export type PluginReloadKey = keyof typeof EN;

const words = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const rl = words.t;

/** "1 plugin reloaded.", "3 plugins reloaded.", in the catalogue's plural form (0 is plural). */
export function reloadedCount(count: number): string {
  return words.count("row.done", count);
}
