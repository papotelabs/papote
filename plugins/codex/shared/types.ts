// What the backend's handlers answer (backend/src/plugin.rs) and how the views check it: the answer
// may come from another version of the backend, so nothing is drawn before it is checked.

import { isObject } from "@papote/plugin/view";

/**
 * The Codex CLI as `cli.inspect` answers it. Today's backend runs `codex --version` only: `path`,
 * `signedIn` and `signInMethod` are left out, and the views say the sign-in is not read. A backend
 * that gets them from Papote's own check of `codex` adds them, and the views draw them.
 */
export interface CodexCli {
  found: boolean;
  /** How `codex` stands for the plugin (asked without running it); missing from an older backend. */
  state?: "ready" | "missing" | "notGranted";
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

/** One of OpenAI's services on the status page. */
export interface Service {
  name: string;
  /** `operational`, `degraded_performance`, `partial_outage`, `major_outage`, `under_maintenance`. */
  status: string;
}

/** An incident still open on the status page. */
export interface Incident {
  name: string;
  status: string;
  impact: string;
  url: string | null;
  updatedAt: string | null;
  latestUpdate: string | null;
}

/** The status page's summary, as `status.read` answers it. */
export interface ServiceStatus {
  /** `none`, `minor`, `major`, `critical` or `maintenance`. */
  indicator: string;
  description: string;
  url: string;
  updatedAt: string | null;
  components: Service[];
  incidents: Incident[];
}

/** `status.read`: the summary and when the backend read it (ms). */
export interface StatusRead {
  status: ServiceStatus;
  readAt: number;
}

/** The event the backend sends when `statusRefreshMinutes` changes, and `settings.read`'s answer. */
export const SETTINGS_EVENT = "settings";

const isText = (v: unknown): v is string => typeof v === "string";
const isTextOrNull = (v: unknown): v is string | null | undefined => v === null || v === undefined || typeof v === "string";

/** A checked detection, its optional fields made `null` when missing; undefined when it is not one. */
export function cliOf(v: unknown): CodexCli | undefined {
  if (!isObject(v) || typeof v.found !== "boolean") return undefined;
  if (!isTextOrNull(v.version) || !isTextOrNull(v.problem) || !isTextOrNull(v.path) || !isTextOrNull(v.signInMethod)) return undefined;
  if (v.detectedAt !== undefined && typeof v.detectedAt !== "number") return undefined;
  if (v.signedIn !== undefined && v.signedIn !== null && typeof v.signedIn !== "boolean") return undefined;
  return {
    found: v.found,
    ...(v.state === "ready" || v.state === "missing" || v.state === "notGranted" ? { state: v.state } : {}),
    version: v.version ?? null,
    problem: v.problem ?? null,
    ...(typeof v.detectedAt === "number" ? { detectedAt: v.detectedAt } : {}),
    path: v.path ?? null,
    signedIn: typeof v.signedIn === "boolean" ? v.signedIn : null,
    signInMethod: v.signInMethod ?? null,
  };
}

function isService(v: unknown): v is Service {
  return isObject(v) && isText(v.name) && isText(v.status);
}

function isIncident(v: unknown): v is Incident {
  return isObject(v) && isText(v.name) && isText(v.status) && isText(v.impact)
    && isTextOrNull(v.url) && isTextOrNull(v.updatedAt) && isTextOrNull(v.latestUpdate);
}

export function isStatusRead(v: unknown): v is StatusRead {
  if (!isObject(v) || typeof v.readAt !== "number" || !isObject(v.status)) return false;
  const s = v.status;
  return isText(s.indicator) && isText(s.description) && isText(s.url) && isTextOrNull(s.updatedAt)
    && Array.isArray(s.components) && s.components.every(isService)
    && Array.isArray(s.incidents) && s.incidents.every(isIncident);
}

/** How often the views read again, in minutes, until the setting says otherwise. */
export const DEFAULT_REFRESH_MINUTES = 5;
/** The least and the most minutes `statusRefreshMinutes` may be. */
export const MIN_REFRESH_MINUTES = 1;
export const MAX_REFRESH_MINUTES = 60;

/** `refreshMinutes` of `settings.read` or the `settings` event, when it is one. */
export function refreshMinutesOf(v: unknown): number | null {
  if (!isObject(v)) return null;
  const m = v.refreshMinutes;
  return typeof m === "number" && Number.isInteger(m) && m >= MIN_REFRESH_MINUTES && m <= MAX_REFRESH_MINUTES ? m : null;
}
