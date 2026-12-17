// What the backend's handlers answer (backend/src/plugin.rs, api.rs, service_status.rs) and how
// the views check it: the answer may come from another version of the backend, so nothing is
// drawn before it is checked. No answer ever holds the key: only where it is.

import { isObject } from "@papote/plugin/view";

/** Where the key saved in Papote stands: sent, not saved, or the secret store locked. */
export type SecretState = "stored" | "missing" | "locked";

/** The provider's state as the plugin can tell it. */
export type ApiState = "configured" | "rejected" | "notConfigured" | "locked" | "unknown";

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
  /** `environment` is always `unknown`: a plugin cannot see Papote's environment. */
  key: { secret: SecretState; environment: string };
  state: ApiState;
  httpStatus: number | null;
  problem: string | null;
  models: Model[] | null;
  modelsMore: boolean;
  limits: RateLimit[];
  readAt: number;
}

/** One of the API's services on the status page. */
export interface Service {
  name: string;
  /** `operational`, `degraded_performance`, `partial_outage`, `major_outage`, `under_maintenance`. */
  status: string;
}

/** An open incident that touches the API. */
export interface Incident {
  name: string;
  status: string;
  impact: string;
  url: string | null;
  updatedAt: string | null;
  latestUpdate: string | null;
}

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

const SECRETS: readonly string[] = ["stored", "missing", "locked"];
const STATES: readonly string[] = ["configured", "rejected", "notConfigured", "locked", "unknown"];

const isText = (v: unknown): v is string => typeof v === "string";
const isTextOrNull = (v: unknown): v is string | null => v === null || v === undefined || typeof v === "string";
const isCount = (v: unknown): v is number | null => v === null || (typeof v === "number" && Number.isFinite(v) && v >= 0);

function isModel(v: unknown): v is Model {
  return isObject(v) && isText(v.id) && isText(v.name) && isTextOrNull(v.createdAt);
}

function isLimit(v: unknown): v is RateLimit {
  return isObject(v) && isText(v.kind) && isCount(v.limit) && isCount(v.remaining) && isTextOrNull(v.reset);
}

export function isApiRead(v: unknown): v is ApiRead {
  if (!isObject(v) || !isObject(v.key)) return false;
  return isText(v.key.secret) && SECRETS.includes(v.key.secret) && isText(v.state) && STATES.includes(v.state)
    && (v.httpStatus === null || typeof v.httpStatus === "number") && isTextOrNull(v.problem)
    && (v.models === null || (Array.isArray(v.models) && v.models.every(isModel)))
    && typeof v.modelsMore === "boolean" && Array.isArray(v.limits) && v.limits.every(isLimit)
    && typeof v.readAt === "number";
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
    && Array.isArray(s.api) && s.api.every(isService)
    && Array.isArray(s.incidents) && s.incidents.every(isIncident);
}
