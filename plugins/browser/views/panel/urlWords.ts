// The URL check panel's words, by key (wiki: UI component guidelines › 1. Text: i18n). English only
// until Papote gives plugins catalogues: a locale without its own falls back to `en`. Addresses,
// titles and the core's messages are data, shown as they are.

import { catalogue } from "@papote/plugin/view";

const EN = {
  emptyTitle: "No URL to check",
  emptyText: "Set the address this panel checks, and how often.",
  setUrl: "Set the URL",
  settings: "Panel settings",
  url: "URL to check",
  urlHint: "localhost:5173, docs.rs… A local address, or a host listed in the Browser plugin's setting “Other hosts agents may open”.",
  urlInvalid: "Type an http or https address, without a user or password.",
  minutes: "Check every",
  minutesUnit: "min",
  save: "Save",
  saving: "Saving…",
  cancel: "Cancel",
  saveFailed: "The settings could not be saved: {reason}",
  checkNow: "Check now",
  checking: "Checking…",
  first: "Checking for the first time…",
  hidden: "Not checked yet: it checks while the panel is shown.",
  up: "Up",
  down: "Down",
  unknown: "Loaded, no status code",
  status: "Status code",
  time: "Response time",
  ms: "{ms} ms",
  title: "Page title",
  untitled: "(no title)",
  landed: "Leads to",
  problems: "Problems on the page",
  noProblems: "None",
  "consoleErrors.one": "{count} error message",
  "consoleErrors.other": "{count} error messages",
  "exceptions.one": "{count} script error",
  "exceptions.other": "{count} script errors",
  "failedRequests.one": "{count} file that did not load",
  "failedRequests.other": "{count} files that did not load",
  "blockedRequests.one": "{count} file from a host not allowed",
  "blockedRequests.other": "{count} files from hosts not allowed",
  checked: "Last checked",
  every: "Every {minutes} min",
  thumbnail: "The page at {url}: open it in the Browser tab",
  hostTitle: "Not checked: this host is not allowed",
  hostText: "A check reaches localhost, 127.0.0.1 and [::1], and the hosts listed in the Browser plugin's setting “Other hosts agents may open”. Add this host there to check it.",
  hostLink: "Open the Browser plugin's settings",
  timeout: "Did not answer in time",
  failed: "The check failed",
  badAnswer: "The check's answer could not be read.",
  details: "Details",
} as const;

export type Key = keyof typeof EN;
export const words = catalogue<Key>(EN);
export type Words = ReturnType<typeof words>;
