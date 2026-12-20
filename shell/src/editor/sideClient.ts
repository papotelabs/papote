// The extension points of a diff side that shows the working-tree file (wiki: Diff widget): the
// same asking as extensionClient.ts's, for a CodeMirror view that is no document of the store. The
// text is the file's saved text, so the answers are asked about the file as Files' `editor.extend`
// reads it now (`editor.version` first), never about unsaved text. The marks go into the side's own
// state (extensionField.ts) as a document's do. The calls go to Files' backend, which relays the
// contributors of its `files.editor.*` slots: the diff's own plugin (Git) cannot, since only a
// slot's owner reaches its contributors (`slot.call`).

import type { EditorView } from "@codemirror/view";
import { EDITOR_PUSHED_SLOTS, type CodeActionKind, type EditorExtendParams, type EditorSlotName, type FormatOptions } from "@papote/plugin";
import { isRecord } from "../api/patch";
import { dropMarks, extensionField, setMarks } from "./extensionField";
import { rangeArg, type AskExtra, type PlaceClient } from "./extensionClient";
import { actionsOf, renameEditsOf, renamePlaceOf, type CodeAction, type RenameEdits, type RenamePlace } from "./refactorItems";
import { completionsOf, signaturesOf, type CompletionList, type SignatureHelp } from "./assistItems";
import { contributorOf, definitionsOf, formatOf, highlightsOf, hoversOf, marksOf, referencesOf, resultsOf, slotNameOf, type Definition, type FormatAnswer, type HighlightMark, type HoverSection, type PlaceSlot, type Reference } from "./extensionItems";
import { lineColOf } from "./reveal";
import { errorOf } from "./session";

/** Calls a handler of Files' backend (`editor.version`, `editor.extend`). */
export type FilesCall = (handler: string, params: Record<string, unknown>) => Promise<unknown>;

export interface SideClientSetup {
  /** The file's path in the workspace, as Files names it. */
  path: string;
  /** The node's `extensions`, full slot ids. */
  slots: readonly string[];
  call: FilesCall;
  /** Tells the diff's view a failure (`error`), once per handler. */
  onError: (error: { code: string; message: string }) => void;
}

/** A diff side's client: `attach` it to the side's view once made; `destroy` when the diff goes. */
export class SideClient implements PlaceClient {
  private readonly slots = new Map<EditorSlotName, string>();
  private view: EditorView | null = null;
  private gone = false;
  private asks = 0;
  private readonly asked = new Map<EditorSlotName, number>();
  private readonly failed = new Set<string>();

  constructor(private readonly setup: SideClientSetup) {
    for (const id of setup.slots) {
      const name = slotNameOf(id);
      if (name && !this.slots.has(name)) this.slots.set(name, id);
    }
  }

  get path(): string {
    return this.setup.path;
  }

  slotId(name: EditorSlotName): string | null {
    return this.slots.get(name) ?? null;
  }

  /** The side's view: its marks are asked for and put in its state. */
  attach(view: EditorView): void {
    this.view = view;
    void this.refresh();
  }

  destroy(): void {
    this.gone = true;
    this.view = null;
  }

  /** `.extend` for each pushed slot the node asked for; a slot that answers nothing now loses its marks. */
  async refresh(): Promise<void> {
    const version = await this.version();
    if (version === null) return;
    const names = EDITOR_PUSHED_SLOTS.filter((n) => this.slots.has(n));
    await Promise.all(names.map((n) => this.extend(n, version)));
  }

  private async extend(name: EditorSlotName, version: string): Promise<void> {
    const slot = this.slots.get(name);
    const view = this.view;
    if (!slot || !view) return;
    const ask = ++this.asks;
    this.asked.set(name, ask);
    const params: EditorExtendParams = { path: this.path, version, rev: 0, slot, dirty: false };
    const answer = await this.call("editor.extend", { ...params });
    const now = this.view;
    if (answer === undefined || this.gone || !now || this.asked.get(name) !== ask || now.state.field(extensionField, false) === undefined) return;
    const read = resultsOf(answer);
    if (!read) {
      this.bad("editor.extend");
      return;
    }
    const frame = { doc: now.state.doc, toBuffer: null };
    const keep = new Set<string>();
    const effects = read.results.flatMap((r) => {
      const by = contributorOf(r, false);
      if (by?.slot !== name) return [];
      keep.add(by.key);
      return [setMarks.of(marksOf(by, (r as { items?: unknown }).items, frame))];
    });
    const had = Array.from(now.state.field(extensionField).byKey.values()).filter((m) => m.by.slot === name && !keep.has(m.by.key)).map((m) => m.by.key);
    if (effects.length || had.length) now.dispatch({ effects: [...effects, ...(had.length ? [dropMarks.of(had)] : [])] });
  }

  /** The file's version now, or null when it is gone or the answer is no version. */
  private async version(): Promise<string | null> {
    const answer = await this.call("editor.version", { path: this.path });
    return isRecord(answer) && typeof answer.version === "string" ? answer.version : null;
  }

  async hover(pos: number): Promise<HoverSection[]> {
    const results = await this.atPlace("hover", pos);
    const view = this.view;
    return results && view ? hoversOf(results, { doc: view.state.doc, toBuffer: null }) : [];
  }

  async places(name: PlaceSlot, pos: number): Promise<Definition[]> {
    const results = await this.atPlace(name, pos);
    return results ? definitionsOf(results, name) : [];
  }

  async references(pos: number): Promise<Reference[] | null> {
    const results = await this.atPlace("references", pos);
    return results ? referencesOf(results) : null;
  }

  /** The `completion` slot at `pos`; null when it could not be asked, the text moved, or the side is read-only. */
  async completion(pos: number, trigger?: string): Promise<CompletionList | null> {
    const view = this.view;
    if (view?.state.readOnly !== false) return null;
    // `atPlace` answers only while the view and its text are the ones asked about.
    const results = await this.atPlace("completion", pos, trigger === undefined ? {} : { trigger });
    return results ? completionsOf(results, { doc: view.state.doc, toBuffer: null }) : null;
  }

  /** The `rename` slot at `pos` without a name; null when it could not be asked, the text moved, or the side is read-only. */
  async prepareRename(pos: number): Promise<{ place: RenamePlace | null } | null> {
    const view = this.view;
    if (view?.state.readOnly !== false) return null;
    const results = await this.atPlace("rename", pos);
    return results ? { place: renamePlaceOf(results, { doc: view.state.doc, toBuffer: null }) } : null;
  }

  /** The `rename` slot at `pos` with `newName`. */
  async rename(pos: number, newName: string): Promise<{ edits: RenameEdits | null } | null> {
    if (this.view?.state.readOnly !== false) return null;
    const results = await this.atPlace("rename", pos, { newName });
    return results ? { edits: renameEditsOf(results) } : null;
  }

  /** The `actions` slot for `range`. */
  async actions(range: { from: number; to: number }, only?: CodeActionKind): Promise<CodeAction[] | null> {
    const view = this.view;
    if (view?.state.readOnly !== false) return null;
    const results = await this.atPlace("actions", range.from, { range: rangeArg(view.state, range), ...(only === undefined ? {} : { only }) });
    return results ? actionsOf(results, only) : null;
  }

  /** The `highlights` slot at `pos`; null when it could not be asked or the text moved. */
  async highlights(pos: number): Promise<HighlightMark[] | null> {
    const view = this.view;
    const results = await this.atPlace("highlights", pos);
    return results && view ? highlightsOf(results, { doc: view.state.doc, toBuffer: null }) : null;
  }

  /** The `format` slot for `range` (or the whole text); null when it could not be asked, the text moved, or the side is read-only. */
  async format(range: { from: number; to: number } | null, options: FormatOptions): Promise<FormatAnswer | null> {
    const view = this.view;
    if (view?.state.readOnly !== false) return null;
    const results = await this.atPlace("format", range?.from ?? 0, { options, ...(range ? { range: rangeArg(view.state, range) } : {}) });
    return results ? formatOf(results, { doc: view.state.doc, toBuffer: null }) : null;
  }

  /** The `signature` slot at `pos`; null when it could not be asked, the text moved, or the side is read-only. */
  async signature(pos: number): Promise<{ help: SignatureHelp | null } | null> {
    if (this.view?.state.readOnly !== false) return null;
    const results = await this.atPlace("signature", pos);
    return results ? { help: signaturesOf(results) } : null;
  }

  private async atPlace(name: EditorSlotName, pos: number, extra: AskExtra = {}): Promise<unknown[] | null> {
    const slot = this.slots.get(name);
    const view = this.view;
    if (!slot || !view) return null;
    const version = await this.version();
    if (version === null) return null;
    const state = view.state;
    const params: EditorExtendParams = { path: this.path, version, rev: 0, slot, dirty: false, position: lineColOf(state, Math.min(pos, state.doc.length)), ...extra };
    const answer = await this.call("editor.extend", { ...params });
    if (answer === undefined || this.gone || this.view !== view || view.state.doc !== state.doc) return null;
    const read = resultsOf(answer);
    if (!read) {
      this.bad("editor.extend");
      return null;
    }
    return read.results;
  }

  /** Calls Files' backend; a failure is told once per handler, and answers undefined. */
  private async call(handler: string, params: Record<string, unknown>): Promise<unknown> {
    try {
      const answer = await this.setup.call(handler, params);
      this.failed.delete(handler);
      return answer;
    } catch (error) {
      if (!this.failed.has(handler)) {
        this.failed.add(handler);
        this.setup.onError(errorOf(error));
      }
      return undefined;
    }
  }

  private bad(handler: string): void {
    if (this.failed.has(handler)) return;
    this.failed.add(handler);
    this.setup.onError({ code: "bad-answer", message: `${handler} answered something that is not { results }.` });
  }
}
