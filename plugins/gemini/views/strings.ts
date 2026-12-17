// The Gemini plugin's words, for its tab and its Dashboard panel, by key with named placeholders,
// and the locale's numbers, plurals, times and relative ages (UI component guidelines › Text:
// i18n). English only until Papote gives plugins catalogues: a locale without its own falls back
// to `en`, while numbers, dates and plurals follow the view's locale. The pattern is the Claude
// plugin's. A sentence that holds an element (a link, a command) is one string, its element a
// placeholder that `rich` fills.

import { fillerFor, formats, richText, supported, type Child, type RichPart } from "@papote/plugin/view";

const EN = {
  title: "Gemini",
  intro: "The Gemini CLI on this computer, how it is signed in, and the status of Google's Gemini services.",
  refresh: "Refresh",
  actions: "Gemini actions",
  moreActions: "More actions",
  lookAgain: "Look again",
  reading: "Reading…",
  readAt: "Status read at {time}",
  "every.one": "asked every minute",
  "every.other": "asked every {count} minutes",

  cliHeading: "Gemini CLI",
  found: "Found",
  notFound: "Not found",
  unusable: "Version not read",
  factVersion: "Version",
  factProgram: "Program",
  programWhere: "The path Papote recorded, in {settings}",
  pluginSettings: "this plugin's permissions",
  factDetected: "Detected",
  unknown: "Not said",
  missing: "Papote found no gemini program for this plugin. Install the Gemini CLI ({command}), then press Detect again in {settings} and look again.",
  installCommand: "npm install -g @google/gemini-cli",
  problem: "The version could not be read: {problem}.",
  cliSub: "Read by running gemini --version. Papote's Gemini provider is set in {providers}.",
  providers: "Settings › Providers & models",
  lookingAgain: "Running gemini --version again…",
  cliFailed: "Could not read the Gemini CLI's state: {reason}",

  authHeading: "Sign-in",
  factMethod: "Method",
  factFrom: "Chosen in",
  fromSettings: "~/.gemini/settings.json",
  fromEnvFile: "~/.gemini/.env",
  factAccount: "Google account",
  factEnvFile: "Set in ~/.gemini/.env",
  noneSet: "None",
  noEnvFile: "No such file",
  "method.oauth-personal": "Google account",
  "method.gemini-api-key": "Gemini API key",
  "method.vertex-ai": "Vertex AI",
  "method.cloud-shell": "Cloud Shell",
  "method.compute-default-credentials": "Google Cloud default credentials",
  "state.ready": "Signed in",
  "state.signedOut": "Not signed in",
  "state.unchecked": "Not checked",
  "state.none": "No method chosen",
  "state.unreadable": "settings.json unreadable",
  readyText: "The files of ~/.gemini hold what this method needs.",
  signedOutText: "A Google account is chosen but no sign-in is cached: run {command} in a terminal once and sign in.",
  uncheckedText: "What this method needs may be in your environment variables, which this plugin cannot see. A turn on Gemini says whether it works.",
  noneText: "settings.json chooses no sign-in method. Run {command} in a terminal once to choose one; a key in your environment variables may also be used.",
  unreadableText: "{problem}. The Gemini CLI cannot read it either.",
  signInCommand: "gemini",
  envNote: "Read from ~/.gemini only: environment variables and a project's .env are not visible to this plugin. No key's value is ever shown.",
  authFailed: "Could not read the sign-in: {reason}",

  quotaHeading: "Quota",
  noQuota: "None reported",
  noQuotaText: "The Gemini CLI reports no quota or usage, neither in its files nor in its answers. A turn refused for quota says so in its error.",

  svcHeading: "Service status",
  svcLink: "status.cloud.google.com",
  svcFailed: "Could not read Google's status: {reason}.",
  "overall.none": "No open incident",
  "overall.notice": "An open notice",
  "overall.minor": "Service disruption",
  "overall.major": "Service outage",
  "svc.operational": "Operational",
  "svc.information": "Notice",
  "svc.disruption": "Disruption",
  "svc.outage": "Outage",
  svcScope: "Gemini Code Assist serves a Google-account sign-in, the Vertex Gemini API serves Vertex AI. The Gemini API used with an API key has no public status feed.",
  incidents: "Open incidents",
  incidentMeta: "{status} · {impact} severity · updated {time}",
  incidentServices: "Affects {services}",

  openTab: "Open the Gemini tab",
  servicesHeading: "Services",
  panelCli: "Gemini CLI {version}",
  panelCliUnknown: "Gemini CLI, version not read",
  notInstalled: "The Gemini CLI is not installed.",
  panelQuota: "Quota: none reported by the CLI",

  justNow: "just now",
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
  /** A word of a family by its value, or the value itself when the family has none. */
  word(family: "svc" | "method" | "overall" | "state", value: string): string;
  plural(key: Plural, count: number, vars?: Record<string, string | number>): string;
  /** A time of day (`16:40`). */
  time(ms: number): string;
  /** How long ago, in words (`3 minutes ago`, `just now`). */
  ago(ms: number, now: number): string;
  /** A list in words (`A and B`). */
  list(items: readonly string[]): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const rules = new Intl.PluralRules(loc);
  const time = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit" });
  const lists = new Intl.ListFormat(loc, { type: "conjunction" });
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
      return Object.hasOwn(words, key) ? words[key as Key] : value.replaceAll("_", " ").replaceAll("-", " ");
    },
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const text = form in words ? words[form as Key] : words[`${key}.other`];
      return fill(text, { count, ...vars });
    },
    time: (ms) => time.format(ms),
    ago: (ms, now) => ages.ago(ms, now, words.justNow),
    list: (items) => lists.format(items),
  };
}
