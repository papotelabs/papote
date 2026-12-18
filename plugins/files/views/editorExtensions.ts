// The editor's extension points, the view's side (wiki: Code editor widget, "As built: stage E4"):
// the slots Files offers the widget (`extensions`), the live text's options from Files' settings
// (`liveDebounceMs`, `liveMaxKB`, and the editor option `inlayHints`, which the pane asks with `editor.options` and gets again as
// the notice `options` when they change), `extend.refresh` when the backend says the contributors changed,
// and the editor's errors that are not a save's, noted quietly: once per file, never per keystroke.

import { command, send, setProp, toast, type ElementNode } from "@papote/plugin/view";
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
}

export class EditorExtensions {
  private options: LiveOptions | null = null;
  /** Files whose editor problem was already shown this session. */
  private readonly noted = new Set<string>();
  private readonly hooks: ExtensionHooks;

  constructor(hooks: ExtensionHooks) {
    this.hooks = hooks;
  }

  /** The props an editor node is made with. */
  props(): { extensions: string[]; options?: EditorOptions } {
    return this.options ? { extensions: EDITOR_EXTENSIONS, options: { ...this.options } } : { extensions: EDITOR_EXTENSIONS };
  }

  /** New options (`editor.options`, or the notice `options`): the editor shown takes them. */
  setOptions(value: unknown): void {
    if (!isLiveOptions(value)) return;
    this.options = { liveDebounceMs: value.liveDebounceMs, liveMaxKB: value.liveMaxKB, ...(value.inlayHints === undefined ? {} : { inlayHints: value.inlayHints }) };
    const editor = this.hooks.editor();
    if (editor) send(setProp(editor, "options", { ...this.options }));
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
