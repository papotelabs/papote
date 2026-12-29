// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// state of the Gemini CLI, how it signs in (the CLI's own order of the methods), the status's
// marks, and the services that are not operational. Plain functions, tested in test/model.test.ts.

import type { StatusState } from "@papote/plugin";
import { columnsOf, httpsOnly, isoMs, troubled, type CliAbsence } from "@papote/plugin/provider";
import type { GeminiAuth, GeminiCli } from "../shared/types.ts";

/**
 * Where the Gemini CLI stands, for the words and the badges. Not found is why it is not ready
 * (`CliAbsence`): `missing` (granted, nothing usable at its path: Detect again finds it),
 * `notGranted` (not in the plugin's grant: Grant again) or `blocked` (Unblock). An older
 * backend's answer, which says none, is taken for `notGranted`: it is the usual one.
 */
export type CliState = CliAbsence | "problem" | "ready";

export function cliState(cli: GeminiCli): CliState {
  if (!cli.found) return cli.state === undefined || cli.state === "ready" ? "notGranted" : cli.state;
  return cli.problem ? "problem" : "ready";
}

/** Whether the CLI is not ready for the plugin: its state is one `cliEmpty` draws. */
export const isAbsence = (state: CliState): state is CliAbsence => state === "missing" || state === "notGranted" || state === "blocked";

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

export { columnsOf, httpsOnly, isoMs, troubled };
