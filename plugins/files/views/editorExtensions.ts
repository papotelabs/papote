// The editor's extension points, the view's side (wiki: Code editor widget, "As built: stage E4"):
// the slots Files offers the widget (`extensions`), the live text's options from Files' settings
// (`liveDebounceMs`, `liveMaxKB`, and the editor option `inlayHints`, which the pane asks with `editor.options` and gets again as
// the notice `options` when they change), `extend.refresh` when the backend says the contributors changed,
// and the editor's errors that are not a save's, noted quietly: once per file, never per keystroke.

import { command, send, setProp, toast, viewState, type ElementNode } from "@papote/plugin/view";
import type { EditorOptions } from "@papote/plugin";
import type { Strings } from "./strings.ts";
import { EDITOR_SLOTS } from "../shared/ids.ts";

/** The slots the widget asks Files' backend about (`editor.extend`, `editor.live`): all Files offers. */
export const EDITOR_EXTENSIONS: string[] = [...EDITOR_SLOTS];

/** The widget's live options, as `editor.options` answers them. */
export type LiveOptions = Required<Pick<EditorOptions, "liveDebounceMs" | "liveMaxKB">> & Pick<EditorOptions, "inlayHints">;

const whole = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

export function isLiveOptions(v: unknown): v is LiveOptions {
  const o = v as Partial<LiveOptions> | null;
  return typeof o === "object" && o !== null && whole(o.liveDebounceMs) && whole(o.liveMaxKB) && (o.inlayHints === undefined || typeof o.inlayHints === "boolean");
}

/** What the extensions need from the pane. */
export interface ExtensionHooks {
  /** The editor node shown, if any. */
  editor(): ElementNode<"ui-code-editor"> | null;
  strings(): Strings;
  /** The wrap choice changed (the person's, or the one remembered read): the header shows it. */
  wrapChanged(): void;
}

/** The `viewState` key of the Wrap lines choice (display only, for every file). */
export const WRAP_KEY = "editor.wrap";

export class EditorExtensions {
  private options: LiveOptions | null = null;
  private wrap = false;
  /** Rises with each choice made, so the remembered one, read late, never overrides the person's. */
  private choices = 0;
  /** Files whose editor problem was already shown this session. */
  private readonly noted = new Set<string>();
  private readonly hooks: ExtensionHooks;

  constructor(hooks: ExtensionHooks) {
    this.hooks = hooks;
  }

  /** Soft line wrapping is on. */
  get wrapped(): boolean {
    return this.wrap;
  }

  /** The editor's options: the live ones and `wrap` (left out while off); null when there are none. */
  private merged(): EditorOptions | null {
    if (!this.options && !this.wrap) return null;
    return { ...this.options, ...(this.wrap ? { wrap: true } : {}) };
  }

  /** The props an editor node is made with. */
  props(): { extensions: string[]; options?: EditorOptions } {
    const options = this.merged();
    return options ? { extensions: EDITOR_EXTENSIONS, options } : { extensions: EDITOR_EXTENSIONS };
  }

  /** Reads the remembered Wrap lines choice (once, at the start); a choice made meanwhile wins. */
  async restoreWrap(): Promise<void> {
    const before = this.choices;
    try {
      const kept = await viewState.get(WRAP_KEY);
      if (typeof kept === "boolean" && before === this.choices) this.applyWrap(kept);
    } catch (e) {
      // Without a store the choice lives as long as the view.
      console.warn("files: the wrap choice was not read", e);
    }
  }

  /** The person turns wrapping on or off: the editor shown follows, the choice is remembered. */
  setWrap(on: boolean): void {
    this.choices++;
    viewState.set(WRAP_KEY, on).catch((e: unknown) => { console.warn("files: the wrap choice was not kept", e); });
    this.applyWrap(on);
  }

  /** Flips wrapping. */
  toggleWrap(): void {
    this.setWrap(!this.wrap);
  }

  private applyWrap(on: boolean): void {
    if (on === this.wrap) return;
    this.wrap = on;
    this.push();
    this.hooks.wrapChanged();
  }

  /** Sends the editor shown its options. */
  private push(): void {
    const editor = this.hooks.editor();
    const options = this.merged();
    if (editor && options) send(setProp(editor, "options", options));
    // Wrap turned off with no live options: the editor's options are emptied.
    else if (editor) send(setProp(editor, "options", {}));
  }

  /** New options (`editor.options`, or the notice `options`): the editor shown takes them. */
  setOptions(value: unknown): void {
    if (!isLiveOptions(value)) return;
    this.options = { liveDebounceMs: value.liveDebounceMs, liveMaxKB: value.liveMaxKB, ...(value.inlayHints === undefined ? {} : { inlayHints: value.inlayHints }) };
    this.push();
  }

  /** The plugins filling the slots changed: the editor shown asks every slot again. */
  refresh(): void {
    const editor = this.hooks.editor();
    if (editor) command(editor, "extend.refresh", {});
  }

  /**
   * An error of the editor that is not a save's (a contributor's slot, a live call): logged, and
   * said once per file in a quiet toast. The widget itself tells each failing handler once.
   */
  problem(path: string, name: string, code: string, message: string): void {
    console.warn(`files: the editor of ${path}: ${code}: ${message}`);
    if (this.noted.has(path)) return;
    this.noted.add(path);
    toast(this.hooks.strings().t("editorProblem", { name, reason: message }), { id: "files-editor-problem" });
  }
}
