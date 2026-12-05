// The top consumers' change over the range: each listed process's own `history` (with its `pid`
// and `startedAt`), read for the listed ones only and again every `CHANGE_EVERY` seconds of
// samples, so the page adds at most `TOP` small calls per half minute.

import { asProcessHistory, type Point, type Proc, type Range } from "../../shared/answers.ts";

/** How often a listed process's history is read again, in seconds of samples. */
export const CHANGE_EVERY = 30;

interface Entry {
  points: Point[] | null;
  at: number;
  inFlight: boolean;
}

export type Call = (handler: string, args: Record<string, unknown>) => Promise<unknown>;

export class Changes {
  private readonly entries = new Map<string, Entry>();
  private readonly redraw: () => void;

  /** `redraw` is called when an answer comes, to draw the page again with it. */
  constructor(redraw: () => void) {
    this.redraw = redraw;
  }

  private static key(p: Proc, range: Range): string {
    return `${String(p.pid)}:${String(p.startedAt)}:${range}`;
  }

  /** The points of `p` over `range` read so far, or undefined. */
  points(p: Proc, range: Range): Point[] | undefined {
    return this.entries.get(Changes.key(p, range))?.points ?? undefined;
  }

  /** Reads the history of each of `procs` not read in the last `CHANGE_EVERY` s; forgets the others. */
  want(procs: readonly Proc[], range: Range, now: number, call: Call): void {
    const keys = new Set(procs.map((p) => Changes.key(p, range)));
    for (const k of [...this.entries.keys()]) if (!keys.has(k)) this.entries.delete(k);
    for (const p of procs) {
      const key = Changes.key(p, range);
      const entry = this.entries.get(key) ?? { points: null, at: -Infinity, inFlight: false };
      this.entries.set(key, entry);
      if (entry.inFlight || now - entry.at < CHANGE_EVERY) continue;
      entry.at = now;
      entry.inFlight = true;
      const args: Record<string, unknown> = { pid: p.pid, range };
      if (p.startedAt > 0) args.startedAt = p.startedAt;
      call("history", args).then(
        (answer) => { entry.points = asProcessHistory(answer)?.points ?? entry.points; },
        // A failed read leaves the change unknown (no figure), tried again after CHANGE_EVERY.
        () => undefined,
      ).finally(() => {
        entry.inFlight = false;
        if (this.entries.get(key) === entry) this.redraw();
      });
    }
  }
}
