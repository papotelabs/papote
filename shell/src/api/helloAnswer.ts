// What the connection makes of the server's `hello` answer: a well-formed one is checked against the
// shell's API version; one that is not an answer to `hello` at all is a malformed answer, not an
// API mismatch (the person is told to update Papote only for the latter).

import type { HelloResult } from "@bindings/HelloResult";

/** The answer to `hello` is not a `HelloResult`. */
export class MalformedHello extends Error {
  constructor() {
    super("malformed hello answer");
    this.name = "MalformedHello";
  }
}

/** The failure shown when the backend's `hello` answer cannot be read. */
export const MALFORMED_HELLO_REASON = "The backend's answer to hello could not be read. Update Papote, or report this if it persists.";

/** Sends `hello` through `send` and reads the answer; rejects with `MalformedHello` when it is not a `HelloResult`. */
export async function askHello(send: () => Promise<unknown>): Promise<HelloResult> {
  const answer = readHello(await send());
  if (answer === null) throw new MalformedHello();
  return answer;
}

/** `value` as a `HelloResult`, or `null` when it lacks the fields the shell reads. */
export function readHello(value: unknown): HelloResult | null {
  if (typeof value !== "object" || value === null) return null;
  const { api, server, host } = value as Record<string, unknown>;
  if (typeof api !== "number" || typeof server !== "string") return null;
  if (host !== undefined && host !== null && typeof host !== "string") return null;
  return value as HelloResult;
}
