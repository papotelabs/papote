// What the backend's handler answers (backend/src/plugin.rs, `state.read`) and how the views check
// it: the answer may come from another version of the backend, so nothing is drawn before it is
// checked. A list entry that does not check is dropped, not the whole answer.

import { isObject } from "@papote/plugin/view";

/** Where the server stands: answers (`up`), nothing answers (`down`), the sandbox refused, or something else answered. */
export type ServerState = "up" | "down" | "refused" | "error";

/** A model on this computer, from `/api/tags`. */
export interface LocalModel {
  name: string;
  /** Bytes; null when Ollama did not say. */
  size: number | null;
  /** ISO time it last changed. */
  modifiedAt: string | null;
  /** `3.2B`. */
  parameterSize: string | null;
  /** `Q4_K_M`. */
  quantization: string | null;
  family: string | null;
  format: string | null;
}

/** A model loaded now, from `/api/ps`. */
export interface RunningModel {
  name: string;
  /** Bytes in memory, the GPU's included. */
  size: number | null;
  /** Bytes of it on the GPU. */
  sizeVram: number | null;
  /** ISO time Ollama unloads it. */
  expiresAt: string | null;
  contextLength: number | null;
  parameterSize: string | null;
  quantization: string | null;
}

/** `state.read`'s answer. */
export interface OllamaState {
  url: string;
  /** When the backend read it, ms. */
  readAt: number;
  server: ServerState;
  /** Why the server is not up. */
  reason: string | null;
  version: string | null;
  /** Null when not read (the server is not up) or the read failed (`modelsError`). */
  models: LocalModel[] | null;
  modelsError: string | null;
  running: RunningModel[] | null;
  runningError: string | null;
  /** Who started the server: this plugin in this workspace, anything else (another workspace included), or not known (a view that does not act for the person); null when not up. */
  origin: Origin | null;
  /** When Papote started it, ms. */
  startedAt: number | null;
  /** Papote started `ollama serve` and waits for it to answer. */
  starting: boolean;
  /** The last start found no `ollama` on the PATH. */
  programMissing: boolean;
  /** The download followed, or the last one that ended. */
  download: Download | null;
  /** The models being loaded. */
  loading: string[];
  /** The model being deleted. */
  removing: string | null;
}

export type Origin = "papote" | "outside" | "unknown";

/** A download, as `download.start` answers it and the `download` event tells it. */
export interface Download {
  model: string;
  /** Pulled again, to update a model on this computer. */
  update: boolean;
  state: "running" | "done" | "cancelled" | "failed";
  /** Bytes. */
  completed: number;
  total: number | null;
  /** Bytes a second, over the last seconds. */
  rate: number | null;
  remainingMs: number | null;
  reason: string | null;
}

/** A model of ollama.com's catalogue, from `catalogue.search`. */
export interface CatalogueEntry {
  /** `qwen3`, or `user/model` for a community model. */
  name: string;
  community: boolean;
  description: string | null;
  /** `0.6b`, `8b`… */
  sizes: string[];
  capabilities: string[];
  downloads: number | null;
  /** `2026-12-15`. */
  updated: string | null;
}

/** `catalogue.search`'s answer. */
export interface Search {
  state: "results" | "none" | "unreadable";
  results: CatalogueEntry[];
  reason: string | null;
}

/** `model.size`'s answer: the tag's size on the registry. */
export interface TagSize {
  name: string;
  found: boolean;
  size: number | null;
  page: string;
}

const SERVER_STATES: readonly string[] = ["up", "down", "refused", "error"];

const textOrNull = (v: unknown): string | null => (typeof v === "string" ? v : null);
const bytesOrNull = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) && v >= 0 ? v : null);

function localModelOf(v: unknown): LocalModel | null {
  if (!isObject(v) || typeof v.name !== "string" || v.name === "") return null;
  return {
    name: v.name,
    size: bytesOrNull(v.size),
    modifiedAt: textOrNull(v.modifiedAt),
    parameterSize: textOrNull(v.parameterSize),
    quantization: textOrNull(v.quantization),
    family: textOrNull(v.family),
    format: textOrNull(v.format),
  };
}

function runningModelOf(v: unknown): RunningModel | null {
  if (!isObject(v) || typeof v.name !== "string" || v.name === "") return null;
  return {
    name: v.name,
    size: bytesOrNull(v.size),
    sizeVram: bytesOrNull(v.sizeVram),
    expiresAt: textOrNull(v.expiresAt),
    contextLength: bytesOrNull(v.contextLength),
    parameterSize: textOrNull(v.parameterSize),
    quantization: textOrNull(v.quantization),
  };
}

/** A list of the answer: its entries that check, or null when it is not a list. */
function listOf<T>(v: unknown, entry: (e: unknown) => T | null): T[] | null {
  if (!Array.isArray(v)) return null;
  return v.map(entry).filter((e): e is T => e !== null);
}

/** `state.read`'s answer, checked; null when it is not one. */
export function stateOf(v: unknown): OllamaState | null {
  if (!isObject(v) || typeof v.url !== "string" || typeof v.readAt !== "number") return null;
  if (typeof v.server !== "string" || !SERVER_STATES.includes(v.server)) return null;
  return {
    url: v.url,
    readAt: v.readAt,
    server: v.server as ServerState,
    reason: textOrNull(v.reason),
    version: textOrNull(v.version),
    models: listOf(v.models, localModelOf),
    modelsError: textOrNull(v.modelsError),
    running: listOf(v.running, runningModelOf),
    runningError: textOrNull(v.runningError),
    origin: oneOf(v.origin, ORIGINS),
    startedAt: bytesOrNull(v.startedAt),
    starting: v.starting === true,
    programMissing: v.programMissing === true,
    download: downloadOf(v.download),
    loading: Array.isArray(v.loading) ? v.loading.filter((n): n is string => typeof n === "string") : [],
    removing: textOrNull(v.removing),
  };
}

const ORIGINS = ["papote", "outside", "unknown"] as const;
const DOWNLOAD_STATES = ["running", "done", "cancelled", "failed"] as const;
const SEARCH_STATES = ["results", "none", "unreadable"] as const;

function oneOf<T extends string>(v: unknown, among: readonly T[]): T | null {
  return typeof v === "string" && (among as readonly string[]).includes(v) ? (v as T) : null;
}

/** A download, checked; null when it is not one. */
export function downloadOf(v: unknown): Download | null {
  if (!isObject(v) || typeof v.model !== "string" || v.model === "") return null;
  const state = oneOf(v.state, DOWNLOAD_STATES);
  if (state === null) return null;
  return {
    model: v.model,
    update: v.update === true,
    state,
    completed: bytesOrNull(v.completed) ?? 0,
    total: bytesOrNull(v.total),
    rate: bytesOrNull(v.rate),
    remainingMs: bytesOrNull(v.remainingMs),
    reason: textOrNull(v.reason),
  };
}

const textList = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);

function entryOf(v: unknown): CatalogueEntry | null {
  if (!isObject(v) || typeof v.name !== "string" || v.name === "") return null;
  return {
    name: v.name,
    community: v.community === true,
    description: textOrNull(v.description),
    sizes: textList(v.sizes),
    capabilities: textList(v.capabilities),
    downloads: bytesOrNull(v.downloads),
    updated: textOrNull(v.updated),
  };
}

/** `catalogue.search`'s answer, checked. */
export function searchOf(v: unknown): Search | null {
  if (!isObject(v)) return null;
  const state = oneOf(v.state, SEARCH_STATES);
  if (state === null) return null;
  return { state, results: listOf(v.results, entryOf) ?? [], reason: textOrNull(v.reason) };
}

/** The backend's `failed` event: what the timer saw fail (`start`, `load`, `delete`) and why. */
export interface FailedEvent {
  what: string;
  reason: string;
}

export function isFailedEvent(v: unknown): v is FailedEvent {
  return isObject(v) && typeof v.what === "string" && typeof v.reason === "string" && v.reason !== "";
}

/** `model.size`'s answer, checked. */
export function tagSizeOf(v: unknown): TagSize | null {
  if (!isObject(v) || typeof v.name !== "string" || typeof v.found !== "boolean" || typeof v.page !== "string") return null;
  return { name: v.name, found: v.found, size: bytesOrNull(v.size), page: v.page };
}
