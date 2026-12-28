// The words of the dev loop's restart (wiki: Backend design › The dev loop; mockup generic
// restart-request.html): the app action's button and its note, the pre-flight, the failed-rebuild
// toast, and the DEV pill with its menu (mockup dev-build-marker). The shell has no i18n layer yet (wiki: UI component guidelines, "What exists"), so this is
// their English catalogue: named placeholders, counts by `Intl.PluralRules`.

import { catalogue } from "./catalog";

const EN = {
  "act.restart": "Rebuild and restart",
  "act.restartTitle": "Rebuilds papote-app and restarts it; asks first while turns are working",
  "act.inactive": "Works only when papote-app runs in its dev loop",
  "act.unknown": "This Papote does not know this action; it may need an update.",
  "act.waiting": "Papote restarts once the working conversations finish. Press again to change that.",
  "act.restarting": "Restarting…",
  "act.failed": "Papote could not restart: {message}",
  "pf.title": "Rebuild and restart Papote?",
  "pf.wait": "Restart when they finish",
  "pf.now": "Restart now",
  "pf.cancel": "Cancel",
  "pf.waitNote": "Papote waits for {whom}, then rebuilds and restarts.",
  "pf.nowNote": "They stop; you can resume them.",
  "pf.nowNoteClear": "Papote closes, rebuilds and opens again.",
  "pf.unknown": "Papote cannot tell whether conversations are working in {workspaces}. If one is, restarting now stops it.",
  "pf.clear": "No conversation is working now.",
  "pf.meta": "{workspace} · working · last change {ago}",
  "pf.running.one": "{count} conversation is working",
  "pf.running.other": "{count} conversations are working",
  "failed.title": "The rebuild failed: Papote is running the previous build",
  "failed.detail": "The compiler's output is in {path}",
  "failed.open": "Open log",
  "failed.openFailed": "The log could not be opened: {message}",
  "pill.title": "DEV: development build, run from source",
  "pill.failed": "DEV: development build, the rebuild failed: Papote is running the previous build",
  "pill.requested": "DEV: development build, an agent asked for a rebuild and restart",
  "pill.menu": "Dev loop",
  "pill.reload": "Reload window",
  "pill.reloadDetail": "Loads the page again; rebuilds nothing",
  "pill.log": "Show last failed build log",
  "pill.noLog": "The last rebuild did not fail",
  "pill.waiting": "Waiting for the working conversations to finish",
  "pill.asked": "An agent asked for it",
  "pill.previous": "Papote is running the previous build",
} as const;

export type DevLoopStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
const strings = catalogue(EN);

export const dl = strings.t;

/** Why Rebuild and restart cannot be pressed now, in words; null when it can. */
export function restartBlockText(block: "inactive" | "restarting" | null): string | null {
  if (block === null) return null;
  return block === "inactive" ? dl("act.inactive") : dl("act.restarting");
}

/** `1 conversation is working`, `3 conversations are working`. */
export function workingHeading(count: number): string {
  return strings.count("pf.running", count);
}
