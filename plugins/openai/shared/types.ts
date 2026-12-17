// What the backend's handlers answer (backend/src/plugin.rs) and how the views check it: the answer
// may come from another version of the backend, so nothing is drawn before it is checked.

import { isObject } from "@papote/plugin/view";

/** A model the provider offers. */
export interface Model {
  id: string;
  label: string;
}

/** Where the provider's API key comes from: never the key itself. */
export interface KeySource {
  /** The environment variable read first (`OPENAI_API_KEY`). */
  variable: string;
  /** The variable is set and not blank: it is the key used. */
  variableSet: boolean;
  /** A key is saved in Papote's secret store; `null` when the store is locked or unreadable. */
  saved: boolean | null;
}

/** The OpenAI provider's row of Settings › Providers & models, as `provider.inspect` keeps it. */
export interface ProviderRow {
  id: string;
  label: string;
  /** `available`, `not-configured` or `not-supported-yet`. */
  state: string;
  detail: string;
  /** `no-key`, `key-locked`, `check-failed`…; `null` when nothing is wrong. */
  problem: string | null;
  models: Model[];
  key: KeySource | null;
}

/** `provider.inspect`: the provider's row, `null` when Papote lists no OpenAI provider. */
export interface ProviderRead {
  provider: ProviderRow | null;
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
const isTextOrNull = (v: unknown): v is string | null => v === null || v === undefined || typeof v === "string";

function isModel(v: unknown): v is Model {
  return isObject(v) && isText(v.id) && isText(v.label);
}

function isKey(v: unknown): v is KeySource {
  return isObject(v) && isText(v.variable) && typeof v.variableSet === "boolean"
    && (v.saved === null || typeof v.saved === "boolean");
}

export function isRow(v: unknown): v is ProviderRow {
  return isObject(v) && isText(v.id) && isText(v.label) && isText(v.state) && isText(v.detail)
    && isTextOrNull(v.problem) && Array.isArray(v.models) && v.models.every(isModel)
    && (v.key === null || isKey(v.key));
}

/** A checked `provider.inspect` answer; undefined when it is not one. */
export function providerReadOf(v: unknown): ProviderRead | undefined {
  if (!isObject(v)) return undefined;
  if (v.provider === null) return { provider: null };
  return isRow(v.provider) ? { provider: v.provider } : undefined;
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
