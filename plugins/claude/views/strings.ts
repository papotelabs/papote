// The Claude plugin's words, for its tab and its Dashboard panel, by key with named placeholders,
// and the locale's numbers, plurals, times and relative ages (wiki: UI component guidelines ›
// 1. Text: i18n). English only until Papote gives plugins catalogues: a locale without its own
// falls back to `en`, while numbers, dates and plurals follow the view's locale all the same. The
// pattern is the demo plugin's `views/strings.ts`. A sentence that holds an element (a link, a
// command) is one string too, its element a placeholder that `rich` fills.

import { createStrings, type CoreStrings } from "@papote/plugin/provider";

const EN = {
  title: "Claude",
  intro: "Claude Code on this computer, how much of your plan its turns have used, and the status of Claude's services.",
  refresh: "Refresh",
  actions: "Claude actions",
  moreActions: "More actions",
  reading: "Reading Claude Code…",
  readingQuota: "Reading the plan quota…",
  readingStatus: "Reading Claude's status…",

  cliHeading: "Claude Code",
  found: "Found",
  signedIn: "Signed in",
  notSignedIn: "Not signed in",
  unusable: "Cannot be used",
  factVersion: "Version",
  factProgram: "Program",
  factPlan: "Plan",
  factMethod: "Signed in with",
  factAccount: "Account",
  accountOrg: "{email} · {org}",
  unknown: "Not said",
  cliSub: "As Papote's Claude Code provider detected it. Another program is set in {providers}.",
  noCli: "No Claude Code yet",
  missing: "Install Claude Code, or give its path in {providers}, then press Refresh.",
  authHeading: "Sign-in",
  authLater: "Shows once Claude Code is found.",
  signedOut: "Claude Code is not signed in to a Claude plan: Papote's Claude Code provider will not answer until it is.",
  signIn: "Run {command} in a terminal, then press Detect in {providers}.",
  signInCommand: "claude auth login",
  problem: "Claude Code cannot be used: {problem}",
  lookingAgain: "Looking for Claude Code again: this takes up to 10 seconds.",
  cliFailed: "Could not read Claude Code's state: {reason}",
  cliNotLoaded: "Claude Code's state not loaded",

  quotaHeading: "Plan quota",
  quotaHeadingPlan: "Plan quota · {plan}",
  asOf: "As of the last Claude Code turn, {age}",
  noTurn: "No Claude Code turn yet: the quota shows after your first one.",
  noTurnText: "Each turn of a conversation on Claude Code brings back how much of the plan is used.",
  fiveHour: "Five hours",
  sevenDay: "Seven days, all models",
  sevenDayShort: "Seven days",
  sevenDayOverage: "Seven days, with extra usage",
  modelWeek: "Seven days, {model}",
  used: "{percent} used",
  reset: "Reset",
  resetText: "Reset at {time}: the next turn reports the new use.",
  resetsIn: "Resets in {duration}",
  resetsInAt: "Resets in {duration} · {time}",
  near: "Near the limit",
  noWindow: "The last report gave no window.",
  limitReached: "Limit reached: Claude Code turns stop until it resets.",
  overage: "Paid extra usage is in use.",
  quotaFailed: "Could not read the plan quota: {reason}",
  quotaNotLoaded: "Plan quota not loaded",
  quotaSlow: "Claude Code is slow to answer: the plan quota is still being read…",
  quotaUpdating: "Being updated: Claude Code is reading the quota again.",
  quotaTooSlow: "Claude Code did not answer within a minute",
  quotaNone: "Claude Code gave no plan quota",

  svcHeading: "Service status",
  svcLink: "status.claude.com",
  svcFailed: "Could not read Claude's status: {reason}.",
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

  justNow: "just now",
  durDays: "{d}d {h}h",
  durHours: "{h}h {m}m",
  durMinutes: "{m}m",
  durLess: "less than a minute",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** A word family (`svc`, `inc`) of the status page. */
type Family = "svc" | "inc";

/** The words and formats of one locale. */
export interface Strings extends CoreStrings<Key, Family> {
  /** A share 0 to 1 as a percentage (`34%`). */
  percent(share: number): string;
  /** A day and a time (`Mon 24 Nov, 09:00`). */
  dayTime(ms: number): string;
}

export function strings(locale: string): Strings {
  const core = createStrings<Key, Family>(locale, EN, CATALOGUES);
  const percent = new Intl.NumberFormat(core.locale, { style: "percent", maximumFractionDigits: 0 });
  const dayTime = new Intl.DateTimeFormat(core.locale, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  return { ...core, percent: (share) => percent.format(share), dayTime: (ms) => dayTime.format(ms) };
}
