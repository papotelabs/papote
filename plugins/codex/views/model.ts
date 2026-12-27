// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// state of the Codex CLI. Plain functions, tested in test/model.test.ts; the services' and the
// status page's marks are the SDK's (`@papote/plugin/provider`).

import type { CodexCli } from "../shared/types.ts";

/** Where the Codex CLI stands, for the words and the badges. */
export type CliState = "missing" | "problem" | "signedOut" | "ready";

export function cliState(cli: CodexCli): CliState {
  if (!cli.found) return "missing";
  if (cli.problem) return "problem";
  if (cli.signedIn === false) return "signedOut";
  return "ready";
}
