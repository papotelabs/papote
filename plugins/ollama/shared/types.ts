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
  };
}
