// The centre of the tab for the selected scenario: its head (name, script, tags, Run / Edit /
// Delete), what the scenario says (goal, steps, expected result) and its results (results.ts);
// and Delete's confirmation.

import { el, type ElementNode, type WireElement } from "@papote/plugin/view";
import type { Finding, RunRow, ScenarioRow } from "../shared/types.ts";
import type { DetailActions } from "./detail.ts";
import { resultsView } from "./results.ts";
import type { Strings } from "./strings.ts";

/** What the scenario's buttons do. */
export interface ScenarioActions {
  run(scenario: ScenarioRow): void;
  edit(scenario: ScenarioRow): void;
  askDelete(scenario: ScenarioRow): void;
  confirmDelete(): void;
  cancelDelete(): void;
}

const heading = (text: string): WireElement => el("ui-text", { emphasis: "high", size: "small" }, [text]);

/** The goal, the numbered steps and the expected result; a part the file leaves empty is left out. */
function spec(s: Strings, scenario: ScenarioRow): WireElement {
  const parts: WireElement[] = [];
  if (scenario.goal.trim() !== "") parts.push(heading(s.t("goal")), el("ui-text", {}, [scenario.goal]));
  if (scenario.steps.length > 0) {
    parts.push(heading(s.t("steps")), ...scenario.steps.map((step, i) => el("ui-text", {}, [`${i + 1}. ${step}`])));
  }
  if (scenario.expected.trim() !== "") parts.push(heading(s.t("expectedResult")), el("ui-text", {}, [scenario.expected]));
  return el("ui-panel", { label: s.t("specTitle") }, [el("ui-stack", { gap: 2, pad: 3 }, parts)]);
}

/** The head: the name, with the script and the tags as facts, and the actions. */
function head(s: Strings, scenario: ScenarioRow, a: ScenarioActions): WireElement {
  const buttons = [
    el("ui-button", { tone: "primary", icon: "play" }, [s.t("run")], { press: () => a.run(scenario) }),
    el("ui-button", { icon: "pencil" }, [s.t("edit")], { press: () => a.edit(scenario) }),
    el("ui-button", { icon: "trash-2", tone: "danger", emphasis: "low" }, [s.t("delete")], { press: () => a.askDelete(scenario) }),
  ];
  return el("ui-page-header", { title: scenario.name }, [
    el("ui-page-meta", {}, [
      el("ui-row", { gap: 2, wrap: true, align: "center" }, [
        ...(scenario.dir !== "" ? [el("ui-text", { size: "small" }, [s.t("folder")]), el("ui-code", {}, [scenario.dir])] : []),
        el("ui-text", { size: "small" }, [s.t("script")]),
        el("ui-code", {}, [scenario.script]),
        ...scenario.tags.map((tag) => el("ui-badge", {}, [tag])),
        ...(scenario.proposed ? [el("ui-badge", { tone: "primary", icon: "sparkles" }, [s.t("proposed")])] : []),
      ]),
    ]),
    el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions") }, buttons),
  ]);
}

/** The selected scenario's whole centre, with its runs and the findings of those runs. */
export function scenarioDetail(
  s: Strings, scenario: ScenarioRow, runs: readonly RunRow[], findings: readonly Finding[],
  a: ScenarioActions & DetailActions,
): ElementNode {
  return el("ui-stack", { gap: 0 }, [
    head(s, scenario, a),
    el("ui-stack", { gap: 3, pad: 4 }, [
      ...(scenario.proposed ? [el("ui-text", { size: "small", emphasis: "low" }, [s.t("proposedNote")])] : []),
      spec(s, scenario),
      ...resultsView(s, runs, findings, a),
    ]),
  ]);
}

/** The centre while several scenarios are selected: how many, and Run and Delete for all of them. */
export function selectionPane(s: Strings, scenarios: readonly ScenarioRow[], a: { run(scenarios: readonly ScenarioRow[]): void; askDelete(scenarios: readonly ScenarioRow[]): void }): ElementNode {
  return el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.plural("selectedMany", scenarios.length) }, [
      el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions") }, [
        el("ui-button", { tone: "primary", icon: "play" }, [s.plural("runMany", scenarios.length)], { press: () => a.run(scenarios) }),
        el("ui-button", { icon: "trash-2", tone: "danger", emphasis: "low" }, [s.plural("deleteMany", scenarios.length)], { press: () => a.askDelete(scenarios) }),
      ]),
    ]),
    el("ui-stack", { gap: 2, pad: 4 }, [
      el("ui-text", { size: "small", emphasis: "low" }, [s.t("selectedManyText")]),
      ...scenarios.map((x) => el("ui-text", {}, [x.name])),
    ]),
  ]);
}

/** Delete's confirmation for `scenarios` (one or several). */
export function deleteDialog(s: Strings, scenarios: readonly ScenarioRow[], a: Pick<ScenarioActions, "confirmDelete" | "cancelDelete">): ElementNode {
  const one = scenarios.length === 1 ? scenarios[0] : undefined;
  return el("ui-confirm", {
    open: true,
    title: one ? s.t("deleteTitle", { name: one.name }) : s.t("deleteManyTitle", { count: scenarios.length }),
    text: one ? s.t("deleteText", { id: one.id }) : s.t("deleteManyText"),
    confirmLabel: one ? s.t("deleteConfirm") : s.plural("deleteMany", scenarios.length),
    cancelLabel: s.t("cancel"),
    tone: "danger",
  }, [], { confirm: () => a.confirmDelete(), close: () => a.cancelDelete() });
}
