// What the Runner tab shows under the selected script's head, and what it reads for it beyond the
// list: the log of the run shown (kept while it is the same run, so a redraw of the head never
// draws it again), History, or what Run holds instead (detail.ts's `body`); why the log could not
// be read; and a failed run's last error lines, read once. The tab says where it goes (`attach`)
// and what to show (`show`), and hands it the backend's events.

import { call, el, navigate } from "@papote/plugin/view";
import { body, loggedRun, type DetailActions, type DetailState } from "./detail.ts";
import { message } from "./errors.ts";
import { HistoryPane } from "./historyPane.ts";
import { RETRY_MS, asTail, type TailLine } from "./logModel.ts";
import { keyOf, type Run } from "./model.ts";
import type { Place } from "@papote/plugin-common/place";
import { RunLog } from "./runLog.ts";
import type { Strings } from "./strings.ts";

export interface RunPaneHooks {
  words(): Strings;
  compact(): boolean;
  actions: DetailActions;
  /** What the head says changed (the log's problem, a failed run's last lines): draw it again. */
  redraw(): void;
}

export class RunPane {
  /** The run whose log History opens: the address's, or the one the person opened. */
  chosen: string | null = null;
  /** Why the log shown could not be read, or null. */
  logProblem: string | null = null;
  private readonly hooks: RunPaneHooks;
  private place: Place | null = null;
  private log: RunLog | null = null;
  private history: HistoryPane | null = null;
  /**
   * The last error lines of each failed run shown, by run id: asked once, or why they could not
   * be read (asked again [`RETRY_MS`] later, as the log is).
   */
  private readonly tails = new Map<string, TailLine[] | "asked" | { problem: string }>();

  constructor(hooks: RunPaneHooks) {
    this.hooks = hooks;
  }

  /** The tab's tree was built again: the pane goes in `place` now (null: it has none). */
  attach(place: Place | null): void {
    this.leave();
    this.place = place;
  }

  /** Leaves what the pane showed: its log or its History. */
  leave(): void {
    this.log?.dispose();
    this.log = null;
    this.history?.dispose();
    this.history = null;
  }

  /** The last error lines of `run` when it failed, read once: `tail` is null until they come. */
  tailOf(run: Run | null): Pick<DetailState, "tail" | "tailProblem"> {
    if (run) this.askTail(run);
    const tail = run ? this.tails.get(run.id) : undefined;
    return { tail: Array.isArray(tail) ? tail : null, tailProblem: typeof tail === "object" && !Array.isArray(tail) ? tail.problem : null };
  }

  private askTail(run: Run): void {
    if (run.state !== "failed" || this.tails.has(run.id)) return;
    this.tails.set(run.id, "asked");
    void call<unknown>("tail", { run: run.id })
      .then((v) => this.tails.set(run.id, asTail(v) ?? []))
      .catch((e: unknown) => {
        this.tails.set(run.id, { problem: message(e) });
        // Forgotten after a while, so the next drawing of the run asks again.
        setTimeout(() => {
          if (!Array.isArray(this.tails.get(run.id))) this.tails.delete(run.id);
          this.hooks.redraw();
        }, RETRY_MS);
      })
      .then(() => this.hooks.redraw());
  }

  /** The log of the run shown (kept while it is the same run), History, or what Run holds instead; null: nothing. */
  show(s: DetailState | null): void {
    const place = this.place;
    if (!place) return;
    const { actions } = this.hooks;
    const w = this.hooks.words();
    const compact = this.hooks.compact();
    const run = s ? loggedRun(s) : null;
    const e = s?.entry;
    if (s && run && e) {
      place.set(`log:${run.id}`, () => {
        this.leave();
        this.logProblem = null;
        this.log = new RunLog({ run: run.id, startedAt: run.startedAt, name: e.name ?? "", cwd: e.valid ? e.cwd : null, compact, past: false }, w, { problem: (p) => this.setLogProblem(p) });
        return this.log.node;
      });
      return;
    }
    if (s?.view === "history" && e?.name) {
      const name = e.name;
      place.set(`history:${keyOf(name)}`, () => {
        this.leave();
        this.history = new HistoryPane({ name, cwd: e.valid ? e.cwd : null, compact, chosen: this.chosen }, w, {
          toRun: () => actions.view("run"),
          opened: (id) => {
            this.chosen = id;
            navigate({ query: id === null ? { script: name } : { script: name, run: id } });
          },
          stop: (id) => actions.stop(id, name),
        });
        void this.history.load();
        return this.history.node;
      });
      return;
    }
    this.leave();
    place.set(s ? JSON.stringify(["body", s.entry, s.view, s.busy]) : "", () => (s ? el("ui-stack", { pad: 4 }, [body(s, actions, w)]) : null));
  }

  private setLogProblem(problem: string | null): void {
    if (problem === this.logProblem) return;
    this.logProblem = problem;
    this.hooks.redraw();
  }

  /** Shows the line that starts with `query` in the log. */
  find(query: string): void {
    this.log?.find(query);
  }

  /** Opens run `id` in History: at once when History is shown, else when it is next drawn. */
  openRun(id: string): void {
    this.chosen = id;
    this.history?.open(id);
  }

  /** The backend's `run.log`: lines for the log shown. */
  feed(data: unknown): void {
    this.log?.feed(data);
    this.history?.feed(data);
  }

  /** The backend's `run.ended`. */
  ended(data: unknown): void {
    this.log?.ended(data);
    this.history?.ended(data);
  }

  /** The stored history changed: History reads it again. */
  reloadHistory(): void {
    void this.history?.load();
  }
}
