// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// state of the Codex CLI. Plain functions, tested in test/model.test.ts; the services' and the
// status page's marks are the SDK's (`@papote/plugin/provider`).

import type { CliAbsence } from "@papote/plugin/provider";
import type { CodexCli } from "../shared/types.ts";

/**
 * Where the Codex CLI stands, for the words and the badges. Not found is why it is not ready
 * (`CliAbsence`): `missing` (granted, nothing usable at its path: Detect again finds it),
 * `notGranted` (not among the plugin's programs: Grant again) or `blocked` (Unblock). An older
 * backend's answer, which says none, is taken for `notGranted`: it is the usual one.
 */
export type CliState = CliAbsence | "problem" | "signedOut" | "ready";

export function cliState(cli: CodexCli): CliState {
  if (!cli.found) return cli.state === undefined || cli.state === "ready" ? "notGranted" : cli.state;
  if (cli.problem) return "problem";
  if (cli.signedIn === false) return "signedOut";
  return "ready";
}

/** Whether the CLI is not ready for the plugin: its state is one `cliEmpty` draws. */
export const isAbsence = (state: CliState): state is CliAbsence => state === "missing" || state === "notGranted" || state === "blocked";
