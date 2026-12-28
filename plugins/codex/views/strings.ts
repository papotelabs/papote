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
  reading: "Reading the Codex CLI…",
  readingStatus: "Reading OpenAI's status…",

  cliHeading: "Codex CLI",
  found: "Found",
  signedIn: "Signed in",
  notSignedIn: "Not signed in",
  unusable: "Cannot be used",
  factVersion: "Version",
  factProgram: "Program",
  factSignIn: "Signed in with",
  unknown: "Not said",
  pluginSettings: "Settings › Plugins › Codex",
  noCli: "No Codex CLI yet",
  // Both remedies are on the plugin's page, under What it may touch: Grant again beside a program its manifest asks for and the grant lacks, Detect again for the granted ones.
  notGrantedText: "Install the Codex CLI with {command} (see {guide}), then press Grant again beside program:codex, or Detect again when it is already granted, under What it may touch in {settings}, and Refresh here.",
  missingText: "Install the Codex CLI with {command} (see {guide}), then press Detect again, under What it may touch in {settings}, and Refresh here.",
  notGrantedShort: "Install the Codex CLI, then press Grant again beside program:codex, or Detect again when it is already granted, under What it may touch in {settings}.",
  missingShort: "Install the Codex CLI, then press Detect again, under What it may touch in {settings}.",
  installCommand: "npm install -g @openai/codex",
  installGuide: "github.com/openai/codex",
  cliSub: "Read by running codex --version. Papote's Codex provider is set in {providers}.",
  problem: "The Codex CLI cannot be used: {problem}",
  lookingAgain: "Running codex --version again…",
  cliFailed: "Could not read the Codex CLI's state: {reason}",

  authHeading: "Sign-in",
  authLater: "Shows once the Codex CLI is found.",
  notRead: "Not read",
  signInNote: "This plugin cannot read how Codex is signed in yet: Papote's Codex provider checks it, in {providers}. To sign in, run {command} in a terminal.",
  signedOut: "The Codex CLI is not signed in: Papote's Codex provider will not answer until it is.",
  signIn: "Run {command} in a terminal, then press Detect in {providers}.",
  signInCommand: "codex login",

  limitsHeading: "Usage limits",
  limitsNone: "The Codex CLI does not report your plan or its usage limits to other programs: {command} says only how it is signed in, so Papote has none to show.",
  limitsCommand: "codex login status",
  limitsWhere: "Codex shows them itself with /status, in a Codex session.",
  limitsShort: "Usage limits: not reported by the Codex CLI.",

  svcHeading: "Service status",
  svcLink: "status.openai.com",
  svcFailed: "Could not read OpenAI's status: {reason}.",
  allOk: "All systems operational",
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
