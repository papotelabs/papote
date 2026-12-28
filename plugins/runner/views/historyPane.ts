// History of one script in the Runner tab (wiki: Runner plugin, The Runner tab, "History"; Logs and
// history): reads the backend's `history`, draws the table (history.ts), and opens a past run's
// stored log below it in a `ui-log` (runLog.ts) with **Delete log**. Each part is a place of its
// own, so a read of the history that changed nothing sends nothing and never draws the log again.

import { call, el, type ElementNode } from "@papote/plugin/view";
import { deleteLogDialog, historyTable, pastHead, type HistoryActions } from "./history.ts";
import { asHistory, openedRun, type PastRun } from "./historyModel.ts";
import { isLive } from "./model.ts";
import { Place } from "@papote/plugin-common/place";
import { RunLog } from "./runLog.ts";
import type { Strings } from "./strings.ts";

export interface HistoryHost {
  /** Back to the Run tab. */
  toRun(): void;
  /** The run whose log is open changed (the address follows it). */
  opened(run: string | null): void;
  /** Stops a live run in an agent's worktree. */
  stop(run: string): void;
}

export class HistoryPane {
  readonly node: ElementNode;
  private runs: PastRun[] | null = null;
  private error: string | null = null;
  private chosen: string | null;
  private deleting: PastRun | null = null;
  private busy = false;
  private logProblem: string | null = null;
  private runLog: RunLog | null = null;
  private disposed = false;
  private readonly table: Place;
  private readonly head: Place;
  private readonly log: Place;
  private readonly dialog: Place;
  private readonly actions: HistoryActions;
  private readonly name: string;
  private readonly cwd: string | null;
  private readonly compact: boolean;
  private readonly w: Strings;
  private readonly host: HistoryHost;

  /** History of the script `name` (run in `cwd`), opening the run `chosen` when listed. */
  constructor(o: { name: string; cwd: string | null; compact: boolean; chosen: string | null }, w: Strings, host: HistoryHost) {
    this.name = o.name;
    this.cwd = o.cwd;
    this.compact = o.compact;
    this.chosen = o.chosen;
    this.w = w;
    this.host = host;
    const parts = [el("ui-stack", { pad: 4 }, []), el("ui-stack", { gap: 0 }, []), el("ui-stack", { gap: 0 }, []), el("ui-stack", { gap: 0 }, [])] as const;
    [this.table, this.head, this.log, this.dialog] = parts.map((n) => new Place(n)) as [Place, Place, Place, Place];
    this.node = el("ui-stack", { gap: 0 }, [...parts]);
    this.actions = {
      open: (run) => this.open(run),
      toRun: () => host.toRun(),
      askDeleteLog: (run) => {
        this.deleting = run;
        this.render();
      },
      cancelDeleteLog: () => {
        this.deleting = null;
        this.render();
      },
      confirmDeleteLog: (run) => void this.deleteLog(run),
      stop: (run) => host.stop(run.id),
    };
  }

  /** Reads the script's runs again and redraws. */
  async load(): Promise<void> {
    try {
      const runs = asHistory(await call<unknown>("history", { name: this.name }));
      if (!runs) throw new Error(this.w.t("log.badAnswer"));
      this.runs = runs;
      this.error = null;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    }
    if (!this.disposed) this.render();
  }

  /** A `run.log` or `run.ended` event, for the open log. */
  feed(data: unknown): void {
    this.runLog?.feed(data);
  }

  ended(data: unknown): void {
    this.runLog?.ended(data);
  }

  dispose(): void {
    this.disposed = true;
    this.runLog?.dispose();
    this.runLog = null;
  }

  /** Opens `run`'s log below the table, when it is listed. */
  open(run: string): void {
    this.chosen = run;
    this.host.opened(run);
    this.render();
  }

  private async deleteLog(run: string): Promise<void> {
    this.deleting = null;
    this.busy = true;
    this.render();
    try {
      await call("deleteLog", { run });
      this.logProblem = null;
    } catch (e) {
      this.logProblem = this.w.t("hist.deleteFailed", { reason: e instanceof Error ? e.message : String(e) });
    } finally {
      this.busy = false;
    }
    await this.load();
  }

  render(): void {
    if (this.disposed) return;
    const now = Date.now();
    const runs = this.runs ?? [];
    const opened = this.runs === null ? null : openedRun(runs, this.chosen);
    // A live run's log is Run's, but for a run in an agent's worktree, which Run does not show.
    const shown = opened?.log === "kept" && (!isLive(opened) || opened.worktree !== null) ? opened : null;
    const s = { name: this.name, runs: this.runs, error: this.error, opened: shown?.id ?? null };
    this.table.set(JSON.stringify([new Date(now).toDateString(), s]), () => historyTable(s, this.w, now, this.actions));
    this.head.set(JSON.stringify([new Date(now).toDateString(), shown, this.busy, this.logProblem]), () => {
      if (!shown) return null;
      const problem = this.logProblem ? [el("ui-text", { size: "small", tone: "warning" }, [this.logProblem])] : [];
      return el("ui-stack", { gap: 0 }, [pastHead(shown, this.busy, this.w, now, this.actions), ...problem]);
    });
    this.log.set(shown ? `log:${shown.id}` : "", () => {
      this.runLog?.dispose();
      this.runLog = null;
      if (!shown) return null;
      this.runLog = new RunLog({ run: shown.id, startedAt: shown.startedAt, name: this.name, cwd: this.cwd, compact: this.compact, past: !isLive(shown) }, this.w, {
        problem: (p) => {
          if (p === this.logProblem) return;
          this.logProblem = p;
          this.render();
        },
      });
      return this.runLog.node;
    });
    this.dialog.set(this.deleting ? `delete:${this.deleting.id}` : "", () => (this.deleting ? deleteLogDialog(this.deleting, this.w, now, this.actions) : null));
  }
}
