// The plugin host's words, by key, in one place (the shell has no i18n layer yet: wiki, UI
// component guidelines, "What exists"): a plugin's process state, the idle stop, its programs
// (Detect again, the missing-program toast) and its Usage section. Names, paths and versions are
// the plugin's or the computer's and are shown as they are.

import { catalogue } from "./catalog";

const EN = {
  // Process states
  "state.running": "Running",
  "state.starting": "Starting…",
  "state.idle": "Not started yet",
  "state.keeps": "keeps running",
  "state.keepsTitle": "Its manifest sets backend.keepAlive: it is never stopped for being idle",
  "state.idleMeta": "starts when needed",
  "state.stoppedIdle": "Stopped: idle",
  "state.stoppedIdleMeta": "starts again when needed",
  "state.stoppedIdleTitle.one": "Stopped after {count} idle minute (Settings › Workspace › Limits). Its next tool call, view or status item starts it again.",
  "state.stoppedIdleTitle.other": "Stopped after {count} idle minutes (Settings › Workspace › Limits). Its next tool call, view or status item starts it again.",
  "state.stoppedIdleTitleNever": "Stopped while idle. Its next tool call, view or status item starts it again.",
  "state.failed": "Failed",
  "state.failedMeta": "waits for Reload",
  "state.noBackend": "No process",
  "state.noBackendMeta": "this plugin has no backend",
  "state.in": "in {workspace}",
  "state.reload": "Reload",
  "state.reloading": "Reloading…",
  "state.settings": "Settings",
  "state.settingsLabel": "Settings of {plugin}",
  "status.notRunning": "(not running: {plugin} stopped while idle; it starts again when needed)",
  // A view that failed in the top bar: its icon's name and tooltip, and its menu
  "view.failed": "{plugin}'s view failed: {reason}",
  "view.failedMenu": "{plugin}'s failed view",
  // This workspace › Plugins that sit idle
  "idle.h": "Plugins that sit idle",
  "idle.lede": "A plugin runs as its own process, started when something needs it: a tool call, a view, a status item. One left unused is stopped to free memory, and starts again the next time it is needed; nothing it saved is lost.",
  "idle.field": "Stop idle plugins after",
  "idle.hint": "Default {minutes} minutes, at most {max}. A plugin that asks to keep running is never stopped.",
  "idle.unit": "minutes",
  "idle.fieldLabel": "Stop idle plugins after, in minutes",
  "idle.never": "Never",
  "idle.neverLabel": "Never stop idle plugins",
  "idle.save": "Save",
  "idle.saving": "Saving…",
  "idle.saved": "Saved.",
  "idle.unchanged": "Nothing to save: this is the value in use.",
  "idle.failed": "The idle stop was not saved: {message}",
  "idle.empty": "Enter a number of minutes, {min} to {max}.",
  "idle.whole": "Enter a whole number of minutes, {min} to {max}.",
  "idle.tooMany": "Enter at most {max} minutes.",
  "idle.tooFew": "Enter at least {min} minute.",
  "idle.listH": "Plugins in {workspace} now",
  "idle.listCount.one": "{count} plugin",
  "idle.listCount.other": "{count} plugins",
  "idle.listLabel": "Plugins in {workspace} and their state",
  "idle.listEmpty": "No plugin is added to {workspace}.",
  "idle.listLoading": "Loading the plugins…",
  "idle.listFailed": "The plugins could not be listed: {message}",
  "idle.keepNote": "“Keeps running” comes from a plugin's manifest (backend.keepAlive).",
  // Programs
  "prog.h": "Programs in {workspace}",
  "prog.lede": "· found on PATH when it was added; Papote runs them from these paths only",
  "prog.found": "✓ found",
  "prog.missing": "missing",
  "prog.notInstalled": "not installed",
  "prog.optionalMeta": "Optional: the plugin works without it, or runs it another way. Install it, then detect again, to use it.",
  "prog.tooOld": "too old",
  "prog.tooNew": "too new",
  "prog.unknownVersion": "version unknown",
  "prog.version": "version {version}",
  "prog.needs": "needs {range}",
  "prog.missingMeta": "Not found on PATH. Install it, then detect again.",
  "prog.tooOldMeta": "Update it, then detect again; meanwhile it is not run.",
  "prog.tooNewMeta": "Newer than this plugin accepts; meanwhile it is not run.",
  "prog.unknownMeta": "Its version could not be read; it is run anyway.",
  "prog.detect": "Detect again",
  "prog.detecting": "Detecting…",
  "prog.detectNote": "Looks on PATH again and checks each version; Papote installs nothing.",
  "prog.detected": "✓ Detected {time}",
  "prog.detectFailed": "Detect again failed: {message}",
  "prog.none": "Not detected yet in {workspace}.",
  // The missing-program toast
  "toast.missing": "{plugin} can't find {program}",
  "toast.later": "Later",
  "toast.detected": "Detected again.",
  // Usage
  "use.h": "Usage",
  "use.lede": "in {workspace} · counted by Papote as {plugin} works",
  "use.window": "Window",
  "use.24h": "24 h",
  "use.7d": "7 days",
  "use.all": "All kept",
  "use.allTitle": "Everything Papote still keeps of {workspace}'s Activity",
  "use.loading": "Counting…",
  "use.failed": "The usage could not be counted: {message}",
  "use.retry": "Try again",
  "use.network": "Network requests",
  "use.proxy": "Proxy connections",
  "use.programs": "Program runs",
  "use.secrets": "Secret reads",
  "use.files": "File accesses",
  "use.refusals": "Refusals",
  "use.failures": "Failures",
  "use.bytes": "{size}",
  "use.noBytes": "no bytes counted",
  "use.empty": "Nothing counted in this window.",
  "use.note": "A secret “read” is the plugin's own code asking for the value; a use by reference puts it in a request without the plugin seeing it.",
  "use.activity": "See each one in Activity, filtered to {plugin} ›",
  "use.notAdded": "Usage is counted once {plugin} is added to {workspace}.",
} as const;

export type PluginLifeKey = keyof typeof EN;

const words = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const pl = words.t;
/** The text of `base`'s plural form for `count` (`{count}` is put in too). */
export const plCount = words.count;

/** Why a plugin is stopped, after `minutes` idle (Settings › This workspace); 0 or less: idle with no count. */
export function idleStoppedTitle(minutes: number): string {
  return minutes <= 0 ? pl("state.stoppedIdleTitleNever") : words.count("state.stoppedIdleTitle", minutes);
}
