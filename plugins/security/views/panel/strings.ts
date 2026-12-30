// The words of the Security plugin's Dashboard panel, by key with named placeholders (wiki: UI
// component guidelines › 1. Text: i18n). English only until Papote gives plugins catalogues: a
// locale without its own falls back to English, while numbers and plurals follow the view's locale.

import { catalogue, type Words } from "@papote/plugin/view";

const EN = {
  loading: "Reading the last scans…",
  problem: "The findings could not be read: {reason}",
  unreadable: "the plugin answered something this panel cannot read",
  retry: "Retry",
  notLoaded: "Findings not loaded",
  sectionsLabel: "Open findings by section",
  secrets: "Secrets",
  dependencies: "Dependencies",
  code: "Code",
  infrastructure: "Infrastructure",
  "open.one": "{count} open",
  "open.other": "{count} open",
  critical: "critical",
  high: "high",
  medium: "medium",
  low: "low",
  noOpenTitle: "No open findings",
  noOpenText: "Only what the checks and scanners that ran could see.",
  notRunTitle: "Nothing checked yet",
  notRunText: "Opening the Security tab runs the leak checks.",
  runningTitle: "The leak checks are reading the repository",
  runningText: "What they find shows here once they end.",
  failedTitle: "The leak checks failed",
  failedText: "The Security tab says why; Scan again there runs them again.",
  interruptedTitle: "The leak checks were cut short",
  interruptedText: "The plugin was restarted while they ran: Scan again in the Security tab reads the repository.",
  checksOutOfDateTitle: "The leak checks read an older commit",
  checksOutOfDateText: "What was committed or checked out since is not read: Scan again in the Security tab reads the repository as it is now.",
  notAllLookedTitle: "Nothing open so far",
  notAllLookedText: "Some scanners that are on have not read the repository as it is now: what they would find is not counted.",
  truncated: "Some findings past a check's limit were left out.",
  notLookedLabel: "Not looked at the repository as it is now",
  notLookedTitle: "Not looked at the current commit",
  allLooked: "Every scanner that is on has read the current commit.",
  checks: "Leak checks",
  running: "running",
  starting: "starting",
  notRun: "not run",
  outOfDate: "out of date",
  failed: "failed",
  stopped: "stopped",
  interrupted: "interrupted",
  unavailable: "unavailable",
  allOffTitle: "Every scanner is off",
  allOffText: "Only the built-in leak checks look at the repository.",
  turnOn: "Turn scanners on",
  imageBuilding: "Building the scanners image: the scanners wait for it.",
  imageFailed: "The scanners image could not be built: the Security tab says why.",
  openSecurity: "Open Security",
} as const;

export type PanelKey = keyof typeof EN;
export type PanelWords = Words<PanelKey>;

const words = catalogue<PanelKey>(EN);

/** The panel's words in `locale`. */
export function panelWords(locale: string): PanelWords {
  return words(locale);
}
