// A stand-in for the QA's backend in the views' tests: runs and findings in memory, the handlers the
// views call, and the `changed` event a change sends every view.

import type { Counts, Finding, Run, RunRow } from "../shared/types.ts";
import type { FakeShell, Handler } from "./fakeShell.ts";

export class FakeBackend {
  runs: Run[];
  findings: Finding[];
  running: Run | null = null;
  /** Set to make the next change fail with this message. */
  refuse: string | null = null;
  shell: FakeShell | null = null;
  /** What `automation` answers: the state of Run QA, approved by default. */
  automation: unknown = { state: { key: "run-qa", approved: true, hash: "h1" } };
  /** What `stopRun` says of the automation's run. */
  automationRunning = true;

  constructor(runs: Run[] = [], findings: Finding[] = []) {
    this.runs = runs.map((r) => ({ ...r }));
    this.findings = findings.map((f) => ({ ...f }));
  }

  private counts(): Counts {
    const n = (state: Finding["state"]) => this.findings.filter((f) => f.state === state).length;
    return { new: n("new"), fixing: n("fixing"), fixed: n("fixed"), ignored: n("ignored") };
  }

  private change(id: unknown, edit: (f: Finding) => void): Finding {
    const why = this.refuse;
    if (why !== null) {
      this.refuse = null;
      throw new Error(why);
    }
    const found = this.findings.find((f) => f.id === id);
    if (!found) throw new Error(`No finding has the id ${String(id)}`);
    edit(found);
    this.shell?.viewEvent("changed", {});
    return { ...found };
  }

  handlers(): Record<string, Handler> {
    return {
      overview: () => ({ lastRun: this.runs[0] ?? null, running: this.running, counts: this.counts() }),
      runs: () => ({ runs: this.runs.map((r): RunRow => ({ ...r, findingCount: r.findingIds.length })) }),
      findings: () => ({ findings: this.findings.map((f) => ({ ...f })) }),
      ignore: (a) => this.change(a.id, (f) => { f.state = "ignored"; }),
      restore: (a) => this.change(a.id, (f) => { f.state = "new"; }),
      automation: () => this.automation,
      stopRun: (a) => {
        const run = this.runs.find((r) => r.id === a.runId) ?? null;
        if (run) run.state = "stopped";
        if (run && this.running?.id === run.id) this.running = null;
        this.shell?.viewEvent("changed", {});
        return { run, stoppedAutomation: this.automationRunning };
      },
      markFixing: (a) => this.change(a.id, (f) => { f.state = "fixing"; f.fixConversation = a.conversation as Finding["fixConversation"]; }),
      markFixed: (a) => this.change(a.id, (f) => { f.state = "fixed"; }),
    };
  }
}
