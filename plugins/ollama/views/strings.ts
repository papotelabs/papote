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

  // The header.
  serverHeading: "Server",
  up: "Running",
  down: "Not running",
  starting: "Starting",
  refused: "Blocked",
  notOllama: "Not Ollama",
  metaUp: "{url} · version {version}",
  metaDown: "Nothing answers at {url}",
  metaOther: "{url}",
  byPapote: "started from this workspace at {time}",
  outside: "not started from this workspace",
  updated: "updated {time}",
  stop: "Stop Ollama",
  stopping: "Stopping…",
  addModel: "Add model",
  outsideTitle: "Not started from this workspace",
  outsideText: "This Ollama was not started from this workspace: the Ollama app, a terminal or another workspace of Papote's may have started it, so it is not stopped from here. To stop it, quit the Ollama app from its icon in the taskbar, stop the terminal that runs {command}, or press Stop Ollama in the workspace that started it. Models can still be downloaded, loaded and unloaded here.",
  unknown: "Not said",

  // Not running.
  downTitle: "Ollama is not running",
  downText: "Start it here: Papote runs ollama serve and can stop it again. An Ollama started here stops when Papote closes.",
  startButton: "Start Ollama",
  startingButton: "Starting…",
  program: "Program",
  programStarts: "Starts",
  programFrom: "{command}, the ollama program found on your PATH.",
  programGet: "Not installed? Get it from {download}.",
  programMissing: "No ollama program was found on your PATH. Install Ollama from {download}, then press Start Ollama.",
  startFailed: "Ollama did not start: {reason}",
  stopFailed: "Could not stop Ollama: {reason}",
  retry: "Retry",
  downHelp: "Open the Ollama app, or run {command} in a terminal; if it is not installed, get it from {download}. Papote looks for it at {url}.",
  downShort: "Ollama is not running: open the Ollama app or run {command}. Not installed? Get it from {download}.",
  serveCommand: "ollama serve",
  download: "ollama.com/download",
  refusedText: "Papote's sandbox refused to reach {url}: {reason}",
  errorText: "Something answered at {url}, but not as Ollama does: {reason}",

  // The download.
  downloadHeading: "Download",
  downloading: "Downloading {model}",
  updating: "Updating {model}",
  downloadDone: "{model} downloaded",
  updateDone: "{model} is up to date",
  downloadFailed: "Download of {model} failed: {reason}",
  downloadCancelled: "Download of {model} cancelled",
  cancelledKept: "Ollama keeps what it downloaded so far: downloading {model} again resumes from there, and Ollama deletes it the next time it starts, unless OLLAMA_NOPRUNE is set.",
  resume: "Download again",
  downloadStartFailed: "Could not download {model}: {reason}",
  cancelFailed: "Could not cancel the download: {reason}",
  amount: "{done} of {total}",
  amountSoFar: "{done} so far",
  rate: "{rate}/s",
  left: "about {time} left",
  dismiss: "Dismiss",
  cancel: "Cancel",
  detectNote: "Conversations offer a new model once the providers are detected again: press Detect in {providers}.",

  // The models.
  modelsHeading: "Models",
  modelsTable: "The models on this computer",
  colModel: "Model",
  colState: "State",
  colSize: "Size",
  colUpdated: "Updated",
  colActions: "Actions",
  "modelCount.one": "{count} model",
  "modelCount.other": "{count} models",
  modelsTotal: "{count} · {size} on disk",
  noModels: "No model yet",
  noModelsText: "Add one from ollama.com's catalogue.",
  modelsFailed: "Could not read the local models: {reason}",
  runningFailed: "Could not read the models loaded now: {reason}",
  loaded: "Loaded",
  onDisk: "On disk",
  loadingState: "Loading",
  deleting: "Deleting",
  notInMemory: "Not in memory",
  inMemory: "{size} in memory",
  unloadsIn: "unloads {time}",
  staysLoaded: "stays loaded",
  unloading: "unloading",
  gpu: "{percent} GPU",
  cpu: "{percent} CPU",
  split: "{cpu} CPU / {gpu} GPU",
  load: "Load",
  unload: "Unload",
  loadLabel: "Load {name}",
  unloadLabel: "Unload {name}",
  moreFor: "More actions for {name}",
  menuOf: "Actions of {name}",
  update: "Update (download again)",
  delete: "Delete…",
  loadFailed: "Could not load {name}: {reason}",
  unloadFailed: "Could not unload {name}: {reason}",
  deleteFailed: "Could not delete {name}: {reason}",
  footNote: "Models on disk are offered in the model picker of conversations, under Ollama. A loaded model answers at once; Ollama unloads it after 5 minutes unused.",

  // Delete.
  deleteTitle: "Delete {name}?",
  deleteText: "Its files leave this computer and up to {size} are freed: a part another model shares stays. Conversations that use it need another model; it can be downloaded again from Add model.",
  deleteTextNoSize: "Its files leave this computer, except a part another model shares. Conversations that use it need another model; it can be downloaded again from Add model.",
  deleteConfirm: "Delete model",
  unloadDelete: "Unload and delete",

  // Add model.
  addTitle: "Add model",
  search: "Search models on ollama.com",
  searching: "Searching ollama.com…",
  backToResults: "Back to results",
  resultsCount: "{count} from ollama.com",
  "resultCount.one": "{count} result",
  "resultCount.other": "{count} results",
  found: "Models found",
  community: "Community",
  noDescription: "No description.",
  downloadsCount: "{count} downloads",
  updatedAgo: "updated {time}",
  sizeRange: "{from} to {to}",
  noResults: "No model found",
  noResultsText: "ollama.com has no model named like {query}. Type its exact name above if it is on the registry.",
  unreadableTitle: "Catalogue not loaded",
  unreadableText: "{reason}. Type the exact name of a model above: downloading still works.",
  searchInBrowser: "Search on ollama.com in the browser",
  sizeHeading: "Size",
  sizes: "Sizes of {name}",
  onDiskChip: "{size} · on disk",
  tagSize: "{size} to download",
  tagSizeUnknown: "Size not known",
  readingSize: "Reading its size…",
  sizeFrom: "Size read from registry.ollama.ai for this tag.",
  foundOnRegistry: "Found on registry.ollama.ai",
  notOnRegistry: "No model {name} on registry.ollama.ai",
  sizeFailed: "The size could not be read: {reason}",
  exactName: "Or type an exact name",
  exactNameAlone: "Exact name",
  exactPlaceholder: "qwen3:8b, or user/model:tag",
  badName: "A name is letters, digits, dots, dashes and underscores, as model:tag or user/model:tag",
  downloadName: "Download {name}",
  downloadButton: "Download",
  alreadyHere: "{name} is already on this computer: Update in its menu downloads it again.",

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
  /** A length of time: `1 min, 20 sec`. */
  duration(ms: number): string;
  /** A count, short: `14M`, `986K`. */
  compact(n: number): string;
  /** A time ahead, in words: `in 4 min.`. */
  ahead(ms: number, now: number): string;
}

export function strings(locale: string): Strings {
  const core = createStrings<Key, never>(locale, EN, CATALOGUES);
  const percent = new Intl.NumberFormat(core.locale, { style: "percent", maximumFractionDigits: 0 });
  const compact = new Intl.NumberFormat(core.locale, { notation: "compact", maximumFractionDigits: 1 });
  const relative = new Intl.RelativeTimeFormat(core.locale, { numeric: "auto", style: "short" });
  const f = formats(core.locale);
  const ahead = (ms: number, now: number) => {
    const minutes = Math.max(1, Math.round((ms - now) / 60_000));
    return minutes < 60 ? relative.format(minutes, "minute") : relative.format(Math.round(minutes / 60), "hour");
  };
  return {
    ...core,
    bytes: (n) => f.bytes(n),
    percent: (share) => percent.format(share),
    time: (ms) => f.time(ms),
    duration: (ms) => f.duration(ms),
    compact: (n) => compact.format(n),
    ahead,
  };
}
