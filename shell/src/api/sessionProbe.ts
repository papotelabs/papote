// Asks the server whether a browser session is still good, before the connection signs the person
// out or opens another socket after one that closed without opening (an outage, a refused session
// and a blocked address look the same there).

import { nativeFetch } from "./guard";
import type { Launch } from "./launch";
import { SESSION_PATH, retryAfterSeconds } from "./session";

/**
 * The server blocked this address (429): every wrong credential sent meanwhile, a socket's
 * included, counts again and lengthens the block. `retryAfterS`: its `Retry-After`, when it gave a
 * whole number of seconds.
 */
export interface BlockedProbe {
  blocked: true;
  retryAfterS?: number;
}

/** What the server said of a session: `refused` (401) alone signs the person out; a {@link BlockedProbe} waits. */
export type SessionProbe = "valid" | "refused" | "unknown" | BlockedProbe;

/** How long the probe may take. */
const PROBE_TIMEOUT_MS = 10_000;

/**
 * `GET /papote/session` on the page's own origin with the session as bearer: 200 is `valid`, 401
 * `refused`, 429 a {@link BlockedProbe}, anything else (another status, no answer) `unknown`. Never
 * rejects. Sent with the `fetch` taken at boot (guard.ts), or `send` where a test passes one.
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
    if (response.status === 429) {
      const retryAfterS = retryAfterSeconds(response);
      return retryAfterS === undefined ? { blocked: true } : { blocked: true, retryAfterS };
    }
    return "unknown";
  } catch {
    return "unknown";
  }
}
