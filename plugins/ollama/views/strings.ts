// The Ollama plugin's words, for its tab and its Dashboard panel, by key with named placeholders,
// and the locale's numbers, sizes, plurals and times (wiki: UI component guidelines › 1. Text:
// i18n). English only until Papote gives plugins catalogues: a locale without its own falls back
// to `en`, while numbers, sizes, dates and plurals follow the view's locale all the same. The
// pattern is the Claude plugin's `views/strings.ts`. A sentence that holds an element (a link, a
// command) is one string too, its element a placeholder that `rich` fills.

import { createStrings, type CoreStrings } from "@papote/plugin/provider";
import { formats } from "@papote/plugin/view";

const EN = {
  title: "Ollama",
  intro: "The Ollama server on this computer: whether it runs, its models, and the models loaded now.",
  refresh: "Refresh",
  actions: "Ollama actions",
  moreActions: "More actions",
  readingServer: "Reading the Ollama server…",
  readingRunning: "Reading the models loaded now…",
  readingModels: "Reading Ollama's models…",
  failed: "Could not ask the plugin's backend: {reason}",
  stateNotLoaded: "Ollama's state not loaded",
  runningNotLoaded: "Models in memory not loaded",
  modelsNotLoaded: "Local models not loaded",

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

  panelLoaded: "Loaded now",
  panelNone: "No model is loaded.",

  justNow: "just now",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale; Ollama's words have no family (`word`). */
export interface Strings extends CoreStrings<Key, never> {
  /** A size, by the SDK's convention (binary steps, three digits): `1.88 GB`. */
  bytes(n: number): string;
  /** A share 0 to 1 as a percentage (`52%`). */
  percent(share: number): string;
}

export function strings(locale: string): Strings {
  const core = createStrings<Key, never>(locale, EN, CATALOGUES);
  const percent = new Intl.NumberFormat(core.locale, { style: "percent", maximumFractionDigits: 0 });
  const f = formats(core.locale);
  return { ...core, bytes: (n) => f.bytes(n), percent: (share) => percent.format(share), time: (ms) => f.time(ms) };
}
