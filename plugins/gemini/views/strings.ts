// The Gemini plugin's words, for its tab and its Dashboard panel, by key with named placeholders,
// and the locale's numbers, plurals, times and relative ages (UI component guidelines › Text:
// i18n). English only until Papote gives plugins catalogues: a locale without its own falls back
// to `en`, while numbers, dates and plurals follow the view's locale. The pattern is the Claude
// plugin's. A sentence that holds an element (a link, a command) is one string, its element a
// placeholder that `rich` fills.

import { createStrings, type CoreStrings } from "@papote/plugin/provider";

const EN = {
  title: "Gemini",
  intro: "The Gemini CLI on this computer, how it is signed in, and the status of Google's Gemini services.",
  refresh: "Refresh",
  actions: "Gemini actions",
  moreActions: "More actions",
  reading: "Reading the Gemini CLI…",
  readingAuth: "Reading the sign-in…",
  readingStatus: "Reading Google's status…",

  cliHeading: "Gemini CLI",
  found: "Found",
  unusable: "Version not read",
  factVersion: "Version",
  factProgram: "Program",
  programWhere: "The path Papote recorded, in {settings}",
  pluginSettings: "Settings › Plugins › Gemini",
  unknown: "Not said",
  noCli: "No Gemini CLI yet",
  // Both remedies are on the plugin's page, under What it may touch: Grant again beside a program its manifest asks for and the grant lacks, Detect again for the granted ones.
  notGrantedText: "Install the Gemini CLI with {command} (see {guide}), then press Grant again beside program:gemini, or Detect again when it is already granted, under What it may touch in {settings}, and Refresh here.",
  missingText: "Install the Gemini CLI with {command} (see {guide}), then press Detect again, under What it may touch in {settings}, and Refresh here.",
  notGrantedShort: "Install the Gemini CLI, then press Grant again beside program:gemini, or Detect again when it is already granted, under What it may touch in {settings}.",
  missingShort: "Install the Gemini CLI, then press Detect again, under What it may touch in {settings}.",
  installCommand: "npm install -g @google/gemini-cli",
  installGuide: "github.com/google-gemini/gemini-cli",
  problem: "The version could not be read: {problem}",
  cliSub: "Read by running gemini --version. Papote's Gemini provider is set in {providers}.",
  lookingAgain: "Running gemini --version again…",
  cliFailed: "Could not read the Gemini CLI's state: {reason}",

  authHeading: "Sign-in",
  authLater: "Shows once the Gemini CLI is found.",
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

  servicesHeading: "Services",
  panelCli: "Gemini CLI {version}",
  panelCliUnknown: "Gemini CLI, version not read",
  panelQuota: "Quota: none reported by the CLI.",

  justNow: "just now",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings extends CoreStrings<Key, "svc" | "method" | "overall" | "state"> {
  /** A list in words (`A and B`). */
  list(items: readonly string[]): string;
}

export function strings(locale: string): Strings {
  const core = createStrings<Key, "svc" | "method" | "overall" | "state">(locale, EN, CATALOGUES, { separators: ["_", "-"] });
  const lists = new Intl.ListFormat(core.locale, { type: "conjunction" });
  return { ...core, list: (items) => lists.format(items) };
}
