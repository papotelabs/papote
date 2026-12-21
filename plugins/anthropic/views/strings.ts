// The Anthropic plugin's words, for its tab and its Dashboard panel, by key with named
// placeholders, and the locale's numbers, times and relative ages (wiki: UI component guidelines ›
// 1. Text: i18n). English only until Papote gives plugins catalogues: a locale without its own
// falls back to `en`, while numbers and dates follow the view's locale all the same. The pattern is
// the Claude plugin's `views/strings.ts`. A sentence that holds an element (a link) is one string
// too, its element a placeholder that `rich` fills.

import { fillerFor, formats, richText, supported, type Child, type RichPart } from "@papote/plugin/view";

const EN = {
  title: "Anthropic API",
  intro: "The Anthropic API as Papote reaches it with your key, billed per token: where the key stands, the models, the rate limits and the API's status.",
  refresh: "Refresh",
  actions: "Anthropic API actions",
  moreActions: "More actions",
  reading: "Reading…",
  readAt: "Read at {time}",

  providerHeading: "Provider",
  "state.configured": "Configured",
  "state.rejected": "Key refused",
  "state.environment": "Key from ANTHROPIC_API_KEY",
  "state.notConfigured": "Not configured",
  "state.locked": "Secret store locked",
  "state.unknown": "Not checked",
  factKey: "Key used",
  "found.stored": "Saved in Papote",
  "found.env": "ANTHROPIC_API_KEY",
  "found.missing": "None",
  "found.locked": "Unknown: the store is locked",
  "found.unknown": "Unknown",
  keyUsed: "Papote uses the key saved here first, then ANTHROPIC_API_KEY from its environment.",
  configuredText: "The API accepted the key saved in Papote.",
  rejectedText: "The API refused the key saved in Papote: {problem}. Save a valid key in {settings}.",
  environmentText: "Papote's provider uses ANTHROPIC_API_KEY from its environment. The models and rate limits need the key saved in Papote's secret store: this plugin can send only a saved key. Save it in {settings} to see them.",
  missingText: "No key is saved in Papote and ANTHROPIC_API_KEY is not set. Save one in {settings}, or set the variable before starting Papote. {providers} shows the provider.",
  unknownKeyText: "Papote could not say where its key is, and none is saved in Papote. Save one in {settings}, or check {providers}.",
  lockedText: "Papote's secret store is locked and ANTHROPIC_API_KEY is not set, so the provider has no key. Unlock the store in {secrets}.",
  unknownText: "The API answered {problem}: the key could not be checked.",
  settings: "the plugin's settings",
  providers: "Settings › Providers & models",
  secretsPage: "Settings › Security › Secrets",
  apiFailed: "Could not reach the Anthropic API: {reason}",

  limitsHeading: "Rate limits",
  limitsNone: "The API reported no rate limit on this request.",
  limitsNeedKey: "Shown once a key saved in Papote is accepted.",
  limitsNeedStored: "Shown only for a key saved in Papote's secret store: this plugin cannot send the key from ANTHROPIC_API_KEY.",
  "kind.requests": "Requests per minute",
  "kind.tokens": "Tokens per minute",
  "kind.input-tokens": "Input tokens per minute",
  "kind.output-tokens": "Output tokens per minute",
  remainingOf: "{remaining} of {limit} left",
  remainingOnly: "{remaining} left",
  noFigure: "Not said",
  resetsAt: "Resets at {time}",
  limitsFoot: "As the API reported them on the models list. Rate limited: {problem}.",

  modelsHeading: "Models",
  modelsNone: "The API listed no model.",
  modelsMore: "The API has more models than are listed here.",

  svcHeading: "API status",
  svcLink: "status.claude.com",
  svcFailed: "Could not read the API's status: {reason}.",
  allOk: "All systems operational",
  noApiService: "The status page lists no API service.",
  incidentMeta: "{status} · {impact} impact · updated {time}",
  incidents: "Open incidents",
  noIncident: "No open incident on the API.",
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

  openTab: "Open the Anthropic API tab",
  keyLine: "Key: {where}",
  setKey: "Set the key in {settings}.",
  pluginSettings: "the Anthropic API plugin's settings",
  panelLimitsNeedKey: "Rate limits show once the API accepts a key saved in Papote.",
  panelLimitsNeedStored: "Rate limits show only for a key saved in Papote's secret store: this plugin cannot send the key from ANTHROPIC_API_KEY.",

  justNow: "just now",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  /** The sentence `key` as `el` children: each `{name}` of `parts` an element, each of `vars` its text. */
  rich(key: Key, parts: Readonly<Record<string, RichPart>>, vars?: Record<string, string | number>): Child[];
  /** A word of a family (`svc`, `inc`, `state`, `found`, `kind`) by its value, or the value itself. */
  word(family: "svc" | "inc" | "state" | "found" | "kind", value: string): string;
  /** A whole number in the locale (`1,990,000`). */
  count(n: number): string;
  /** A time of day (`16:40`). */
  time(ms: number): string;
  /** How long ago, in words. */
  ago(ms: number, now: number): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const time = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const format = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = fillerFor(loc);
  const ages = formats(loc);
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
    count: (n) => number.format(n),
    time: (ms) => time.format(ms),
    ago: (ms, now) => ages.ago(ms, now, words.justNow),
  };
}
