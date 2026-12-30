// A stand-in for the QA's backend in the views' tests: scenarios, runs and findings in memory, the
// handlers the views call, and the `changed` event a change sends every view. A run's rows count its
// own findings (`findingCount`) and the known ones it met again (`knownCount`).

import type { Finding, Run, RunRow, Scenario, ScenarioRow } from "../shared/types.ts";
import type { FakeShell, Handler } from "./fakeShell.ts";

/** How many known findings run `r` met again, as the backend counts them. */
const knownCount = (r: Run): number => r.knownFindingIds?.length ?? 0;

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

  /** Folders made on their own (empty ones); the others come from the scenarios. */
  dirs: string[] = [];

  /** Every folder, parents included, sorted. */
  private allDirs(): string[] {
    const all = new Set<string>();
    for (const dir of [...this.dirs, ...this.scenarios.map((x) => x.dir)]) {
      for (let d = dir; d !== ""; d = d.slice(0, Math.max(0, d.lastIndexOf("/")))) all.add(d);
    }
    return [...all].sort();
  }

  private rowOf(scenario: Scenario): ScenarioRow {
    const last = this.runs.filter((r) => r.scenario === scenario.id).sort((a, b) => b.startedAt - a.startedAt)[0];
    return {
      ...scenario,
      last: last
        ? { runId: last.id, state: last.state, findingCount: last.findingIds.length, knownCount: knownCount(last), startedAt: last.startedAt, ...(last.endedAt ? { endedAt: last.endedAt } : {}) }
        : null,
    };
  }

  private run(id: unknown): Run {
    const run = this.runs.find((r) => r.id === id);
    if (!run) throw new Error(`No run has the id ${String(id)}`);
    return run;
  }

  /** What `runnerScripts` answers: the Runner's script names through QA's slot; a string fails the call with it. */
  scriptNames: unknown = { names: ["dev", "preview"] };

  handlers(): Record<string, Handler> {
    return {
      runnerScripts: () => {
        if (typeof this.scriptNames === "string") throw new Error(this.scriptNames);
        return this.scriptNames;
      },
      scenarios: () => ({ scenarios: this.scenarios.map((x) => this.rowOf(x)), dirs: this.allDirs(), problems: this.problems }),
      runs: (a) => ({
        runs: this.runs.filter((r) => a.scenario === undefined || r.scenario === a.scenario)
          .sort((x, y) => y.startedAt - x.startedAt).map((r): RunRow => ({ ...r, findingCount: r.findingIds.length, knownCount: knownCount(r) })),
      }),
      findings: () => ({ findings: this.findings.map((f) => ({ ...f })) }),
      saveScenario: (a) => {
        this.refused();
        const input = a as unknown as Omit<Scenario, "proposed" | "id" | "dir"> & { id?: string; dir?: string };
        const slug = input.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
        if (slug === "") throw new Error("A scenario needs a name.");
        const before = this.scenarios.find((x) => x.id === input.id);
        const dir = input.dir ?? before?.dir ?? "";
        const id = dir === "" ? slug : `${dir}/${slug}`;
        const saved: Scenario = { ...input, id, dir, proposed: false };
        this.scenarios = [...this.scenarios.filter((x) => x.id !== (input.id ?? id)), saved];
        this.dirs = this.dirs.filter((d) => d !== dir);
        this.changed();
        return saved;
      },
      moveScenario: (a) => {
        this.refused();
        const found = this.scenarios.find((x) => x.id === a.id);
        if (!found) throw new Error(`No scenario has the id ${String(a.id)}`);
        const dir = typeof a.dir === "string" ? a.dir : found.dir;
        const slug = typeof a.name === "string" ? a.name : found.id.slice(found.id.lastIndexOf("/") + 1);
        found.dir = dir;
        found.id = dir === "" ? slug : `${dir}/${slug}`;
        this.changed();
        return { id: found.id };
      },
      createScenarioDir: (a) => {
        this.refused();
        this.dirs.push(String(a.dir));
        this.changed();
        return { dir: String(a.dir) };
      },
      renameScenarioDir: (a) => {
        this.refused();
        const path = String(a.dir);
        const to = String(a.to);
        const moved = (p: string): string => (p === path || p.startsWith(`${path}/`) ? to + p.slice(path.length) : p);
        this.dirs = this.dirs.map(moved);
        for (const x of this.scenarios) {
          x.dir = moved(x.dir);
          x.id = x.dir === "" ? x.id.slice(x.id.lastIndexOf("/") + 1) : `${x.dir}/${x.id.slice(x.id.lastIndexOf("/") + 1)}`;
        }
        this.changed();
        return { dir: to };
      },
      deleteScenarioDir: (a) => {
        this.refused();
        const path = String(a.dir);
        const inside = (p: string): boolean => p === path || p.startsWith(`${path}/`);
        if (this.scenarios.some((x) => inside(x.dir)) || this.dirs.some((d) => d !== path && inside(d))) throw new Error("The folder is not empty.");
        this.dirs = this.dirs.filter((d) => d !== path);
        this.changed();
        return {};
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
