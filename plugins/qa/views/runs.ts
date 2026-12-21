// The run parts of the tab: the header's "last run" line and the table of past runs (the panel of a
// run under way: runPanel.ts).

import { el, type WireElement } from "@papote/plugin/view";
import type { Run, RunRow } from "../shared/types.ts";
import { costText, shortCommit } from "./model.ts";
import type { Strings } from "./strings.ts";

const commitsText = (s: Strings, run: Run): string => (run.commits === undefined ? s.t("none") : s.plural("commits", run.commits));

/** "Last run <time> · 12 commits since a1b2c3d", or "No run yet". */
export function lastRunLine(s: Strings, last: Run | null): WireElement {
  if (!last) return el("ui-text", { size: "small", emphasis: "low" }, [s.t("noLastRun")]);
  const since = last.fromCommit && last.commits !== undefined
    ? s.t("sinceCommit", { commits: s.plural("commits", last.commits), commit: shortCommit(last.fromCommit) })
    : "";
  return el("ui-row", { gap: 1, wrap: true, align: "center" }, [
    el("ui-text", { size: "small", emphasis: "low" }, [s.t("lastRun")]),
    el("ui-time", { at: last.startedAt }, []),
    ...(since ? [el("ui-text", { size: "small", emphasis: "low" }, [since])] : []),
  ]);
}

/** The table of past runs, newest first. */
export function runsTable(s: Strings, runs: readonly RunRow[]): WireElement {
  return el("ui-table", {
    label: s.t("runs"),
    columns: [
      { label: s.t("colDate") },
      { label: s.t("colCommits"), hideBelow: "regular" },
      { label: s.t("colTarget"), hideBelow: "regular" },
      { label: s.t("colRunFindings"), align: "end" },
      { label: s.t("colCost"), align: "end", hideBelow: "regular" },
    ],
  }, runs.map((run) => el("ui-table-row", { key: run.id }, [
    el("ui-time", { at: run.startedAt }, []),
    commitsText(s, run),
    s.t("target", { target: run.target, instances: run.instances }),
    String(run.findingCount),
    run.costMicros === undefined ? s.t("none") : costText(run.costMicros, s.locale),
  ])));
}
