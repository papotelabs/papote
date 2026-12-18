// What every provider plugin's backend answers alike (a status feed, the refresh setting) and the
// checks of it. The answer may come from another version of the backend, so nothing is drawn
// before it is checked. A plugin adds its own fields (a status page's description, an incident's
// affected services) through the `extra` checks of `isStatusRead`.

import { isObject } from "../view/util.js";

/** One service of a status feed. */
export interface Service {
  name: string;
  /** The feed's own word for its state; the plugin's strings give it words (`svc.<status>`). */
  status: string;
}

/** An incident still open: what every feed says of one. */
export interface Incident {
  name: string;
  status: string;
  impact: string;
  url: string | null;
  updatedAt: string | null;
  latestUpdate: string | null;
}

/** What a status holds for every provider. */
export interface StatusLike {
  indicator: string;
  url: string;
  components: Service[];
  incidents: Incident[];
}

/** `status.read`: the status and when the backend read it (ms). */
export interface StatusReadOf<S extends StatusLike = StatusLike> {
  status: S;
  readAt: number;
}

/** The event the backend sends when `statusRefreshMinutes` changes, and `settings.read`'s answer. */
export const SETTINGS_EVENT = "settings";

export const isText = (v: unknown): v is string => typeof v === "string";
/** A text or `null`. */
export const isTextOrNull = (v: unknown): v is string | null => v === null || typeof v === "string";
/** A text, `null` or missing (a backend older than the field). */
export const isTextOrMissing = (v: unknown): v is string | null | undefined => v === undefined || isTextOrNull(v);
export const isTexts = (v: unknown): v is string[] => Array.isArray(v) && v.every(isText);

/** A service: a name and a state. */
export function isService(v: unknown): v is Service {
  return isObject(v) && isText(v.name) && isText(v.status);
}

/** An incident's common fields; `orNull` says how a missing link, time or update is read. */
export function isIncident(v: unknown, orNull: (v: unknown) => boolean = isTextOrNull): v is Incident {
  return isObject(v) && isText(v.name) && isText(v.status) && isText(v.impact)
    && orNull(v.url) && orNull(v.updatedAt) && orNull(v.latestUpdate);
}

/** How a plugin's status read differs from the common one. */
export interface StatusReadChecks {
  /** The status's own extra fields. */
  status?: (status: Record<string, unknown>) => boolean;
  /** An incident, when the plugin's carry more than the common fields. */
  incident?: (incident: unknown) => boolean;
}

/** Whether `v` is a `status.read` answer: the common fields, then the plugin's own checks. */
export function isStatusRead(v: unknown, checks: StatusReadChecks = {}): boolean {
  if (!isObject(v) || typeof v.readAt !== "number" || !isObject(v.status)) return false;
  const s = v.status;
  return isText(s.indicator) && isText(s.url) && (checks.status?.(s) ?? true)
    && Array.isArray(s.components) && s.components.every((c) => isService(c))
    && Array.isArray(s.incidents) && s.incidents.every((i) => (checks.incident ? checks.incident(i) : isIncident(i)));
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
