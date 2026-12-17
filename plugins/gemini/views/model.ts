// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// state of the Gemini CLI, how it signs in (the CLI's own order of the methods), the status's
// marks, and the services that are not operational. Plain functions, tested in test/model.test.ts.

import type { StatusState } from "@papote/plugin";
import type { GeminiAuth, GeminiCli, Service } from "../shared/types.ts";

/** Where the Gemini CLI stands, for the words and the badges. */
export type CliState = "missing" | "problem" | "ready";

export function cliState(cli: GeminiCli): CliState {
  if (!cli.found) return "missing";
  return cli.problem ? "problem" : "ready";
}

/**
 * The sign-in's state: `ready` (the files show what it needs), `signedOut` (a Google account
 * chosen with no sign-in cached), `unchecked` (what it needs may be in the environment, which
 * the plugin cannot see), `none` (no method chosen), `unreadable` (settings.json is broken).
 */
export type SignInState = "ready" | "signedOut" | "unchecked" | "none" | "unreadable";

export interface SignIn {
  /** The method the CLI would use; null when none is known. */
  method: string | null;
  /** Where the method comes from: `settings.json`, or the variables of `~/.gemini/.env`. */
  from: "settings" | "envFile" | null;
  state: SignInState;
}

/** The method `.env`'s variables make the CLI use when settings.json chose none, in its order. */
function methodFromEnv(env: ReadonlySet<string>): string | null {
  if (env.has("GOOGLE_GENAI_USE_GCA")) return "oauth-personal";
  if (env.has("GOOGLE_GENAI_USE_VERTEXAI")) return "vertex-ai";
  if (env.has("GEMINI_API_KEY")) return "gemini-api-key";
  return null;
}

function stateOf(method: string, auth: GeminiAuth, env: ReadonlySet<string>): SignInState {
  switch (method) {
    case "oauth-personal":
      return auth.googleSignIn ? "ready" : "signedOut";
    case "gemini-api-key":
      return env.has("GEMINI_API_KEY") ? "ready" : "unchecked";
    case "vertex-ai":
      return env.has("GOOGLE_API_KEY") || (env.has("GOOGLE_CLOUD_PROJECT") && env.has("GOOGLE_CLOUD_LOCATION")) ? "ready" : "unchecked";
    default:
      return "unchecked";
  }
}

export function signIn(auth: GeminiAuth): SignIn {
  if (auth.settingsProblem) return { method: null, from: null, state: "unreadable" };
  const env = new Set(auth.envFile ?? []);
  const fromEnv = methodFromEnv(env);
  const method = auth.selected ?? fromEnv;
  if (method === null) return { method: null, from: null, state: "none" };
  return { method, from: auth.selected ? "settings" : "envFile", state: stateOf(method, auth, env) };
}

/** The services the panel lists: those that are not operational, in the feed's order. */
export function troubled(services: readonly Service[]): Service[] {
  return services.filter((x) => x.status !== "operational");
}

/** A service's state on the shared vocabulary (`ui-status` gives it its tone and mark). */
export function serviceLook(status: string): { state: StatusState; icon?: string } {
  switch (status) {
    case "operational": return { state: "succeeded" };
    case "information": return { state: "idle", icon: "info" };
    case "disruption": return { state: "warning" };
    default: return { state: "error" };
  }
}

/** The overall indicator on the shared vocabulary. */
export function overallLook(indicator: string): { state: StatusState; icon?: string } {
  switch (indicator) {
    case "none": return { state: "succeeded" };
    case "notice": return { state: "idle", icon: "info" };
    case "minor": return { state: "warning" };
    default: return { state: "error" };
  }
}

/** An `https://` address, or null: only these become links. */
export function httpsOnly(url: string | null | undefined): string | null {
  return typeof url === "string" && url.startsWith("https://") ? url : null;
}

/** An ISO time of the feed in ms, or null. */
export function isoMs(iso: string | null): number | null {
  if (!iso) return null;
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : null;
}

/** `columns` of the Dashboard's context, 1 to 4; 2 when it says none. */
export function columnsOf(context: unknown): number {
  const c = typeof context === "object" && context !== null ? (context as Record<string, unknown>).columns : undefined;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 2;
}
