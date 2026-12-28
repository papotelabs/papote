// The Ollama plugin's words, for its tab and its Dashboard panel, by key with named placeholders,
// and the locale's numbers, sizes, plurals and times (wiki: UI component guidelines › 1. Text:
// i18n). English only until Papote gives plugins catalogues: a locale without its own falls back
// to `en`, while numbers, sizes, dates and plurals follow the view's locale all the same. The
// pattern is the Claude plugin's `views/strings.ts`. A sentence that holds an element (a link, a
// command) is one string too, its element a placeholder that `rich` fills.

import { fillerFor, formats, richText, supported, type Child, type RichPart } from "@papote/plugin/view";

const EN = {
  title: "Ollama",
  intro: "The Ollama server on this computer: whether it runs, its models, and the models loaded now.",
  actions: "Ollama actions",
  moreActions: "More actions",
  readingServer: "Reading the Ollama server…",
  readingRunning: "Reading the models loaded now…",
  readingModels: "Reading Ollama's models…",
  failed: "Could not ask the plugin's backend: {reason}",

  serverHeading: "Server",
  up: "Running",
  down: "Not running",
  refused: "Blocked",
  notOllama: "Not Ollama",
  factAddress: "Address",
  factVersion: "Version",
  unknown: "Not said",
  downTitle: "Ollama is not running",
  downHelp: "Open the Ollama app, or run {command} in a terminal; if it is not installed, get it from {download}. Papote looks for it at {url}.",
  downShort: "Ollama is not running: open the Ollama app or run {command}. Not installed? Get it from {download}.",
  serveCommand: "ollama serve",
  download: "ollama.com/download",
  refusedText: "Papote's sandbox refused to reach {url}: {reason}",
  errorText: "Something answered at {url}, but not as Ollama does: {reason}",

  modelsHeading: "Local models",
  modelsTable: "The models on this computer",
  colModel: "Model",
  colParameters: "Parameters",
  colQuantization: "Quantization",
  colSize: "Size",
  colModified: "Modified",
  "modelCount.one": "{count} model",
  "modelCount.other": "{count} models",
  modelsTotal: "{count} · {size} on disk",
  noModels: "No model yet",
  noModelsText: "Pull one in a terminal, for instance {command}.",
  pullCommand: "ollama pull llama3.2",
  modelsFailed: "Could not read the local models: {reason}",

  runningHeading: "Loaded now",
  runningTable: "The models loaded now",
  colMemory: "Memory",
  colProcessor: "Processor",
  colUnloads: "Unloads",
  noneRunning: "No model is loaded. Ollama loads one when a program asks it for an answer.",
  runningFailed: "Could not read the models loaded now: {reason}",
  gpu: "{percent} GPU",
  cpu: "{percent} CPU",
  split: "{cpu} CPU / {gpu} GPU",
  staysLoaded: "Stays loaded",
  unloading: "Unloading",

  panelModels: "Models",
  panelLoaded: "Loaded now",
  panelNone: "None",

  justNow: "just now",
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
  plural(key: Plural, count: number, vars?: Record<string, string | number>): string;
  /** A size, by the SDK's convention (binary steps, three digits): `1.88 GB`. */
  bytes(n: number): string;
  /** A share 0 to 1 as a percentage (`52%`). */
  percent(share: number): string;
  /** How long ago, in words (`3 days ago`, `just now`). */
  ago(ms: number, now: number): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const percent = new Intl.NumberFormat(loc, { style: "percent", maximumFractionDigits: 0 });
  const rules = new Intl.PluralRules(loc);
  const format = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = fillerFor(loc);
  const f = formats(loc);
  return {
    locale: loc,
    t: (key, vars) => fill(words[key], vars),
    rich: (key, parts, vars = {}) => {
      const texts = Object.fromEntries(Object.entries(vars).map(([name, v]) => [name, format(v)]));
      return richText(words[key], { ...texts, ...parts });
    },
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const text = form in words ? words[form as Key] : words[`${key}.other`];
      return fill(text, { count, ...vars });
    },
    bytes: (n) => f.bytes(n),
    percent: (share) => percent.format(share),
    ago: (ms, now) => f.ago(ms, now, words.justNow),
  };
}
