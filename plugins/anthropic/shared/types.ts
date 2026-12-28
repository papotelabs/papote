// What the backend's handlers answer (backend/src/plugin.rs, api.rs, service_status.rs) and how
// the views check it: the answer may come from another version of the backend, so nothing is
// drawn before it is checked. No answer ever holds the key: only where it is.

import { isIncident, isService, isText, isTextOrMissing, type Incident, type Service } from "@papote/plugin/provider";
import { isObject } from "@papote/plugin/view";

/**
 * Where Papote's provider finds the key, as the core's `anthropic.status` says it: the secret
 * store (which wins), `ANTHROPIC_API_KEY` in Papote's environment, the store locked with the
 * variable unset, or nowhere; `unknown` when the core could not say.
 */
export type KeyFound = "stored" | "env" | "locked" | "missing" | "unknown";

/**
 * The provider's state as the plugin can tell it. `environment`: the key comes from
 * `ANTHROPIC_API_KEY`, which the plugin cannot send, so the API was not asked.
 */
export type ApiState = "configured" | "rejected" | "environment" | "notConfigured" | "locked" | "unknown";

/** One model of the API's list. */
export interface Model {
  id: string;
  name: string;
  createdAt: string | null;
}

/** One kind of rate limit the API reported in its headers. */
export interface RateLimit {
  /** `requests`, `tokens`, `input-tokens` or `output-tokens`. */
  kind: string;
  limit: number | null;
  remaining: number | null;
  /** RFC 3339, as the API gave it. */
  reset: string | null;
}

/** `api.read`. */
export interface ApiRead {
  apiKey: KeyFound;
  state: ApiState;
  httpStatus: number | null;
  problem: string | null;
  models: Model[] | null;
  modelsMore: boolean;
  limits: RateLimit[];
  readAt: number;
}

export type { Service, Incident };

/** `status.read`: the API's part of the status page and when the backend read it (ms). */
export interface StatusRead {
  status: {
    /** `none`, `minor`, `major`, `critical` or `maintenance`. */
    indicator: string;
    description: string;
    url: string;
    updatedAt: string | null;
    api: Service[];
    incidents: Incident[];
  };
  readAt: number;
}

/** The event the backend sends when the key is saved or cleared. */
export const KEY_EVENT = "key";

const FOUND: readonly string[] = ["stored", "env", "locked", "missing", "unknown"];
const STATES: readonly string[] = ["configured", "rejected", "environment", "notConfigured", "locked", "unknown"];

/** A text, `null` or missing: a backend older than the field leaves it out. */
const isTextOrNull = isTextOrMissing;
const isCount = (v: unknown): v is number | null => v === null || (typeof v === "number" && Number.isFinite(v) && v >= 0);

function isModel(v: unknown): v is Model {
  return isObject(v) && isText(v.id) && isText(v.name) && isTextOrNull(v.createdAt);
}

function isLimit(v: unknown): v is RateLimit {
  return isObject(v) && isText(v.kind) && isCount(v.limit) && isCount(v.remaining) && isTextOrNull(v.reset);
}

export function isApiRead(v: unknown): v is ApiRead {
  if (!isObject(v)) return false;
  return isText(v.apiKey) && FOUND.includes(v.apiKey) && isText(v.state) && STATES.includes(v.state)
    && (v.httpStatus === null || typeof v.httpStatus === "number") && isTextOrNull(v.problem)
    && (v.models === null || (Array.isArray(v.models) && v.models.every(isModel)))
    && typeof v.modelsMore === "boolean" && Array.isArray(v.limits) && v.limits.every(isLimit)
    && typeof v.readAt === "number";
}

export function isStatusRead(v: unknown): v is StatusRead {
  if (!isObject(v) || typeof v.readAt !== "number" || !isObject(v.status)) return false;
  const s = v.status;
  return isText(s.indicator) && isText(s.description) && isText(s.url) && isTextOrNull(s.updatedAt)
    && Array.isArray(s.api) && s.api.every(isService)
    && Array.isArray(s.incidents) && s.incidents.every((i) => isIncident(i, isTextOrNull));
}
