// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// state of the Codex CLI, the services that are not operational, and the status page's marks.
// Plain functions, tested in test/model.test.ts.

import type { StatusState } from "@papote/plugin";
import { columnsOf, httpsOnly, isoMs, troubled } from "@papote/plugin/provider";
import type { CodexCli } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

/**
 * Where the Codex CLI stands, for the words and the badges. Not found is `missing` (granted to
 * the plugin, nothing at its path: Detect again finds it) or `notGranted` (the plugin is added
 * again with `codex` ticked), which an older backend's answer is taken for: it is the usual one.
 */
export type CliState = "missing" | "notGranted" | "problem" | "signedOut" | "ready";

export function cliState(cli: CodexCli): CliState {
  if (!cli.found) return cli.state === "missing" ? "missing" : "notGranted";
  if (cli.problem) return "problem";
  if (cli.signedIn === false) return "signedOut";
  return "ready";
}

/** A service's state on the shared vocabulary (`ui-status` gives it its tone and mark, words stay the view's); maintenance keeps its wrench. */
export function serviceLook(status: string): { state: StatusState; icon?: string } {
  switch (status) {
    case "operational": return { state: "succeeded" };
    case "degraded_performance": return { state: "warning" };
    case "under_maintenance": return { state: "idle", icon: "wrench" };
    default: return { state: "error" };
  }
}

/** The status page's overall indicator on the shared vocabulary. */
export function overallLook(indicator: string): { state: StatusState; icon?: string } {
  switch (indicator) {
    case "none": return { state: "succeeded" };
    case "minor": return { state: "warning" };
    case "maintenance": return { state: "idle", icon: "wrench" };
    default: return { state: "error" };
  }
}

/**
 * The overall line: "All systems operational" in the view's words when nothing is wrong, else
 * the page's own description (in English: the status page has no other).
 */
export function overallText(indicator: string, description: string, s: Strings): string {
  if (indicator === "none") return s.t("allOk");
  return description === "" ? indicator : description;
}

export { columnsOf, httpsOnly, isoMs, troubled };
