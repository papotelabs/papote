// The words of the dev loop's restart (wiki: Backend design › The dev loop; mockup generic
// restart-request.html): the app action's button and its note, the pre-flight, the failed-rebuild
// toast. The shell has no i18n layer yet (wiki: UI component guidelines, "What exists"), so this is
// their English catalogue: named placeholders, counts by `Intl.PluralRules`.

import { fill, plural } from "./catalog";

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
} as const;

export type DevLoopStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function dl(key: DevLoopStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** `1 conversation is working`, `3 conversations are working`. */
export function workingHeading(count: number): string {
  return plural(EN, "pf.running", count);
}
