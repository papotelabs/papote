// The Security tab's words, by key with named placeholders, and the locale's dates (wiki: UI
// component guidelines › 1. Text: i18n). English only until Papote gives plugins catalogues: a
// locale without its own falls back to English, while numbers, plurals and dates follow the
// view's locale all the same.

import { catalogue, type Words } from "@papote/plugin/view";

const EN = {
  title: "Security",
  scansBar: "Scans",
  moreScanActions: "More scan actions",
  reading: "Reading…",
  scanAgain: "Scan again",
  runAll: "Run all",
  runAllCount: "Run all ({count})",
  stopAllCount: "Stop all ({count})",
  turnScannersOn: "Turn scanners on…",
  layout: "Scanners and findings",
  scannersPane: "Scanners",
  findingsPane: "Findings",
  findingsBar: "Findings shown",
  allScanners: "All scanners",
  leakChecks: "Leak checks",
  "openFindings.one": "{count} finding",
  "openFindings.other": "{count} findings",
  problemOf: "{scanner}: {problem}",
  problemFailed: "The last run failed",
  problemInterrupted: "The last run was interrupted",
  problemOutOfDate: "Out of date",
  problemUnavailable: "Not available here",
  outOfDateText: "Its findings are of an older commit: run it again to read the repository as it is now.",
  activityOf: "{scanner}: {text}",
  notesTitle: "Notes",
  scannersIntro: "The leak checks and the history are read when this tab opens and on Scan again.",
  scannersOutro: "A scanner that is off, running or out of date has not looked at the repository as it is now.",
  checksRunning: "Leak checks: reading the repository…",
  checksDone: "Leak checks: read at {time}.",
  checksNotRun: "Leak checks: not read yet.",
  checksFailed: "Leak checks could not run: {message}",
  checksInterrupted: "Leak checks: the plugin was restarted while it read the repository. Scan again to read it.",
  historyProgress: "History: {read} of {total} commits read so far.",
  imageBuildingStep: "Building the scanners image… {step}",
  imageFailed: "The scanners image could not be built: {message}",
  imageFailedUnknown: "see the scanner's message",
  ranInDocker: "Ran in the scanners Docker image.",
  scannerNow: "{says} Now: {step}.",
  stateRunning: "running",
  stateQueued: "starting",
  stateOk: "ok",
  stateOutOfDate: "out of date",
  stateFailed: "failed",
  stateInterrupted: "interrupted",
  stateStopped: "stopped",
  stateUnavailable: "unavailable",
  stateNotRun: "not run",
  stateOff: "off",
  run: "Run",
  runAgain: "Run again",
  tryAgain: "Try again",
  stop: "Stop",
  turnOn: "Turn on…",
  showDetails: "Show details",
  hideDetails: "Hide details",
  "notes.one": "{count} note",
  "notes.other": "{count} notes",
  "noteFiles.one": "{message} — {count} file",
  "noteFiles.other": "{message} — {count} files",
  showMore: "Show {count} more",
  showFewer: "Show fewer",
  sectionChip: "{section} {count}",
  showSafe: "Show marked safe ({count})",
  secrets: "Secrets",
  dependencies: "Dependencies",
  code: "Code",
  infrastructure: "Infrastructure",
  readingRepository: "Reading the repository",
  emptyTitle: "Nothing found here",
  emptyText: "Only what the scanners that ran could see: a scanner that is off or out of date says nothing.",
  checksTruncated: "Some findings past a check's limit were left out.",
  reachStaged: "Not committed yet: the next commit takes it.",
  reachUncommitted: "Only on disk: git add would take it.",
  reachUnignored: "Not ignored: git add . would commit it.",
  reachHistory: "Removed from the files, still in the history.",
  reachCommitted: "Committed.",
  foundBy: "found by {sources}",
  pushed: "pushed",
  verified: "confirmed live by its provider",
  addedIn: "added in {commit}",
  fix: "Fix: {fix}",
  markedSafe: "✓ Marked safe: “{reason}”",
  openInFiles: "Open in Files",
  readMore: "Read more",
  markSafe: "Mark safe…",
  takeBack: "Take back",
  markTitle: "Mark safe",
  whatIsSafe: "What is safe",
  thisFinding: "This finding",
  wholeFolder: "Every finding under {folder}",
  why: "Why it is safe (required)",
  whyPlaceholder: "What you checked: a fixture, a documented test value, a local-only password…",
  keptWhere: "Kept in .papote/security-allow.json, committed so the team sees it. The finding stays listed, greyed, with your reason.",
  cancel: "Cancel",
  confirmMark: "Mark safe",
  consentTitle: "Turn on TruffleHog?",
  consentText:
    "TruffleHog sends each secret it finds in the history to the service it belongs to (GitHub, AWS…) to learn whether it still works, and lists only the ones that do. Those secrets leave this machine.",
  consentWhere: "It is turned on in the plugin's settings.",
  keepOff: "Keep it off",
  accept: "I accept: open the settings",
  stopFailed: "Could not stop: {reason}",
} as const;

export type Key = keyof typeof EN;
export type SecurityWords = Words<Key>;

const words = catalogue<Key>(EN);

/** The words of `locale`. */
export function strings(locale: string): SecurityWords {
  return words(locale);
}

/** A time of day in `locale`, with the date when it is not today. */
export function timeOf(ms: number, locale: string, now = Date.now()): string {
  const at = new Date(ms);
  const sameDay = new Date(now).toDateString() === at.toDateString();
  const options: Intl.DateTimeFormatOptions = sameDay ? { timeStyle: "short" } : { dateStyle: "medium", timeStyle: "short" };
  return new Intl.DateTimeFormat(locale, options).format(at);
}
