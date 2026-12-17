// What the backend's handlers answer (backend/src/plugin.rs) and how the views check it: the answer
// may come from another version of the backend, so nothing is drawn before it is checked.

import { isObject } from "@papote/plugin/view";

/** `cli.inspect`'s `cli`: `gemini --version` as run through Papote. */
export interface GeminiCli {
  /** False when Papote recorded no `gemini` for the plugin, or the plugin is not granted it. */
  found: boolean;
  version: string | null;
  /** Why the version could not be read, in words. */
  problem: string | null;
  /** When it was run, ms. */
  detectedAt: number | null;
}

/** `auth.read`'s `auth`: the sign-in, from the files of `~/.gemini`. Never a secret's value. */
export interface GeminiAuth {
  /** `~/.gemini/settings.json` is there. */
  settingsFile: boolean;
  /** The method it chose: `oauth-personal`, `gemini-api-key`, `vertex-ai`, `cloud-shell`, `compute-default-credentials`. */
  selected: string | null;
  /** Why `settings.json` could not be read. */
  settingsProblem: string | null;
  /** A Google-account sign-in is cached (`oauth_creds.json` is there). */
  googleSignIn: boolean;
  /** The Google account signed in, from `google_accounts.json`. */
  account: string | null;
  /** The variables `~/.gemini/.env` sets, by name; null when there is no such file. */
  envFile: string[] | null;
}

/** One of the Gemini services the Google Cloud status feed lists. */
export interface Service {
  name: string;
  /** `operational`, `information`, `disruption` or `outage`. */
  status: string;
}

/** An incident still open on a watched service. */
export interface Incident {
  name: string;
  status: string;
  /** The feed's severity: `low`, `medium`, `high`, or empty. */
  impact: string;
  url: string | null;
  updatedAt: string | null;
  latestUpdate: string | null;
  services: string[];
}

/** The status, as `status.read` answers it. */
export interface ServiceStatus {
  /** `none`, `notice`, `minor` or `major`. */
  indicator: string;
  url: string;
  components: Service[];
  incidents: Incident[];
}

/** `status.read`: the status and when the backend read it (ms). */
export interface StatusRead {
  status: ServiceStatus;
  readAt: number;
}

/** The event the backend sends when `statusRefreshMinutes` changes, and `settings.read`'s answer. */
export const SETTINGS_EVENT = "settings";

const isText = (v: unknown): v is string => typeof v === "string";
const isTextOrNull = (v: unknown): v is string | null => v === null || typeof v === "string";
const isTexts = (v: unknown): v is string[] => Array.isArray(v) && v.every(isText);

export function isCli(v: unknown): v is GeminiCli {
  return isObject(v) && typeof v.found === "boolean" && isTextOrNull(v.version) && isTextOrNull(v.problem)
    && (v.detectedAt === null || typeof v.detectedAt === "number");
}

export function isAuth(v: unknown): v is GeminiAuth {
  return isObject(v) && typeof v.settingsFile === "boolean" && isTextOrNull(v.selected) && isTextOrNull(v.settingsProblem)
    && typeof v.googleSignIn === "boolean" && isTextOrNull(v.account) && (v.envFile === null || isTexts(v.envFile));
}

function isService(v: unknown): v is Service {
  return isObject(v) && isText(v.name) && isText(v.status);
}

function isIncident(v: unknown): v is Incident {
  return isObject(v) && isText(v.name) && isText(v.status) && isText(v.impact)
    && isTextOrNull(v.url) && isTextOrNull(v.updatedAt) && isTextOrNull(v.latestUpdate) && isTexts(v.services);
}

export function isStatusRead(v: unknown): v is StatusRead {
  if (!isObject(v) || typeof v.readAt !== "number" || !isObject(v.status)) return false;
  const s = v.status;
  return isText(s.indicator) && isText(s.url)
    && Array.isArray(s.components) && s.components.every(isService)
    && Array.isArray(s.incidents) && s.incidents.every(isIncident);
}

/** How often the views read again, in minutes, until the setting says otherwise. */
export const DEFAULT_REFRESH_MINUTES = 5;
export const MIN_REFRESH_MINUTES = 1;
export const MAX_REFRESH_MINUTES = 60;

/** `refreshMinutes` of `settings.read` or the `settings` event, when it is one. */
export function refreshMinutesOf(v: unknown): number | null {
  if (!isObject(v)) return null;
  const m = v.refreshMinutes;
  return typeof m === "number" && Number.isInteger(m) && m >= MIN_REFRESH_MINUTES && m <= MAX_REFRESH_MINUTES ? m : null;
}
