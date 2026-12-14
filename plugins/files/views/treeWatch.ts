// Noticing that the Explorer's open folders changed on disk (wiki: Files plugin › The Explorer).
//
// One Papote watch (`papote:watch`, the SDK's `watchPaths`, id `tree`) names the workspace folder
// (`.`) and the open folders, most recently opened first, up to the server's 16 paths a watch. A
// folder's signature on the server is its entries' names, sizes and dates, one level down, so an
// entry added, removed or renamed, and a file in it written, are all a change. Watching again with
// the same id replaces the paths, so the watch follows the folders as they open and close. The
// changes are gathered for DEBOUNCE_MS (a checkout or a build touches many folders at once) and the
// Explorer lists the changed folders again. When the server refuses `.` (an older Papote), the
// watch goes on without the workspace folder; when it refuses the watch, the tree has none, and the
// Refresh button stays the way to list it again. At a worktree the Explorer prefixes the paths
// (root.ts) and `reset`s the watch when the root changes.

import { WATCH_MAX_PATHS } from "@papote/plugin/view";

/** How long changes are gathered before the folders are listed again, in milliseconds. */
export const DEBOUNCE_MS = 300;

/** The workspace folder as a watched path: the plugin's first granted folder itself. */
export const ROOT = ".";

/** `path` without the `/` or `\` that end it. */
function withoutTrailingSlashes(path: string): string {
  let end = path.length;
  while (end > 0 && (path[end - 1] === "/" || path[end - 1] === "\\")) end--;
  return path.slice(0, end);
}

export interface TreeWatchHooks {
  /** Watches `paths` under one id, replacing what it watched; rejects when the server refuses. */
  watch(paths: string[], onChange: (changed: string[]) => void): Promise<unknown>;
  /** These folders (`""`: the workspace folder) changed on disk: list them again. */
  changed(dirs: string[]): void;
  schedule(fn: () => void, ms: number): unknown;
  cancel(handle: unknown): void;
}

export class TreeWatch {
  /** The open folders other than the workspace folder, most recently opened first. */
  private recent: string[] = [];
  /** The paths last asked for, as one key; a refused ask forgets it. */
  private sent: string | null = null;
  /** The server refused `.`: the workspace folder is left out. */
  private noRoot = false;
  /** The server refused the watch itself: no watch, the Refresh button only. */
  private off = false;
  /** Rises with each ask, so a late refusal of an older one changes nothing. */
  private asks = 0;
  private readonly pending = new Set<string>();
  private timer: unknown = null;
  private readonly hooks: TreeWatchHooks;

  constructor(hooks: TreeWatchHooks) {
    this.hooks = hooks;
  }

  /** The paths watched now, or asked for last. */
  paths(): string[] {
    return [...(this.noRoot ? [] : [ROOT]), ...this.recent].slice(0, WATCH_MAX_PATHS);
  }

  /** Whether the server refused the watch, so the tree has none. */
  get refused(): boolean {
    return this.off;
  }

  /** The folders open now (`""` may be among them, and is always watched): the watch follows them. */
  update(open: readonly string[]): void {
    if (this.off) return;
    const now = new Set(open);
    this.recent = this.recent.filter((d) => now.has(d));
    for (const d of open) if (d !== "" && !this.recent.includes(d)) this.recent.unshift(d);
    this.ask();
  }

  private ask(): void {
    const paths = this.paths();
    const key = paths.join("\n");
    if (key === this.sent || paths.length === 0) return;
    this.sent = key;
    const mine = ++this.asks;
    this.hooks.watch(paths, (changed) => { this.noticed(changed); }).catch(() => {
      if (mine !== this.asks) return;
      this.sent = null;
      if (!this.noRoot && paths.includes(ROOT)) {
        this.noRoot = true;
        this.ask();
      } else this.off = true;
    });
  }

  /** The server told `changed`: gathered, then told the Explorer once. */
  private noticed(changed: readonly string[]): void {
    for (const p of changed) {
      const dir = withoutTrailingSlashes(p);
      this.pending.add(dir === ROOT || dir === "" ? "" : dir.replaceAll("\\", "/"));
    }
    if (this.pending.size === 0 || this.timer !== null) return;
    this.timer = this.hooks.schedule(() => {
      this.timer = null;
      const dirs = [...this.pending];
      this.pending.clear();
      this.hooks.changed(dirs);
    }, DEBOUNCE_MS);
  }

  /**
   * The tab shows another root: the same folder names are other folders now, so the next
   * `update` asks again; changes gathered and a late refusal of the old root's watch are dropped.
   */
  reset(): void {
    this.stop();
    this.recent = [];
    this.sent = null;
    this.asks += 1;
  }

  /** Drops the changes gathered and not yet told (the view is going). */
  stop(): void {
    if (this.timer !== null) this.hooks.cancel(this.timer);
    this.timer = null;
    this.pending.clear();
  }
}
