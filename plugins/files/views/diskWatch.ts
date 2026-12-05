// Noticing that the file shown changed on disk, so its editor brings the change in (`rebase`;
// wiki: Code editor widget › Changes on disk: rebase, decision 2 of Files).
//
// The spec has Files' backend watch the folder through `papote:watch`, which Papote does not give
// a plugin yet (Plugin sandbox, "Proposed; not built"). Until it does, the view looks: every
// POLL_MS it asks `editor.version` of the file shown (cheap while the file's size and time
// hold), and when the version is not the last one it knows, it tells the pane, which sends
// `rebase`. The backend's own writes for the agent come at once, as the notice `disk`, and make it
// look now. The versions the editor reports (`ready`, `saved`, `merged`, `conflict`, `resolved`)
// are recorded, so the editor's own saves and a clash already shown are not sent again.

/** How often the file shown is looked at, in milliseconds. */
export const POLL_MS = 2000;

/** What the watcher needs: the backend's call, a timer, and who to tell. */
export interface WatchHooks {
  version(path: string): Promise<unknown>;
  /** The file's version is not the last one known: send `rebase`. */
  changed(path: string): void;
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
  /** The last version known per file: the editor's, or the disk's last seen. */
  private readonly known = new Map<string, string>();
  private timer: unknown = null;
  /** Rises with each look and each file watched, so an older answer is dropped. */
  private seq = 0;
  private readonly hooks: WatchHooks;

  constructor(hooks: WatchHooks) {
    this.hooks = hooks;
  }

  /** Watches `path` (null: nothing). */
  watch(path: string | null): void {
    if (path === this.path) return;
    this.path = path;
    this.seq += 1;
    this.stop();
    if (path !== null) this.later();
  }

  /** The editor holds `version` of `path` (its base): no rebase for that one. */
  seen(path: string, version: string): void {
    this.known.set(path, version);
  }

  /** Looks at once (the backend wrote `path`, or an editor just became ready). */
  poke(path: string): void {
    if (path !== this.path) return;
    this.stop();
    void this.look();
  }

  private stop(): void {
    if (this.timer !== null) this.hooks.cancel(this.timer);
    this.timer = null;
  }

  private later(): void {
    this.timer = this.hooks.schedule(() => {
      this.timer = null;
      void this.look();
    }, POLL_MS);
  }

  private async look(): Promise<void> {
    const path = this.path;
    if (path === null) return;
    const seq = ++this.seq;
    let answer: unknown = null;
    try {
      answer = await this.hooks.version(path);
    } catch {
      // A failed look is not a change; the next one may answer.
    }
    if (seq !== this.seq || path !== this.path) return;
    const now = versionOf(answer);
    const known = this.known.get(path);
    if (now !== null && known !== undefined && now !== known) {
      this.known.set(path, now);
      this.hooks.changed(path);
    }
    this.later();
  }
}
