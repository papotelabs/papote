// The log of one run, live in the Run tab or past in History (wiki: Runner plugin, Logs and history;
// Log widget): a `ui-log` with every toolbar control, id `run:<id>`, ANSI and level detection on,
// following the tail, its relative paths read from the script's folder.
//
// The run's stored log (backend/src/stored.rs) is the one copy; the backend's timer appends to it
// and sends each new piece to every view as `run.log`, with its place in the file. This view keeps
// its own place (in `places`, by run, for as long as the worker lives), so two windows on one run
// each take every line once: a piece that starts where the view is goes in; one it has is
// skipped; one past it makes the view read what it missed with the `log` handler first. An empty
// log is read from the start in pages; a log holding lines the view has no place for (the view
// started again) is cleared and read again. The end record draws a divider, "End of the run".

import { call, command, el, navigate, type ElementNode, type LogToolbarControl } from "@papote/plugin/view";
import { RETRY_MS, asEnded, asFeed, asPage, linkHref, logId, type RunEnd } from "./logModel.ts";
import { Splitter, asIs, feedAction, type LogOp } from "./logReader.ts";
import { keptLogOptions } from "./kept.ts";
import type { Strings } from "./strings.ts";

const TOOLBAR: LogToolbarControl[] = ["find", "filter", "levels", "time", "wrap", "follow", "copy"];
/** Pages read in a row at most before the view lets other work in. */
const PAGES_PER_READ = 64;

/** Where this worker is in each run's stored log, kept across the nodes it draws. */
const places = new Map<string, number>();

export interface RunLogHost {
  /** Why the log could not be read, or null once it reads again. */
  problem(reason: string | null): void;
}

export interface RunLogOptions {
  run: string;
  /** When the run started: what names it for the person, never its id. */
  startedAt: number;
  name: string;
  cwd: string | null;
  compact: boolean;
  /** A past run, opened from History. */
  past: boolean;
}

export class RunLog {
  readonly node: ElementNode<"ui-log">;
  readonly run: string;
  private ready = false;
  private reading = false;
  /** The furthest place a piece that came while reading reaches. */
  private pending = 0;
  private disposed = false;
  private retry: ReturnType<typeof setTimeout> | null = null;
  private readonly w: Strings;
  private readonly host: RunLogHost;

  constructor(o: RunLogOptions, w: Strings, host: RunLogHost) {
    this.run = o.run;
    this.w = w;
    this.host = host;
    this.node = el("ui-log", {
      log: logId(o.run),
      label: w.t(o.past ? "log.labelPast" : "log.label", { name: o.name, when: w.when(o.startedAt, Date.now()) }),
      ansi: true,
      detectLevel: true,
      // No `follow`: it follows its end by default, and the shell keeps the person's choice per log
      // (its id). Wrap and the time column are the person's last choice in any run's log (kept.ts).
      ...keptLogOptions.get(),
      lineNumbers: !o.compact,
      toolbar: TOOLBAR,
      placeholder: w.t(o.past ? "log.reading" : "log.waiting"),
      ...(o.cwd ? { cwd: o.cwd } : {}),
    }, [], {
      ready: ({ total }) => this.onReady(total),
      link: (link) => {
        const href = linkHref(link);
        if (href) navigate(href);
      },
      error: ({ message }) => host.problem(w.t("log.refused", { message })),
      options: ({ wrap, timestamps }) => keptLogOptions.set({ wrap, timestamps }),
    });
  }

  /** Opens Find on `query`: an error line of the failure banner, shown in the log. */
  find(query: string): void {
    command(this.node, "find.open", { query });
  }

  /** A `run.log` event: new records of some run. */
  feed(data: unknown): void {
    const f = asFeed(data);
    if (f?.run !== this.run || !this.ready || this.disposed) return;
    if (this.reading) {
      this.pending = Math.max(this.pending, f.next);
      return;
    }
    const have = places.get(this.run) ?? 0;
    const action = feedAction(have, f.at, f.next);
    if (action === "take") {
      this.apply(asIs(f.records));
      places.set(this.run, f.next);
    } else if (action === "read") {
      void this.read(false);
    }
  }

  /** A `run.ended` event: what of the end this view has not read, it reads. */
  ended(data: unknown): void {
    const e = asEnded(data);
    if (e?.run.id !== this.run || !this.ready || this.disposed) return;
    if (this.reading) this.pending = Math.max(this.pending, e.size);
    else if (e.size > (places.get(this.run) ?? 0)) void this.read(false);
  }

  dispose(): void {
    this.disposed = true;
    if (this.retry !== null) clearTimeout(this.retry);
  }

  /** The widget is drawn: an empty log is read from the start; one holding lines goes on from this view's place, or is read again. */
  private onReady(total: number): void {
    if (this.ready) return;
    this.ready = true;
    const known = places.has(this.run);
    if (total > 0 && !known) command(this.node, "clear");
    if (total === 0 || !known) {
      places.delete(this.run);
      void this.read(true);
    } else {
      void this.read(false);
    }
  }

  /** Reads the stored log from this view's place (or its start) to its end, then follows the events. */
  private async read(fresh: boolean): Promise<void> {
    if (this.reading || this.disposed) return;
    this.reading = true;
    this.pending = 0;
    const splitter = fresh ? new Splitter() : null;
    let from: number | undefined = fresh ? undefined : places.get(this.run) ?? 0;
    try {
      for (let i = 0; i < PAGES_PER_READ; i++) {
        const step = await this.readPage(from, splitter);
        if (step === "disposed") return;
        from = step.next;
        if (step.done) break;
      }
      this.host.problem(null);
    } catch (e) {
      if (this.disposed) return;
      this.host.problem(this.w.t("log.problem", { reason: e instanceof Error ? e.message : String(e) }));
      this.retry = setTimeout(() => void this.read(fresh && !places.has(this.run)), RETRY_MS);
    } finally {
      this.reading = false;
    }
    if (!this.disposed && this.pending > (places.get(this.run) ?? 0)) void this.read(false);
  }

  /** One page of the stored log, applied; "disposed" when the view went away meanwhile. */
  private async readPage(from: number | undefined, splitter: Splitter | null): Promise<{ next: number; done: boolean } | "disposed"> {
    const page = asPage(await call<unknown>("log", from === undefined ? { run: this.run } : { run: this.run, from }));
    if (this.disposed) return "disposed";
    if (!page) throw new Error(this.w.t("log.badAnswer"));
    if (from === undefined) this.noteStart(page);
    if (splitter) splitter.add(page.records);
    else this.apply(asIs(page.records));
    places.set(this.run, page.next);
    const done = page.next >= Math.max(page.size, this.pending);
    if (splitter) this.apply(splitter.take(done));
    return { next: page.next, done };
  }

  /** What the first page of a log says about the part that is gone. */
  private noteStart(page: { skipped: number; state: string }): void {
    if (page.skipped > 0) this.note(this.w.t("log.skipped", { size: this.w.bytes(page.skipped) }));
    if (page.state === "removed") this.note(this.w.t("log.removed"));
  }

  private note(text: string): void {
    command(this.node, "append", { lines: [{ text, stream: "system" }] });
  }

  private apply(ops: readonly LogOp[]): void {
    for (const op of ops) {
      if (op.kind === "lines") command(this.node, "append", { lines: op.lines });
      else if (op.kind === "chunk") command(this.node, "append", { text: op.text, stream: op.stream, ...(op.ts === undefined ? {} : { ts: op.ts }) });
      else if (op.kind === "close") command(this.node, "append", op.stream ? { close: true, stream: op.stream } : { close: true });
      else command(this.node, "divider", { label: this.endLabel(op.end), tone: "neutral" });
    }
  }

  /** Where the log ends: how the run ended is the head's badge, so only why Papote ended it is said here. */
  private endLabel(end: RunEnd): string {
    if (end.onRestart) return this.w.t("log.endedOnRestart");
    return this.w.t(end.stoppedBy === "worktree-end" ? "log.stoppedByWorktreeEnd" : "log.end");
  }
}
