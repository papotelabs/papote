// How a failure is told to a view's worker and to the shell (split from runtime.ts). Pure.

import { RpcFailure } from "../api/rpc";

/** The JSON-RPC code of a handler that answered an error: only its `data` is the handler's own. */
export const HANDLER_ERROR = -32006;

/** A handler's `data` over this many bytes of JSON is not passed on: it is for a `reason`, not a payload. */
export const MAX_ERROR_DATA = 4096;

/** A failed relay as the worker gets it: the handler's own error when it threw one, with its `data`. */
export interface CallFailure {
  code: number | string;
  message: string;
  data?: Record<string, unknown>;
}

/** A failed relay as the worker gets it: the handler's own error when it threw one. */
export function callError(error: unknown): CallFailure {
  if (error instanceof RpcFailure) {
    // -32006: the handler answered an error; `data` is its own { code, message, data? }. Any other
    // failure's `data` is the server's, not the handler's (wiki: Remote rendering, "Calls and errors").
    const data = error.data;
    if (error.code === HANDLER_ERROR && typeof data === "object" && data !== null && "message" in data && typeof data.message === "string") {
      const own = "data" in data ? smallObject(data.data) : undefined;
      return { code: codeOf(data, error.code), message: data.message, ...(own === undefined ? {} : { data: own }) };
    }
    // A refused `conversation.start` that did start some: `data.started` lists them for the view.
    const started = typeof data === "object" && data !== null && "started" in data && Array.isArray(data.started) ? smallObject({ started: data.started }) : undefined;
    return { code: error.code, message: error.message, ...(started === undefined ? {} : { data: started }) };
  }
  return { code: "exception", message: reasonOf(error) };
}

/** The handler's own `code` when it gave a number or a string, else the failure's. */
function codeOf(data: object, fallback: number | string): number | string {
  if ("code" in data && (typeof data.code === "number" || typeof data.code === "string")) return data.code;
  return fallback;
}

/** A plain object of at most {@link MAX_ERROR_DATA} bytes of JSON; anything else is none. */
function smallObject(value: unknown): Record<string, unknown> | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  try {
    const json = JSON.stringify(value);
    return new TextEncoder().encode(json).length <= MAX_ERROR_DATA ? (JSON.parse(json) as Record<string, unknown>) : undefined;
  } catch {
    return undefined;
  }
}

/** A thrown value as one line of text. */
export function reasonOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  return typeof error === "string" ? error : "unknown error";
}
