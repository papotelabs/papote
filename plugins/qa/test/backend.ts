// A stand-in for the QA's backend in the views' tests: scenarios, runs and findings in memory, the
// handlers the views call, and the `changed` event a change sends every view.

import type { Finding, Run, RunRow, Scenario, ScenarioRow } from "../shared/types.ts";
import type { FakeShell, Handler } from "./fakeShell.ts";

export class FakeBackend {
  scenarios: Scenario[];
  runs: Run[];
  findings: Finding[];
  problems: { file: string; problem: string }[] = [];
  /** Set to make the next change fail with this message. */
  refuse: string | null = null;
  shell: FakeShell | null = null;
  private created = 0;

  constructor(scenarios: Scenario[] = [], runs: Run[] = [], findings: Finding[] = []) {
    this.scenarios = scenarios.map((x) => ({ ...x }));
    this.runs = runs.map((r) => ({ ...r }));
    this.findings = findings.map((f) => ({ ...f }));
  }

  private refused(): void {
    const why = this.refuse;
    if (why !== null) {
      this.refuse = null;
      throw new Error(why);
    }
  }

  private changed(): void {
    this.shell?.viewEvent("changed", {});
  }

  private change(id: unknown, edit: (f: Finding) => void): Finding {
    this.refused();
    const found = this.findings.find((f) => f.id === id);
    if (!found) throw new Error(`No finding has the id ${String(id)}`);
    edit(found);
    this.changed();
    return { ...found };
  }

  private rowOf(scenario: Scenario): ScenarioRow {
    const last = this.runs.filter((r) => r.scenario === scenario.id).sort((a, b) => b.startedAt - a.startedAt)[0];
    return {
      ...scenario,
      last: last ? { runId: last.id, state: last.state, findingCount: last.findingIds.length, startedAt: last.startedAt, ...(last.endedAt ? { endedAt: last.endedAt } : {}) } : null,
    };
  }

  private run(id: unknown): Run {
    const run = this.runs.find((r) => r.id === id);
    if (!run) throw new Error(`No run has the id ${String(id)}`);
    return run;
  }

  handlers(): Record<string, Handler> {
    return {
      scenarios: () => ({ scenarios: this.scenarios.map((x) => this.rowOf(x)), problems: this.problems }),
      runs: (a) => ({
        runs: this.runs.filter((r) => a.scenario === undefined || r.scenario === a.scenario)
          .sort((x, y) => y.startedAt - x.startedAt).map((r): RunRow => ({ ...r, findingCount: r.findingIds.length })),
      }),
      findings: () => ({ findings: this.findings.map((f) => ({ ...f })) }),
      saveScenario: (a) => {
        this.refused();
        const input = a as unknown as Omit<Scenario, "proposed" | "id"> & { id?: string };
        const id = input.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
        if (id === "") throw new Error("A scenario needs a name.");
        const saved: Scenario = { ...input, id, proposed: false };
        this.scenarios = [...this.scenarios.filter((x) => x.id !== (input.id ?? id)), saved];
        this.changed();
        return saved;
      },
      deleteScenario: (a) => {
        this.refused();
        this.scenarios = this.scenarios.filter((x) => x.id !== a.id);
        this.changed();
        return {};
      },
      createRun: (a) => {
        this.refused();
        const scenario = this.scenarios.find((x) => x.id === a.scenario);
        if (!scenario) throw new Error(`No scenario has the id ${String(a.scenario)}`);
        this.created += 1;
        const runId = `r_new${this.created}`;
        this.runs.push({ id: runId, scenario: scenario.id, scenarioName: scenario.name, startedAt: Date.now(), state: "pending", findingIds: [] });
        this.changed();
        return { runId, title: `QA: ${scenario.name}`, task: `Play ${scenario.id} as run ${runId}` };
      },
      createBatch: (a) => {
        this.refused();
        const ids = a.scenarios as string[];
        const found = ids.map((id) => {
          const scenario = this.scenarios.find((x) => x.id === id);
          if (!scenario) throw new Error(`No scenario has the id ${id}`);
          return scenario;
        });
        const runIds = found.map((scenario) => {
          this.created += 1;
          const runId = `r_new${this.created}`;
          this.runs.push({ id: runId, scenario: scenario.id, scenarioName: scenario.name, startedAt: Date.now(), state: "pending", findingIds: [] });
          return runId;
        });
        this.changed();
        return { runIds, title: `QA: ${found.length} scenarios`, task: found.map((x, i) => `Play ${x.id} as run ${runIds[i]}`).join("\n") };
      },
      attachConversation: (a) => {
        this.refused();
        const run = this.run(a.runId);
        run.conversation = a.conversation as Run["conversation"];
        this.changed();
        return { ...run };
      },
      dropRun: (a) => {
        this.refused();
        this.runs = this.runs.filter((r) => r.id !== a.runId);
        this.changed();
        return {};
      },
      ignore: (a) => this.change(a.id, (f) => { f.state = "ignored"; }),
      restore: (a) => this.change(a.id, (f) => { f.state = "new"; }),
      markFixing: (a) => this.change(a.id, (f) => { f.state = "fixing"; f.fixConversation = a.conversation as Finding["fixConversation"]; }),
      markFixed: (a) => this.change(a.id, (f) => { f.state = "fixed"; }),
    };
  }
}
