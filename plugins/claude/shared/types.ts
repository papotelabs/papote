// What the backend's handlers answer (backend/src/plugin.rs) and how the views check it: the answer
// may come from another version of the backend, so nothing is drawn before it is checked.

import type { ClaudeCli, PlanUsage, PlanWindow } from "@papote/plugin";
import {
  DEFAULT_REFRESH_MINUTES, MAX_REFRESH_MINUTES, MIN_REFRESH_MINUTES, SETTINGS_EVENT, isIncident, isStatusRead as isStatusReadOf, isText,
  isTextOrMissing, refreshMinutesOf, type Incident, type Service, type StatusLike, type StatusReadOf,
} from "@papote/plugin/provider";
import { isObject } from "@papote/plugin/view";

export type { ClaudeCli, PlanUsage, PlanWindow };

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

/** A text, `null` or missing: a core or backend older than the field leaves it out. */
const isTextOrNull = isTextOrMissing;

/** A detection; `email` and `orgName` may be missing, from a core older than the account. */
export function isCli(v: unknown): v is ClaudeCli {
  return isObject(v) && typeof v.found === "boolean" && typeof v.signedIn === "boolean"
    && isTextOrNull(v.path) && isTextOrNull(v.version) && isTextOrNull(v.signInMethod)
    && isTextOrNull(v.subscription) && isTextOrNull(v.email) && isTextOrNull(v.orgName)
    && isTextOrNull(v.problem);
}

/** A checked detection, the account an older core leaves out made `null`; undefined when it is not one. */
export function cliOf(v: unknown): ClaudeCli | undefined {
  if (!isCli(v)) return undefined;
  return { ...v, email: v.email ?? null, orgName: v.orgName ?? null };
}

export function isWindow(v: unknown): v is PlanWindow {
  return isObject(v) && typeof v.utilization === "number" && Number.isFinite(v.utilization)
    && (v.resetsAt === null || v.resetsAt === undefined || typeof v.resetsAt === "number");
}

/** A plan report: its windows are checked one by one where they are drawn. */
export function isPlan(v: unknown): v is PlanUsage {
  return isObject(v) && (v.reportedAt === undefined || typeof v.reportedAt === "number");
}

/** The status page's summary as the backend checks it: the common fields, its description and time. */
export function isStatusRead(v: unknown): v is StatusRead {
  return isStatusReadOf(v, { status: (s) => isText(s.description) && isTextOrNull(s.updatedAt), incident: (i) => isIncident(i, isTextOrNull) });
}

export { DEFAULT_REFRESH_MINUTES, MAX_REFRESH_MINUTES, MIN_REFRESH_MINUTES, SETTINGS_EVENT, refreshMinutesOf };
