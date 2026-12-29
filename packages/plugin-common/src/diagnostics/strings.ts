// The Diagnostics panel's words, by key with named placeholders (wiki: UI component guidelines ›
// 1. Text: i18n). English only until Papote gives plugins catalogues: a locale without its own
// falls back to `en`, while numbers follow the view's locale all the same. `{server}` is the
// language server's name as the backend gives it, so the words are the same in the Rust and the
// TypeScript plugins, which share this file.

import { catalogue, type Words } from "@papote/plugin/view";

const EN = {
  reading: "Reading the diagnostics…",
  notLoaded: "Diagnostics not loaded",
  retry: "Retry",
  "state.running": "Running",
  "state.busy": "Busy",
  "state.notRunning": "Not running",
  "state.missing": "Not installed",
  "state.failed": "Did not start",
  "errors.one": "{count} error",
  "errors.other": "{count} errors",
  "warnings.one": "{count} warning",
  "warnings.other": "{count} warnings",
  "files.one": "in {count} file",
  "files.other": "in {count} files",
  "notRunning.title": "{server} is not running",
  "notRunning.text": "It starts when an agent or the Files editor needs it, and its errors and warnings show here then.",
  start: "Start {server}",
  starting: "Starting {server}…",
  "missing.title": "{server} is not installed",
  "failed.title": "{server} did not start",
  // The place the backend's reason names ("under What it may touch in Settings › Plugins › TypeScript"), in the same words.
  settings: "Settings › Plugins › {plugin}",
  "none.title": "No problems",
  "none.text": "No errors or warnings in the files {server} has looked at.",
  "none.busy": "{server} is still {busy}: more may come.",
  problems: "Problems, errors first",
  more: "The first {shown} of {total}.",
  "severity.error": "error",
  "severity.warning": "warning",
  at: "{path}:{line}",
  readFailed: "The diagnostics could not be read: {reason}",
  unreadable: "an answer this panel cannot read",
} as const;

export type Key = keyof typeof EN;
export type Strings = Words<Key>;

/** The panel's words in `locale`. */
export const strings: (locale: string) => Strings = catalogue<Key>(EN);
