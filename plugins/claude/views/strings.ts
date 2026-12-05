// The Claude plugin's words, for its tab and its Dashboard panel, by key with named placeholders,
// and the locale's numbers, plurals, times and relative ages (wiki: UI component guidelines ›
// 1. Text: i18n). English only until Papote gives plugins catalogues: a locale without its own
// falls back to `en`, while numbers, dates and plurals follow the view's locale all the same. The
// pattern is the demo plugin's `views/strings.ts`. A sentence that holds an element (a link, a
// command) is one string too, its element a placeholder that `rich` fills.

import { richText, type Child, type RichPart } from "@papote/plugin/view";

const EN = {
  title: "Claude",
  intro: "Claude Code on this computer, how much of your plan its turns have used, and the status of Claude's services.",
  refresh: "Refresh",
  lookAgain: "Look again",
  reading: "Reading…",
  readAt: "Status read at {time}",
  "every.one": "asked every minute",
  "every.other": "asked every {count} minutes",

  cliHeading: "Claude Code",
  found: "Found",
  notFound: "Not found",
  signedIn: "Signed in",
  notSignedIn: "Not signed in",
  unusable: "Cannot be used",
  factVersion: "Version",
  factProgram: "Program",
  factPlan: "Plan",
  factMethod: "Signed in with",
  factDetected: "Detected",
  unknown: "Not said",
  cliSub: "As Papote's Claude Code provider detected it. Another program is set in {providers}.",
  providers: "Settings › Providers & models",
  missing: "Papote's Claude Code provider found no claude program on this computer. Install Claude Code, or give its path in {providers}, then look again.",
  notInstalled: "Claude Code is not installed.",
  signedOut: "Claude Code is not signed in to a Claude plan: Papote's Claude Code provider will not answer until it is.",
  signIn: "Run {command} in a terminal, then press Detect in {providers}.",
  signInCommand: "claude auth login",
  problem: "Claude Code cannot be used: {problem}.",
  lookingAgain: "Looking for Claude Code again: this takes up to 10 seconds.",
  cliFailed: "Could not read Claude Code's state: {reason}",

  quotaHeading: "Plan quota",
  quotaHeadingPlan: "Plan quota · {plan}",
  asOf: "As of the last Claude Code turn, {age}",
  noTurn: "No Claude Code turn yet: the quota shows after your first one.",
  noTurnText: "Each turn of a conversation on Claude Code brings back how much of the plan is used.",
  fiveHour: "Five hours",
  sevenDay: "Seven days, all models",
  sevenDayShort: "Seven days",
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

  svcHeading: "Service status",
  svcLink: "status.claude.com",
  svcFailed: "Could not read Claude's status: {reason}.",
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

  openTab: "Open the Claude tab",
  servicesHeading: "Services",

  justNow: "just now",
  durDays: "{d}d {h}h",
  durHours: "{h}h {m}m",
  durMinutes: "{m}m",
  durLess: "less than a minute",
} as const;

export type Key = keyof typeof EN;
type Plural = Key extends infer K ? (K extends `${infer B}.other` ? B : never) : never;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  /**
   * The sentence `key` as `el` children: each `{name}` of `parts` an element (or a function
   * making one), each of `vars` its text, filled in one pass (SDK `richText`).
   */
  rich(key: Key, parts: Readonly<Record<string, RichPart>>, vars?: Record<string, string | number>): Child[];
  /** A word of a family (`svc`, `inc`) by its value, or the value itself when the family has none. */
  word(family: "svc" | "inc", value: string): string;
  plural(key: Plural, count: number, vars?: Record<string, string | number>): string;
  /** A share 0 to 1 as a percentage (`34%`). */
  percent(share: number): string;
  /** A time of day (`16:40`). */
  time(ms: number): string;
  /** A day and a time (`Mon 24 Nov, 09:00`). */
  dayTime(ms: number): string;
  /** How long ago, in words (`3 minutes ago`, `just now`). */
  ago(ms: number, now: number): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const percent = new Intl.NumberFormat(loc, { style: "percent", maximumFractionDigits: 0 });
  const rules = new Intl.PluralRules(loc);
  const time = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit" });
  const dayTime = new Intl.DateTimeFormat(loc, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  const relative = new Intl.RelativeTimeFormat(loc, { numeric: "auto" });
  const format = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = (text: string, vars: Record<string, string | number> = {}) =>
    text.replace(/\{(\w+)\}/g, (all, name: string) => {
      const v = Object.hasOwn(vars, name) ? vars[name] : undefined;
      if (v === undefined) return all;
      return format(v);
    });
  return {
    locale: loc,
    t: (key, vars) => fill(words[key], vars),
    rich: (key, parts, vars = {}) => {
      const texts = Object.fromEntries(Object.entries(vars).map(([name, v]) => [name, format(v)]));
      return richText(words[key], { ...texts, ...parts });
    },
    word: (family, value) => {
      const key = `${family}.${value}`;
      return Object.hasOwn(words, key) ? words[key as Key] : value.replaceAll("_", " ");
    },
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const text = form in words ? words[form as Key] : words[`${key}.other`];
      return fill(text, { count, ...vars });
    },
    percent: (share) => percent.format(share),
    time: (ms) => time.format(ms),
    dayTime: (ms) => dayTime.format(ms),
    ago: (ms, now) => {
      const seconds = Math.max(0, (now - ms) / 1000);
      if (seconds < 60) return words.justNow;
      if (seconds < 3600) return relative.format(-Math.floor(seconds / 60), "minute");
      if (seconds < 86400) return relative.format(-Math.floor(seconds / 3600), "hour");
      return relative.format(-Math.floor(seconds / 86400), "day");
    },
  };
}

/** `locale` when `Intl` knows it, else `en`. */
function supported(locale: string): string {
  try {
    return Intl.NumberFormat.supportedLocalesOf([locale]).length > 0 ? locale : "en";
  } catch {
    return "en";
  }
}
