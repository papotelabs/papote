// Noticing that the file shown changed on disk, so its editor brings the change in (`rebase`;
// wiki: Code editor widget › Changes on disk: rebase, decision 2 of Files).
//
// Papote tells the view when the file shown changes (`papote:watch`, the SDK's `watchPaths`): the
// view then asks `editor.version` of it, and when the version is not the last one it knows, it
// tells the pane, which sends `rebase`. A look every SAFETY_MS stays as a net under the watch (a
// watch that missed one). While the watch is not up, and when it cannot be (no grant, too many
// watches), the view looks every POLL_MS instead, as it did before the watch existed. The
// backend's own writes for the agent come at once, as the notice `disk`, and make it look now. The
// versions the editor reports (`ready`, `saved`, `merged`, `conflict`, `resolved`) are recorded,
// so the editor's own saves and a clash already shown are not sent again. A file gone from disk
// (deleted or moved) is told once (`gone`), and again once it is back.

import { createPoller, type Poller } from "@papote/plugin/view";
import { docId } from "./root.ts";

/** How often the file shown is looked at without a watch, in milliseconds. */
export const POLL_MS = 2000;
/** How often it is looked at under a watch, in milliseconds. */
export const SAFETY_MS = 60000;
/** Files whose last version is kept: the most recently seen; a file shown again is seen again when its editor is ready. */
export const KNOWN_MAX = 64;

/** What the watcher needs: the backend's call, a timer, and who to tell. */
export interface WatchHooks {
  version(path: string): Promise<unknown>;
  /** Asks Papote to tell when `path` changes; rejects when it cannot. Absent: the view looks every POLL_MS. */
  watchFiles?(path: string, onChange: () => void): Promise<{ stop(): Promise<void> }>;
  /** Whether the view is shown; no look while it is not. Absent: always. */
  visible?(): boolean;
  /** The file's version is not the last one known: send `rebase`. */
  changed(path: string): void;
  /** The file is no longer on disk (`gone`: deleted or moved), or is there again (`back`); told once each way. */
  gone?(path: string, gone: boolean): void;
  schedule(fn: () => void, ms: number): unknown;
  cancel(handle: unknown): void;
}

function versionOf(answer: unknown): string | null {
  if (typeof answer !== "object" || answer === null) return null;
  const v = (answer as { version?: unknown }).version;
  return typeof v === "string" ? v : null;
}

export class DiskWatch {
  private path: string | null = null;
  /**
   * The last version known per file, the most recently seen last: the editor's, or the disk's last
   * seen. Keyed by document id (root.ts), since a worktree's `a.txt` is not the main checkout's.
   */
  private readonly known = new Map<string, string>();
  private poll: Poller;
  private readonly hooks: WatchHooks;
  /** The Papote watch on the file shown, once it is up; the look then runs only as a safety net. */
  private push: { stop(): Promise<void> } | null = null;
  /** Which `watch(path)` call the push watch being set up belongs to: an overtaken one is stopped. */
  private generation = 0;
  private shown = true;
  /** The look runs at SAFETY_MS (the push watch is up), not at POLL_MS. */
  private slow = false;

  constructor(hooks: WatchHooks) {
    this.hooks = hooks;
    this.poll = this.build(POLL_MS);
  }

  /** A poller at `everyMs`. A failed look is not a change; the next one may answer. It drops an answer for a file no longer watched. */
  private build(everyMs: number): Poller {
    const hooks = this.hooks;
    return createPoller<unknown>({
      read: () => {
        const path = this.path;
        const key = path === null ? null : docId(path);
        return path === null ? Promise.resolve(null) : this.hooks.version(path).then((answer) => ({ path, key, answer }));
      },
      onAnswer: (found) => { this.looked(found); },
      everyMs,
      readOnStart: false,
      timers: { set: (fn, ms) => hooks.schedule(fn, ms), clear: (handle) => { hooks.cancel(handle); } },
      ...(hooks.visible ? { isVisible: () => hooks.visible?.() ?? true } : {}),
    });
  }

  /** Looks every `everyMs` instead of the cadence it had, for the file shown. */
  private retime(everyMs: number): void {
    this.poll.stop();
    this.poll = this.build(everyMs);
    this.poll.setVisible(this.shown);
    this.slow = everyMs !== POLL_MS;
    if (this.path !== null) this.poll.start();
  }

  /**
   * Watches `path` (null: nothing). With `watchFiles`, Papote tells when the file changes and the
   * look every POLL_MS gives way to one every SAFETY_MS; until the watch is up, and when it cannot
   * be (no grant, too many watches), the look keeps its POLL_MS.
   */
  watch(path: string | null): void {
    if (path === this.path) return;
    this.path = path;
    this.absent = false;
    this.generation += 1;
    const mine = this.generation;
    const push = this.push;
    this.push = null;
    if (push !== null) void push.stop();
    // Back to the quick look until the new file's watch is up.
    if (this.slow) this.retime(POLL_MS);
    this.poll.stop();
    if (path === null) return;
    this.poll.start();
    const { watchFiles } = this.hooks;
    if (watchFiles === undefined) return;
    watchFiles(path, () => { if (mine === this.generation) this.poll.refresh(); }).then(
      (made) => {
        if (mine !== this.generation) {
          void made.stop();
          return;
        }
        this.push = made;
        this.retime(SAFETY_MS);
      },
      () => undefined,
    );
  }

  /** The editor holds `version` of `path` (its base): no rebase for that one. */
  seen(path: string, version: string): void {
    this.remember(docId(path), version);
  }

  /** The version the editor of `path` holds as its base (or the disk's last seen), if kept. */
  knownVersion(path: string): string | null {
    return this.known.get(docId(path)) ?? null;
  }

  /** Keeps `version` of the document `key` as the newest entry, dropping the oldest past KNOWN_MAX. */
  private remember(key: string, version: string): void {
    this.known.delete(key);
    this.known.set(key, version);
    for (const old of this.known.keys()) {
      if (this.known.size <= KNOWN_MAX) break;
      this.known.delete(old);
    }
  }

  /** How many files have a version kept. */
  get knownCount(): number {
    return this.known.size;
  }

  /** Looks at once (the backend wrote `path`, or an editor just became ready). */
  poke(path: string): void {
    if (path === this.path) this.poll.refresh();
  }

  /**
   * Looks now (the Refresh button) and resolves with whether `path` changed on disk since its last
   * version known (the editor was then sent `rebase`). False for a file not shown, a failed look,
   * a hidden view, or no version known yet.
   */
  async check(path: string): Promise<boolean> {
    if (path !== this.path) return false;
    const before = this.changes;
    await this.poll.now();
    return this.changes !== before;
  }

  /** How many changes `looked` told, so `check` sees whether its look found one. */
  private changes = 0;
  /** The last look found the file watched gone from disk. */
  private absent = false;

  /** The view is shown or hidden: no look while hidden, one at once when shown. */
  setVisible(visible: boolean): void {
    this.shown = visible;
    this.poll.setVisible(visible);
  }

  private looked(found: unknown): void {
    if (typeof found !== "object" || found === null) return;
    const { path, key, answer } = found as { path: string; key: string; answer: unknown };
    // A look asked at another root (the tab switched meanwhile) is about another file.
    if (path !== this.path || key !== docId(path)) return;
    const now = versionOf(answer);
    const gone = (answer as { gone?: unknown } | null)?.gone === true;
    if ((gone || now !== null) && gone !== this.absent) {
      this.absent = gone;
      this.hooks.gone?.(path, gone);
    }
    const known = this.known.get(key);
    if (now !== null && known !== undefined && now !== known) {
      this.remember(key, now);
      this.changes += 1;
      this.hooks.changed(path);
    }
  }
}
