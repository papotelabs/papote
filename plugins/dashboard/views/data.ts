// The view's side of the file (wiki: Dashboard plugin › Storage): what the backend last answered,
// the version it was read at, and each change sent with that version. A change over a file that
// changed since is refused by the backend (`conflict`): the data is read again and the caller says
// so. Todo changes are the backend's small operations, sent without a version.

import { call } from "@papote/plugin/view";
import { asReadAnswer, asSlotList, type DashboardData, type Limits, type ReadAnswer, type SlotList, type Written } from "../shared/types.ts";

/** How a change ended: saved, refused because the file changed, or failed with a reason. */
export type Outcome<T = object> = { ok: true; value: T } | { ok: false; conflict: true } | { ok: false; conflict: false; reason: string };

function reasonOf(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export class Data {
  answer: ReadAnswer | null = null;
  /** Why the last read failed (the backend did not answer). */
  readError: string | null = null;
  /** The lent panels; `null` while asked; `{ error }` when asking failed. */
  list: SlotList | null | { error: string } = null;
  /**
   * Told when a read gave nothing to draw: the file's (`read`: the backend did not answer;
   * `unreadable`: the file is not one of dashboards) or the lent panels' list's (`list`). Only
   * when the failure is new or the person asked for the read: the reads the page makes by itself
   * (an event, the tab shown again) do not tell the same failure twice.
   */
  onFailure: ((what: "read" | "unreadable" | "list", reason: string) => void) | null = null;
  private problem: string | null = null;
  private listProblem: string | null = null;

  get version(): string {
    return this.answer?.version ?? "";
  }

  get dashboards(): DashboardData[] {
    return this.answer?.dashboards ?? [];
  }

  get limits(): Limits {
    return this.answer?.limits ?? { maxDashboards: 9, maxPanels: 12, maxConfigKB: 16 };
  }

  /** The approval hash of panel `id`'s automation as read with the dashboards shown; `undefined`: none. */
  hashOf(id: string): string | undefined {
    return this.answer?.hashes[id];
  }

  /** Whether the file can be changed: read, and not unreadable. */
  get writable(): boolean {
    return this.answer !== null && this.answer.state !== "unreadable";
  }

  /** Whether the file, though read, is not one of dashboards: nothing of it is drawn or saved over. */
  get unreadable(): boolean {
    return this.answer?.state === "unreadable";
  }

  /** Reads the file; `asked`: by the person (Retry), so a failure is told even when it is the same. */
  async read(asked = false): Promise<void> {
    try {
      const a = asReadAnswer(await call("dashboards.read"));
      this.answer = a;
      this.readError = a ? null : "the backend answered something else than dashboards";
    } catch (e) {
      this.readError = reasonOf(e);
    }
    const unreadable = this.readError === null && this.unreadable;
    const problem = this.readError ?? (unreadable ? (this.answer?.reason ?? "") : null);
    if (problem !== null && (asked || problem !== this.problem)) this.onFailure?.(unreadable ? "unreadable" : "read", problem);
    this.problem = problem;
  }

  /** Asks the lent panels; `asked`: as {@link read}. */
  async readList(asked = false): Promise<void> {
    try {
      const l = asSlotList(await call("contributions.list"));
      this.list = l ?? { error: "the core answered something else than a list" };
    } catch (e) {
      this.list = { error: reasonOf(e) };
    }
    const problem = "error" in this.list ? this.list.error : null;
    if (problem !== null && (asked || problem !== this.listProblem)) this.onFailure?.("list", problem);
    this.listProblem = problem;
  }

  /** Sends a change made with the version read; reads the file again after it, whatever happened. */
  private async write<T extends object>(handler: string, args: Record<string, unknown>, versioned = true): Promise<Outcome<T>> {
    let out: Outcome<T>;
    try {
      const v = await call<Written<T>>(handler, versioned ? { version: this.version, ...args } : args);
      out = "conflict" in v ? { ok: false, conflict: true } : { ok: true, value: v };
    } catch (e) {
      out = { ok: false, conflict: false, reason: reasonOf(e) };
    }
    await this.read();
    return out;
  }

  /** Saves `dashboard`; once saved, `hashes` holds the approval hash of each automation saved (unchecked). */
  saveDashboard(dashboard: DashboardData): Promise<Outcome<{ hashes?: unknown }>> {
    return this.write("dashboard.save", { dashboard });
  }

  createDashboard(): Promise<Outcome<{ id: string }>> {
    return this.write("dashboard.create", {});
  }

  deleteDashboard(id: string): Promise<Outcome> {
    return this.write("dashboard.delete", { id });
  }

  /** Moves panel `panel` to dashboard `to` in one write, on the first empty slot it fits there. */
  transfer(panel: string, to: string): Promise<Outcome> {
    return this.write("panel.transfer", { panel, to });
  }

  order(ids: string[]): Promise<Outcome> {
    return this.write("dashboards.order", { ids });
  }

  todo(op: "add" | "set" | "remove" | "clear-done", args: Record<string, unknown>): Promise<Outcome> {
    return this.write(`todo.${op}`, args, false);
  }
}
