// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// state of the Codex CLI. Plain functions, tested in test/model.test.ts; the services' and the
// status page's marks are the SDK's (`@papote/plugin/provider`).

import type { CodexCli } from "../shared/types.ts";

/**
 * Where the Codex CLI stands, for the words and the badges. Not found is `missing` (granted to
 * the plugin, nothing at its path: Detect again finds it) or `notGranted` (`codex` is not among
 * the plugin's programs, or was never found: Grant again or Detect again), which an older
 * backend's answer is taken for: it is the usual one.
 */
export type CliState = "missing" | "notGranted" | "problem" | "signedOut" | "ready";

export function cliState(cli: CodexCli): CliState {
  if (!cli.found) return cli.state === "missing" ? "missing" : "notGranted";
  if (cli.problem) return "problem";
  if (cli.signedIn === false) return "signedOut";
  return "ready";
}
