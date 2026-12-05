// Files' `autoSave` setting, the view's side (wiki: Files plugin › Settings): the file shown is
// saved by itself, through the same path as Ctrl S (`save.run`: the widget calls `editor.save`,
// which runs the save chain and refuses a file changed on disk since the buffer's base).
//
// - `off` (the default): only Ctrl S and Save save.
// - `afterDelay`: `autoSaveDelayMs` after the editor's last `change` of a dirty buffer.
// - `onFocusChange`: when focus leaves the editor (the body's `blur`: another part of the tab,
//   another tab of Papote, another window).
//
// The pane decides whether a save may run now (`save`): the file still shown in its editor,
// dirty, editable, not in a clash with the disk (a save would only be refused again), no save
// running. A delayed save that finds one running waits another delay; a refused one is not tried
// again until the next change. The options come with the live ones (`editor.options`, the
// notice `options`).

/** The values of `autoSave`, as plugin.json's `oneOf` lists them. */
export const AUTO_SAVE_MODES = ["off", "afterDelay", "onFocusChange"] as const;
export type AutoSaveMode = (typeof AUTO_SAVE_MODES)[number];

export interface AutoSaveOptions {
  autoSave: AutoSaveMode;
  autoSaveDelayMs: number;
}

/** The manifest's defaults, held until the backend's options come. */
export const AUTO_SAVE_DEFAULTS: AutoSaveOptions = { autoSave: "off", autoSaveDelayMs: 1000 };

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
  private options: AutoSaveOptions = { ...AUTO_SAVE_DEFAULTS };
  private timer: unknown = null;
  private readonly hooks: AutoSaveHooks;

  constructor(hooks: AutoSaveHooks) {
    this.hooks = hooks;
  }

  get mode(): AutoSaveMode {
    return this.options.autoSave;
  }

  /** New options (`editor.options`, or the notice `options`); a malformed answer keeps the held ones. */
  setOptions(value: unknown): void {
    const next = autoSaveOf(value);
    if (next === null) return;
    this.options = next;
    if (next.autoSave !== "afterDelay") this.stop();
  }

  /** The editor of `path` changed its text. */
  changed(path: string): void {
    if (this.options.autoSave !== "afterDelay") return;
    this.later(path);
  }

  /** Focus left the editor of `path`. */
  blurred(path: string): void {
    if (this.options.autoSave === "onFocusChange") this.hooks.save(path);
  }

  /** The file shown goes (another file, Rendered, none): a delayed save of it is dropped. */
  stop(): void {
    if (this.timer !== null) this.hooks.cancel(this.timer);
    this.timer = null;
  }

  private later(path: string): void {
    this.stop();
    this.timer = this.hooks.schedule(() => {
      this.timer = null;
      if (this.options.autoSave === "afterDelay" && this.hooks.save(path) === "busy") this.later(path);
    }, this.options.autoSaveDelayMs);
  }
}
