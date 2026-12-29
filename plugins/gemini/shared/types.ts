// What the backend's handlers answer (backend/src/plugin.rs) and how the views check it: the answer
// may come from another version of the backend, so nothing is drawn before it is checked.

import {
  DEFAULT_REFRESH_MINUTES, MAX_REFRESH_MINUTES, MIN_REFRESH_MINUTES, SETTINGS_EVENT, isIncident, isStatusRead as isStatusReadOf, isTextOrNull, isTexts,
  refreshMinutesOf, type CliAbsence, type Incident as CommonIncident, type Service, type StatusLike, type StatusReadOf,
} from "@papote/plugin/provider";
import { isObject } from "@papote/plugin/view";

/** `cli.inspect`'s `cli`: `gemini --version` as run through Papote. */
export interface GeminiCli {
  /** False when Papote recorded no `gemini` for the plugin, or the plugin is not granted it. */
  found: boolean;
  /** How `gemini` stands for the plugin (asked without running it); missing from an older backend. */
  state?: "ready" | CliAbsence;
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

/** One of the Gemini services the Google Cloud status feed lists: its status is `operational`, `information`, `disruption` or `outage`. */
export type { Service };

/** An incident still open on a watched service. */
export interface Incident extends CommonIncident {
  /** The Gemini services it affects. */
  services: string[];
}

/** The status, as `status.read` answers it. */
export interface ServiceStatus extends StatusLike {
  /** `none`, `notice`, `minor` or `major`. */
  indicator: string;
  incidents: Incident[];
}

/** `status.read`: the status and when the backend read it (ms). */
export type StatusRead = StatusReadOf<ServiceStatus>;

export { DEFAULT_REFRESH_MINUTES, MAX_REFRESH_MINUTES, MIN_REFRESH_MINUTES, SETTINGS_EVENT, refreshMinutesOf };

export function isCli(v: unknown): v is GeminiCli {
  return isObject(v) && typeof v.found === "boolean" && isTextOrNull(v.version) && isTextOrNull(v.problem)
    && (v.state === undefined || v.state === "ready" || v.state === "missing" || v.state === "notGranted" || v.state === "blocked")
    && (v.detectedAt === null || typeof v.detectedAt === "number");
}

export function isAuth(v: unknown): v is GeminiAuth {
  return isObject(v) && typeof v.settingsFile === "boolean" && isTextOrNull(v.selected) && isTextOrNull(v.settingsProblem)
    && typeof v.googleSignIn === "boolean" && isTextOrNull(v.account) && (v.envFile === null || isTexts(v.envFile));
}

const isIncidentRead = (v: unknown): boolean => isIncident(v) && isTexts((v as { services?: unknown }).services);

export function isStatusRead(v: unknown): v is StatusRead {
  return isStatusReadOf(v, { incident: isIncidentRead });
}
