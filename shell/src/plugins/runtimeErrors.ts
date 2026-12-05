// How a failure is told to a view's worker and to the shell (split from runtime.ts). Pure.

import { RpcFailure } from "../api/rpc";

/** A failed relay as the worker gets it: the handler's own error when it threw one. */
export function callError(error: unknown): { code: number | string; message: string } {
  if (error instanceof RpcFailure) {
    // -32006: the handler answered an error; `data` is its own { code, message }.
    const data = error.data;
    if (typeof data === "object" && data !== null && "message" in data && typeof data.message === "string") {
      return { code: codeOf(data, error.code), message: data.message };
    }
    return { code: error.code, message: error.message };
  }
  return { code: "exception", message: reasonOf(error) };
}

/** The handler's own `code` when it gave a number or a string, else the failure's. */
function codeOf(data: object, fallback: number | string): number | string {
  if ("code" in data && (typeof data.code === "number" || typeof data.code === "string")) return data.code;
  return fallback;
}

/** A thrown value as one line of text. */
export function reasonOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  return typeof error === "string" ? error : "unknown error";
}
