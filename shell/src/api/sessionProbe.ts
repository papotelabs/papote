// Asks the server whether a browser session is still good, before the connection signs the person
// out for sockets that closed without opening (an outage looks the same as a refusal there).

import { nativeFetch } from "./guard";
import type { Launch } from "./launch";
import { SESSION_PATH } from "./session";

/** What the server said of a session: `refused` (401) alone signs the person out. */
export type SessionProbe = "valid" | "refused" | "unknown";

/** How long the probe may take. */
const PROBE_TIMEOUT_MS = 10_000;

/**
 * `GET /papote/session` on the page's own origin with the session as bearer: 200 is `valid`, 401
 * `refused`, anything else (429, another status, no answer) `unknown`. Never rejects. Sent with the
 * `fetch` taken at boot (guard.ts), or `send` where a test passes one.
 */
export async function probeSession(launch: Launch, send: (input: string, init?: RequestInit) => Promise<Response> = nativeFetch): Promise<SessionProbe> {
  try {
    const response = await send(SESSION_PATH, {
      method: "GET",
      headers: { Authorization: `Bearer ${launch.token}` },
      credentials: "omit",
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(PROBE_TIMEOUT_MS),
    });
    if (response.status === 200) return "valid";
    if (response.status === 401) return "refused";
    return "unknown";
  } catch {
    return "unknown";
  }
}
