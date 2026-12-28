// The Codex plugin's words, for its tab and its Dashboard panel, by key with named placeholders,
// and the locale's numbers, plurals, times and relative ages (wiki: UI component guidelines ›
// 1. Text: i18n). English only until Papote gives plugins catalogues: a locale without its own
// falls back to `en`, while numbers, dates and plurals follow the view's locale all the same. The
// pattern is the Claude plugin's. A sentence that holds an element (a link, a command) is one
// string too, its element a placeholder that `rich` fills.

import { createStrings, type CoreStrings } from "@papote/plugin/provider";

const EN = {
  title: "Codex",
  intro: "The OpenAI Codex CLI on this computer, and the status of OpenAI's services.",
  refresh: "Refresh",
  actions: "Codex actions",
  moreActions: "More actions",
  lookAgain: "Look again",
  reading: "Reading…",
  readAt: "Status read at {time}",
  "every.one": "asked every minute",
  "every.other": "asked every {count} minutes",

  cliHeading: "Codex CLI",
  found: "Found",
  notFound: "Not found",
  signedIn: "Signed in",
  notSignedIn: "Not signed in",
  unusable: "Cannot be used",
  factVersion: "Version",
  factProgram: "Program",
  factSignIn: "Signed in with",
  factPlan: "Plan",
  factDetected: "Checked",
  unknown: "Not said",
  notRead: "Not read by this plugin",
  notReported: "Not reported by the Codex CLI",
  signInNote: "This plugin cannot read how Codex is signed in yet: Papote's Codex provider checks it, in {providers}.",
  providers: "Settings › Providers & models",
  missing: "No codex program was found for this plugin. Install the Codex CLI, use Detect again in Settings › Marketplace › Codex, then look again.",
  notInstalled: "The Codex CLI is not found.",
  signedOut: "The Codex CLI is not signed in: Papote's Codex provider will not answer until it is.",
  signIn: "Run {command} in a terminal, then press Detect in {providers}.",
  signInCommand: "codex login",
  problem: "The Codex CLI cannot be used: {problem}.",
  lookingAgain: "Running codex --version again…",
  cliFailed: "Could not read the Codex CLI's state: {reason}",

  limitsHeading: "Usage limits",
  limitsNone: "The Codex CLI does not report your plan or its usage limits to other programs: {command} says only how it is signed in, so Papote has none to show.",
  limitsCommand: "codex login status",
  limitsWhere: "Codex shows them itself with /status, in a Codex session.",
  limitsShort: "Usage limits: not reported by the Codex CLI.",

  svcHeading: "Service status",
  svcLink: "status.openai.com",
  svcFailed: "Could not read OpenAI's status: {reason}.",
  allOk: "All systems operational",
  statusFoot: "Updated {time} · {every}",
  footNoIncident: "{foot}. No open incident.",
  incidentMeta: "{status} · {impact} impact · updated {time}",
  incidents: "Open incidents",

  "svc.operational": "Operational",
  "svc.degraded_performance": "Degraded performance",
  "svc.partial_outage": "Partial outage",
  "svc.major_outage": "Major outage",
  "svc.under_maintenance": "Under maintenance",
  "inc.investigating": "Investigating",
  "inc.identified": "Identified",
  "inc.monitoring": "Monitoring",
  "inc.resolved": "Resolved",
  "inc.scheduled": "Scheduled",
  "inc.in_progress": "In progress",
  "inc.verifying": "Verifying",
  "inc.completed": "Completed",

  openTab: "Open the Codex tab",
  servicesHeading: "Services",
  cliLine: "Codex CLI {version}",

  justNow: "just now",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale; `word` knows the status page's families `svc` and `inc`. */
export type Strings = CoreStrings<Key, "svc" | "inc">;

export function strings(locale: string): Strings {
  return createStrings<Key, "svc" | "inc">(locale, EN, CATALOGUES);
}
