// What the app's launch rejects with for a remote backend: an object `{ kind, message, retryAfterS? }`
// (crates/papote-app/src/remote_session.rs). The local sidecar's errors stay plain strings.

/** Why the app got no session from the remote server. */
export type LaunchRefusalKind = "wrong-key" | "too-many" | "unreachable" | "unexpected" | "broken";

const KINDS: readonly string[] = ["wrong-key", "too-many", "unreachable", "unexpected", "broken"];

/** The longest wait the shell obeys from a server's `Retry-After`, in seconds. */
export const MAX_RETRY_AFTER_S = 3600;

/** A remote backend's launch refusal, as the app worded it. */
export class LaunchRefused extends Error {
  override name = "LaunchRefused";
  constructor(
    readonly kind: LaunchRefusalKind,
    message: string,
    /** Seconds to wait, only with `too-many`. */
    readonly retryAfterS?: number,
  ) {
    super(message);
  }
}

/**
 * The refusal `error` carries, or null for any other shape (a plain string, an `Error`, an object
 * with an unknown kind, a missing message, a `retryAfterS` that is not a number or that comes with
 * another kind): those stay the generic launch failure. Each field is read once.
 */
export function parseLaunchRefusal(error: unknown): LaunchRefused | null {
  if (typeof error !== "object" || error === null || Array.isArray(error) || error instanceof Error) return null;
  const v = error as Record<string, unknown>;
  const kind = v.kind;
  const message = v.message;
  const after = v.retryAfterS;
  if (typeof kind !== "string" || !KINDS.includes(kind) || typeof message !== "string") return null;
  if (after === undefined || after === null) return new LaunchRefused(kind as LaunchRefusalKind, message);
  if (kind !== "too-many" || typeof after !== "number" || !Number.isFinite(after) || after < 0) return null;
  return new LaunchRefused("too-many", message, Math.min(Math.max(Math.ceil(after), 1), MAX_RETRY_AFTER_S));
}
