// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// state of the Codex CLI, the services that are not operational, and the status page's marks.
// Plain functions, tested in test/model.test.ts.

import type { StatusState } from "@papote/plugin";
import type { CodexCli, Service } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

/** Where the Codex CLI stands, for the words and the badges. */
export type CliState = "missing" | "problem" | "signedOut" | "ready";

export function cliState(cli: CodexCli): CliState {
  if (!cli.found) return "missing";
  if (cli.problem) return "problem";
  if (cli.signedIn === false) return "signedOut";
  return "ready";
}

/** The services the panel lists: those that are not operational, in the page's order. */
export function troubled(services: readonly Service[]): Service[] {
  return services.filter((x) => x.status !== "operational");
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

/** An `https://` address, or null: only these become links. */
export function httpsOnly(url: string | null | undefined): string | null {
  return typeof url === "string" && url.startsWith("https://") ? url : null;
}

/** An ISO time of the status page in ms, or null. */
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
