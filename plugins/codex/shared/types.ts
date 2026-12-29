// What the backend's handlers answer (backend/src/plugin.rs) and how the views check it: the answer
// may come from another version of the backend, so nothing is drawn before it is checked.

import {
  DEFAULT_REFRESH_MINUTES, MAX_REFRESH_MINUTES, MIN_REFRESH_MINUTES, SETTINGS_EVENT, isIncident, isStatusRead as isStatusReadOf, isText,
  isTextOrMissing, refreshMinutesOf, type CliAbsence, type Incident, type Service, type StatusLike, type StatusReadOf,
} from "@papote/plugin/provider";
import { isObject } from "@papote/plugin/view";

/**
 * The Codex CLI as `cli.inspect` answers it. Today's backend runs `codex --version` only: `path`,
 * `signedIn` and `signInMethod` are left out, and the views say the sign-in is not read. A backend
 * that gets them from Papote's own check of `codex` adds them, and the views draw them.
 */
export interface CodexCli {
  found: boolean;
  /** How `codex` stands for the plugin (asked without running it); missing from an older backend. */
  state?: "ready" | CliAbsence;
  version: string | null;
  /** Why the version could not be read, in words; null when it was. */
  problem: string | null;
  /** When it was run (ms); missing from an older backend. */
  detectedAt?: number;
  path?: string | null;
  /** `true` or `false` when known; missing or null: not read. */
  signedIn?: boolean | null;
  /** `ChatGPT` or `API key`, when signed in and said. */
  signInMethod?: string | null;
}

export type { Service, Incident };

/** The status page's summary, as `status.read` answers it. */
export interface ServiceStatus extends StatusLike {
  /** `none`, `minor`, `major`, `critical` or `maintenance`. */
  indicator: string;
  description: string;
  updatedAt: string | null;
}

/** `status.read`: the summary and when the backend read it (ms). */
export type StatusRead = StatusReadOf<ServiceStatus>;

/** A text, `null` or missing: a backend older than the field leaves it out. */
const isTextOrNull = isTextOrMissing;

/** A state `cli.inspect` may answer; another (a newer backend's) is left out, as an older backend's missing one. */
const isCliState = (v: unknown): v is CodexCli["state"] => v === "ready" || v === "missing" || v === "notGranted" || v === "blocked";

/** A checked detection, its optional fields made `null` when missing; undefined when it is not one. */
export function cliOf(v: unknown): CodexCli | undefined {
  if (!isObject(v) || typeof v.found !== "boolean") return undefined;
  if (!isTextOrNull(v.version) || !isTextOrNull(v.problem) || !isTextOrNull(v.path) || !isTextOrNull(v.signInMethod)) return undefined;
  if (v.detectedAt !== undefined && typeof v.detectedAt !== "number") return undefined;
  if (v.signedIn !== undefined && v.signedIn !== null && typeof v.signedIn !== "boolean") return undefined;
  return {
    found: v.found,
    ...(isCliState(v.state) ? { state: v.state } : {}),
    version: v.version ?? null,
    problem: v.problem ?? null,
    ...(typeof v.detectedAt === "number" ? { detectedAt: v.detectedAt } : {}),
    path: v.path ?? null,
    signedIn: typeof v.signedIn === "boolean" ? v.signedIn : null,
    signInMethod: v.signInMethod ?? null,
  };
}

/** The status page's summary as the backend checks it: the common fields, its description and time. */
export function isStatusRead(v: unknown): v is StatusRead {
  return isStatusReadOf(v, { status: (s) => isText(s.description) && isTextOrNull(s.updatedAt), incident: (i) => isIncident(i, isTextOrNull) });
}

export { DEFAULT_REFRESH_MINUTES, MAX_REFRESH_MINUTES, MIN_REFRESH_MINUTES, SETTINGS_EVENT, refreshMinutesOf };
