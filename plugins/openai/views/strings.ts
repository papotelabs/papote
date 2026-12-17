// The OpenAI plugin's words, for its tab and its Dashboard panel, by key with named placeholders,
// and the locale's numbers, plurals and times (wiki: UI component guidelines › 1. Text: i18n).
// English only until Papote gives plugins catalogues: a locale without its own falls back to `en`,
// while numbers, dates and plurals follow the view's locale all the same. The pattern is the Claude
// plugin's. A sentence that holds an element (a link, a variable's name) is one string too, its
// element a placeholder that `rich` fills.

import { fillerFor, richText, supported, type Child, type RichPart } from "@papote/plugin/view";

const EN = {
  title: "OpenAI",
  intro: "Papote's OpenAI provider, its API key and models, and the status of OpenAI's services.",
  refresh: "Refresh",
  actions: "OpenAI actions",
  moreActions: "More actions",
  lookAgain: "Look again",
  lookingAgain: "Looking at the OpenAI provider again.",
  reading: "Reading…",
  readAt: "Status read at {time}",
  "every.one": "asked every minute",
  "every.other": "asked every {count} minutes",

  providerHeading: "OpenAI provider",
  providers: "Settings › Providers & models",
  "state.available": "Available",
  "state.absent": "Not listed",
  "state.noKey": "No API key",
  "state.keyLocked": "Key cannot be read",
  "state.problem": "Cannot be used",
  "state.unsupported": "Not supported yet",
  absent: "Papote lists no OpenAI provider, so there is no key or model to show. A Papote older than its OpenAI provider has none; else look again, or see {providers}.",
  unsupported: "Papote lists OpenAI but cannot run it yet.",
  problem: "The OpenAI provider cannot be used: {detail}",
  providerSub: "As Papote's OpenAI provider sees it. A key is set or removed in {providers}.",
  providerFailed: "Could not read the OpenAI provider's state: {reason}",

  factKey: "API key",
  factDetail: "Found",
  "key.variable": "Set, from the environment variable {variable}",
  "key.saved": "Set, saved in Papote's secret store",
  "key.locked": "Unknown: the secret store is locked",
  "key.none": "Not set",
  noKeyHelp: "Set the environment variable {variable}, or save a key in {providers}, then look again.",
  lockedHelp: "Unlock the secret store, or set the environment variable {variable}, then look again.",

  modelsHeading: "Models",
  noModels: "The provider offers no model yet.",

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

  openTab: "Open the OpenAI tab",
  servicesHeading: "Services",
  keyLine: "API key: {source}",
} as const;

export type Key = keyof typeof EN;
type Plural = Key extends infer K ? (K extends `${infer B}.other` ? B : never) : never;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  /** The sentence `key` as `el` children: each `{name}` of `parts` an element, each of `vars` its text. */
  rich(key: Key, parts: Readonly<Record<string, RichPart>>, vars?: Record<string, string | number>): Child[];
  /** A word of a family (`svc`, `inc`, `state`, `key`) by its value, or the value itself when it has none. */
  word(family: "svc" | "inc" | "state" | "key", value: string): string;
  plural(key: Plural, count: number, vars?: Record<string, string | number>): string;
  /** A time of day (`16:40`). */
  time(ms: number): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const rules = new Intl.PluralRules(loc);
  const time = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit" });
  const format = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = fillerFor(loc);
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
    time: (ms) => time.format(ms),
  };
}
