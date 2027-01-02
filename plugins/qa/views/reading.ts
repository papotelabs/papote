// What the tab reads from the backend in one go: the scenarios, the findings and the runs of the
// scenario the centre will show, each answer checked (model.ts).

import { call, reason } from "@papote/plugin/view";
import type { Finding, RunRow, ScenarioRow } from "../shared/types.ts";
import { readFindings, readRuns, readScenarios } from "./model.ts";
import type { Strings } from "./strings.ts";

/** What a read gave; or, as a string, why it failed, as the toast says it. */
export type Read = {
  problems: { file: string; problem: string }[];
  scenarios: ScenarioRow[];
  dirs: string[];
  findings: Finding[];
  runs: RunRow[];
  pick: string | null;
} | string;

/** Reads everything; `chosen` names the scenario the centre shows among those read (null: none), whose runs are read too. Never rejects. */
export async function readAll(s: Strings, chosen: (list: readonly ScenarioRow[]) => string | null): Promise<Read> {
  const unreadable = s.t("loadFailed", { reason: s.t("unreadable") });
  try {
    const [a, b] = await Promise.all([call("scenarios", {}), call("findings", {})]);
    const list = readScenarios(a);
    const all = readFindings(b);
    if (list === null || all === null) return unreadable;
    const pick = chosen(list.scenarios);
    const got = pick === null ? [] : readRuns(await call("runs", { scenario: pick }));
    if (got === null) return unreadable;
    return { problems: list.problems, scenarios: list.scenarios, dirs: list.dirs, findings: all, runs: got, pick };
  } catch (error) {
    return s.t("loadFailed", { reason: reason(error) });
  }
}
