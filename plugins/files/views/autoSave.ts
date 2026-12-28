// Files' `autoSave` setting, the view's side (wiki: Files plugin › Settings): the file shown is
// saved by itself, through the same path as Ctrl S (`save.run`: the widget calls `editor.save`,
// which runs the save chain and refuses a file changed on disk since the buffer's base).
//
// - `afterDelay` (the default): `autoSaveDelayMs` after the editor's last `change` of a dirty
//   buffer. A delayed save that still waits is carried out at once (`flush`) when the file goes
//   (another file, Rendered, its tab closing: paneSave.ts waits for it) or focus leaves the editor.
// - `onFocusChange`: when focus leaves the editor (the body's `blur`: another part of the tab,
//   another tab of Papote, another window). When a save runs then, the edits typed since it
//   started wait as a delayed save does: saved a delay later, or at once when the file goes.
// - `off`: only Ctrl S and Save save.
//
// The pane decides whether a save may run now (`save`): the file still shown in its editor,
// dirty, editable, not in a clash with the disk (a save would only be refused again), no save
// running. A save that finds one running waits another delay; a refused one is not tried
// again until the next change. The options come with the live ones (`editor.options`, the
// notice `options`); until they do nothing is saved by itself, so a person who chose `off` never
// sees a save made on the default.

/** The values of `autoSave`, as plugin.json's `oneOf` lists them. */
export const AUTO_SAVE_MODES = ["off", "afterDelay", "onFocusChange"] as const;
export type AutoSaveMode = (typeof AUTO_SAVE_MODES)[number];

export interface AutoSaveOptions {
  autoSave: AutoSaveMode;
  autoSaveDelayMs: number;
}

/** The manifest's defaults (test/autoSave.test.ts holds them to plugin.json). */
export const AUTO_SAVE_DEFAULTS: AutoSaveOptions = { autoSave: "afterDelay", autoSaveDelayMs: 1000 };

/** The auto save options of an `editor.options` answer, or null when it holds none well formed. */
export function autoSaveOf(value: unknown): AutoSaveOptions | null {
  const o = value as Partial<Record<keyof AutoSaveOptions, unknown>> | null;
  if (typeof o !== "object" || o === null) return null;
  const mode = AUTO_SAVE_MODES.find((m) => m === o.autoSave);
  const delay = o.autoSaveDelayMs;
  if (mode === undefined || typeof delay !== "number" || !Number.isInteger(delay) || delay < 0) return null;
  return { autoSave: mode, autoSaveDelayMs: delay };
}

/** Why the pane did not save: nothing to save or not allowed now, or a save already running. */
export type SaveAttempt = "started" | "skipped" | "busy";

export interface AutoSaveHooks {
  /** Saves `path` if it may be saved now (see the head of this file). */
  save(path: string): SaveAttempt;
  schedule(fn: () => void, ms: number): unknown;
  cancel(handle: unknown): void;
}

export class AutoSave {
  /** Off until the backend says what the person's settings hold (the head of this file). */
  private options: AutoSaveOptions = { ...AUTO_SAVE_DEFAULTS, autoSave: "off" };
  private timer: unknown = null;
  /** The file whose delayed save waits; null when none does. */
  private waiting: string | null = null;
  private readonly hooks: AutoSaveHooks;

  constructor(hooks: AutoSaveHooks) {
    this.hooks = hooks;
  }

  get mode(): AutoSaveMode {
    return this.options.autoSave;
  }

  /** Whether a save waits for its delay: a delayed one, or one that found a save running. */
  get pending(): boolean {
    return this.waiting !== null;
  }

  /**
   * New options (`editor.options`, or the notice `options`); a malformed answer keeps the held
   * ones. The save that waits is dropped when the mode is no longer the one it waits under, but
   * goes on as a delayed save when that is the new mode.
   */
  setOptions(value: unknown): void {
    const next = autoSaveOf(value);
    if (next === null) return;
    const before = this.options.autoSave;
    this.options = next;
    if (next.autoSave !== "afterDelay" && next.autoSave !== before) this.stop();
  }

  /** The editor of `path` changed its text, or showed a buffer this view did not know unsaved. */
  changed(path: string): void {
    if (this.options.autoSave !== "afterDelay") return;
    this.later(path);
  }

  /**
   * Focus left the editor of `path`: saved now on focus change, as is a delayed save that waits.
   * On focus change, a save running then leaves the edits typed since it started to wait a delay.
   */
  blurred(path: string): void {
    if (this.options.autoSave !== "onFocusChange") return void this.flush();
    this.stop();
    this.run(path);
  }

  /**
   * Carries out now the save that waits, rather than drop it: how it went, null when none
   * waited. One that finds a save running waits another delay, as when its own delay is up.
   */
  flush(): SaveAttempt | null {
    const path = this.waiting;
    if (path === null) return null;
    this.stop();
    return this.run(path);
  }

  /** The save that waits is dropped: its file is gone, flushed first, or the mode changed. */
  stop(): void {
    if (this.timer !== null) this.hooks.cancel(this.timer);
    this.timer = null;
    this.waiting = null;
  }

  private run(path: string): SaveAttempt {
    const attempt = this.hooks.save(path);
    if (attempt === "busy") this.later(path);
    return attempt;
  }

  private later(path: string): void {
    this.stop();
    this.waiting = path;
    this.timer = this.hooks.schedule(() => {
      this.timer = null;
      this.waiting = null;
      if (this.options.autoSave !== "off") this.run(path);
    }, this.options.autoSaveDelayMs);
  }
}
