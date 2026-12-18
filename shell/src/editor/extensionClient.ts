// Asking the extension points (wiki: Code editor widget, "Extension points" and "Live text for
// contributors", decision 30). The widget never calls a contributor: it calls the placing plugin's
// `<source>.extend` (the saved text: on open, when the base moves, on `extend.refresh`; hover and
// definition at a place) and `<source>.live` (the unsaved text, after a pause in typing, the
// changes since the rev last sent). The plugin's backend calls its slot's contributors through
// the core's `slot.call` and relays their items. One per document, outliving the node.
//
// Stale answers are dropped: a live result is drawn only if its `rev` is the buffer's now; an
// `.extend` result only if the base is still the version asked, then mapped through the edits
// made since. The marks already drawn stay, mapped through the edits, until a newer answer.

import type { ChangeSet, EditorState, Transaction } from "@codemirror/state";
import { EDITOR_PLACED_SLOTS, EDITOR_PUSHED_SLOTS, type CodeActionKind, type EditorExtendParams, type EditorLiveParams, type EditorSlotName, type FormatOptions } from "@papote/plugin";
import { changesOf, pageLoad, type EditorDocument } from "./document";
import { dropMarks, extensionField, setMarks } from "./extensionField";
import { completionsOf, signaturesOf, type CompletionList, type SignatureHelp } from "./assistItems";
import { actionsOf, renameEditsOf, renamePlaceOf, type CodeAction, type RenameEdits, type RenamePlace } from "./refactorItems";
import { contributorOf, definitionsOf, formatOf, highlightsOf, hoversOf, marksOf, referencesOf, resultsOf, revOf, slotNameOf, type Definition, type FormatAnswer, type Frame, type HighlightMark, type HoverSection, type PlaceSlot, type Reference } from "./extensionItems";
import { lineColOf } from "./reveal";
import { errorOf } from "./session";

/** Wiki: `liveDebounceMs`, 300 ms; `liveMaxKB`, 1 MB. */
export const LIVE_DEBOUNCE_MS = 300;
export const LIVE_MAX_KB = 1024;

export interface ExtensionConfig {
  /** The node's `extensions`, full slot ids. */
  slots: readonly string[];
  debounceMs: number;
  maxKB: number;
  /** The node's `readOnly`: a read-only buffer sends nothing live. */
  readOnly: boolean;
}

const PUSHED: readonly EditorSlotName[] = EDITOR_PUSHED_SLOTS;

/**
 * What the drawn IDE layer (extensionView.tsx) asks: the slots the node offers, and the
 * contributors' answers at a text position. A document's {@link ExtensionClient} and a diff side's
 * (sideClient.ts) both are one.
 */
export interface PlaceClient {
  /** The path the events name. */
  readonly path: string;
  /** The id of slot `name`, when the node asked for it. */
  slotId(name: EditorSlotName): string | null;
  hover(pos: number): Promise<HoverSection[]>;
  places(name: PlaceSlot, pos: number): Promise<Definition[]>;
  /** Null when it could not be asked (the text moved, a failure). */
  references(pos: number): Promise<Reference[] | null>;
  /**
   * The `completion` slot at `pos` (`trigger`: the character typed that opened it). Null when it
   * could not be asked or the text moved meanwhile (a stale answer is dropped), and for a
   * read-only text.
   */
  completion(pos: number, trigger?: string): Promise<CompletionList | null>;
  /** The `signature` slot at `pos`: null when it could not be asked or the text moved; `help` null when no contributor has a signature there. */
  signature(pos: number): Promise<{ help: SignatureHelp | null } | null>;
  /**
   * The `rename` slot without a name (prepare): the symbol at `pos`, `place` null when nothing can
   * be renamed there. Null when it could not be asked, the text moved, or the text is read-only.
   */
  prepareRename(pos: number): Promise<{ place: RenamePlace | null } | null>;
  /** The `rename` slot with `newName`: the edits, `edits` null when no contributor had any. Null as above. */
  rename(pos: number, newName: string): Promise<{ edits: RenameEdits | null } | null>;
  /** The `actions` slot for the range (`only`: one kind), in the order they are offered; null as above. */
  actions(range: { from: number; to: number }, only?: CodeActionKind): Promise<CodeAction[] | null>;
  /** The `highlights` slot at `pos`: the symbol's occurrences; null when it could not be asked or the text moved. */
  highlights(pos: number): Promise<HighlightMark[] | null>;
  /**
   * The `format` slot for `range` (null: the whole text) with how the file is indented: the edits
   * and who answered. Null when it could not be asked, the text moved meanwhile, or the text is read-only.
   */
  format(range: { from: number; to: number } | null, options: FormatOptions): Promise<FormatAnswer | null>;
}

/** What a place's ask adds to the slot's `position`. */
export type AskExtra = Partial<Pick<EditorExtendParams, "trigger" | "newName" | "range" | "only" | "options">>;

/** The `range` argument of an `actions` ask, from offsets of `state`. */
export function rangeArg(state: EditorState, range: { from: number; to: number }): NonNullable<EditorExtendParams["range"]> {
  return { from: lineColOf(state, Math.min(range.from, state.doc.length)), to: lineColOf(state, Math.min(range.to, state.doc.length)) };
}

export class ExtensionClient implements PlaceClient {
  private slots = new Map<EditorSlotName, string>();
  private debounceMs = LIVE_DEBOUNCE_MS;
  private maxChars = LIVE_MAX_KB * 1024;
  private readOnly = false;
  /** The edits since the text last sent live, and that text's rev and generation; null rev: send it whole. */
  private pending: ChangeSet | null = null;
  private sentRev: number | null = null;
  private sentGeneration = -1;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private inFlight: Promise<void> | null = null;
  private again = false;
  /** Handlers that failed, told once each until they answer again. */
  private readonly failed = new Set<string>();
  /** The newest `.extend` of each slot: an older answer is dropped. */
  private readonly asked = new Map<EditorSlotName, number>();
  private asks = 0;

  constructor(private readonly doc: EditorDocument) {
    doc.observers.add((tr) => { this.track(tr); });
    doc.baseObservers.add(() => { void this.refresh(); });
  }

  /** The node's props: a new set of slots asks them at once. */
  configure(config: ExtensionConfig): void {
    const slots = new Map<EditorSlotName, string>();
    for (const id of config.slots) {
      const name = slotNameOf(id);
      if (name && !slots.has(name)) slots.set(name, id);
    }
    const changed = [...slots].join() !== [...this.slots].join();
    this.slots = slots;
    this.debounceMs = Math.max(0, Math.min(config.debounceMs, 10_000));
    this.maxChars = Math.max(0, config.maxKB) * 1024;
    this.readOnly = config.readOnly;
    if (!this.liveSlots().length) this.forget();
    if (changed) void this.refresh();
  }

  /** The document's path, as the events name it. */
  get path(): string {
    return this.doc.path;
  }

  /** The id of slot `name`, when the node asked for it. */
  slotId(name: EditorSlotName): string | null {
    return this.slots.get(name) ?? null;
  }

  private get usable(): boolean {
    return this.doc.info.phase.kind === "ready" && this.doc.info.mode === "buffer" && this.doc.state?.field(extensionField, false) !== undefined;
  }

  private liveSlots(): string[] {
    return PUSHED.flatMap((n) => { const id = this.slots.get(n); return id ? [id] : []; });
  }

  /** `.extend` for the pushed slots (`only`: full ids among them), and live from scratch. */
  async refresh(only?: readonly string[]): Promise<void> {
    if (!this.usable) return;
    this.failed.clear();
    const asking = PUSHED.filter((n) => { const id = this.slots.get(n); return id !== undefined && (!only || only.includes(id)); });
    // A slot the node no longer asks for loses its marks.
    const dropped = this.keys((name) => !this.slots.has(name));
    if (dropped.length) this.doc.apply({ effects: dropMarks.of(dropped) });
    await Promise.all(asking.map((n) => this.extend(n)));
  }

  /** The keys of the contributors in the state whose slot passes `test`. */
  private keys(test: (name: EditorSlotName, live: boolean) => boolean): string[] {
    const value = this.doc.state?.field(extensionField, false);
    return value ? Array.from(value.byKey.values()).filter((m) => test(m.by.slot, m.by.live)).map((m) => m.by.key) : [];
  }

  private async extend(name: EditorSlotName): Promise<void> {
    const doc = this.doc;
    const slot = this.slots.get(name);
    const version = doc.base;
    if (!slot || version === null) return;
    const ask = ++this.asks;
    this.asked.set(name, ask);
    const generation = doc.generation;
    const params: EditorExtendParams = { path: doc.path, version, rev: doc.rev, slot, dirty: doc.info.dirty };
    const answer = await this.call(`${doc.source}.extend`, params);
    if (answer === undefined || this.asked.get(name) !== ask || doc.base !== version || doc.generation !== generation || !this.usable) return;
    const read = resultsOf(answer);
    if (!read) {
      this.bad(`${doc.source}.extend`);
      return;
    }
    const frame: Frame = { doc: doc.baseText, toBuffer: doc.mine };
    const dirty = doc.info.dirty;
    const keep = new Set<string>();
    const effects = read.results.flatMap((r) => {
      const by = contributorOf(r, false);
      if (by?.slot !== name) return [];
      keep.add(by.key);
      // The unsaved text's answer stands over the saved text's while the buffer differs.
      if (dirty && this.keys((_n, live) => live).includes(by.key)) return [];
      return [setMarks.of(marksOf(by, (r as { items?: unknown }).items, frame))];
    });
    const gone = this.keys((n, live) => n === name && !(live && dirty)).filter((k) => !keep.has(k));
    doc.apply({ effects: [...effects, ...(gone.length ? [dropMarks.of(gone)] : [])] });
  }

  /** Every transaction of the document: the edits are kept for the next live call. */
  private track(tr: Transaction): void {
    if (!tr.docChanged || tr.annotation(pageLoad) === true || !this.liveSlots().length) return;
    // A text loaded anew since: what was kept no longer fits it, so the next call sends it whole.
    if (this.pending && this.pending.newLength !== tr.changes.length) this.forget();
    this.pending = this.pending ? this.pending.compose(tr.changes) : tr.changes;
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = setTimeout(() => { this.timer = null; void this.sendLive(); }, this.debounceMs);
  }

  /** Live text is sent from scratch next time. */
  private forget(): void {
    this.pending = null;
    this.sentRev = null;
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }

  /** Sends what was typed since the last live call (or the whole text); one at a time, the next merged. */
  async sendLive(): Promise<void> {
    if (this.inFlight) {
      this.again = true;
      return this.inFlight;
    }
    const doc = this.doc;
    const state = doc.state;
    const slots = this.liveSlots();
    const base = doc.base;
    if (!state || base === null || !slots.length || !this.usable || this.readOnly || doc.info.readOnly || this.failed.has(`${doc.source}.live`)) return;
    if (state.doc.length > this.maxChars) {
      this.forget();
      return;
    }
    const pending = this.pending;
    const since = this.sentGeneration === doc.generation ? this.sentRev : null;
    if (since !== null && pending === null) return; // Nothing typed since the last call.
    const whole = since === null || pending === null;
    const rev = doc.rev;
    const params: EditorLiveParams = whole
      ? { path: doc.path, base, rev, slots, text: state.doc.toString() }
      : { path: doc.path, base, rev, slots, since, changes: changesOf(pending) };
    this.pending = null;
    this.sentRev = rev;
    this.sentGeneration = doc.generation;
    this.inFlight = this.live(params, whole);
    try {
      await this.inFlight;
    } finally {
      this.inFlight = null;
    }
    if (this.again) {
      this.again = false;
      await this.sendLive();
    }
  }

  private async live(params: EditorLiveParams, whole: boolean): Promise<void> {
    const doc = this.doc;
    const answer = await this.call(`${doc.source}.live`, params);
    if (answer === undefined) {
      this.sentRev = null; // Whether it got there is unknown: whole next time.
      return;
    }
    const read = resultsOf(answer);
    if (!read) {
      this.bad(`${doc.source}.live`);
      return;
    }
    if (read.resync) {
      this.sentRev = null;
      if (!whole) this.again = true;
      return;
    }
    const state = doc.state;
    if (!state || !this.usable) return;
    const frame: Frame = { doc: state.doc, toBuffer: null };
    const effects = read.results.flatMap((r) => {
      const by = contributorOf(r, true);
      if (!by || !PUSHED.includes(by.slot) || revOf(r, params.rev) !== doc.rev) return [];
      return [setMarks.of(marksOf(by, (r as { items?: unknown }).items, frame))];
    });
    if (effects.length) doc.apply({ effects });
  }

  /** Sends the typing not yet sent and waits for it: a place asked about must be known at `rev`. */
  private async flush(): Promise<void> {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
      await this.sendLive();
    } else if (this.inFlight) await this.inFlight;
  }

  /** The `hover` slot at `pos`, or nothing when the buffer moved meanwhile. */
  async hover(pos: number): Promise<HoverSection[]> {
    const results = await this.atPlace("hover", pos);
    const state = this.doc.state;
    return results && state ? hoversOf(results, { doc: state.doc, toBuffer: null }) : [];
  }

  /** The `definition` slot at `pos`. */
  async definition(pos: number): Promise<Definition[]> {
    return this.places("definition", pos);
  }

  /** The `definition`, `typeDefinition` or `implementation` slot at `pos`. */
  async places(name: PlaceSlot, pos: number): Promise<Definition[]> {
    const results = await this.atPlace(name, pos);
    return results ? definitionsOf(results, name) : [];
  }

  /** The `references` slot at `pos`; null when it could not be asked (the buffer moved, a failure). */
  async references(pos: number): Promise<Reference[] | null> {
    const results = await this.atPlace("references", pos);
    return results ? referencesOf(results) : null;
  }

  /** The `completion` slot at `pos`, asked about the buffer now; null when the buffer moved meanwhile. */
  async completion(pos: number, trigger?: string): Promise<CompletionList | null> {
    if (!this.editable()) return null;
    const results = await this.atPlace("completion", pos, trigger === undefined ? {} : { trigger });
    const state = this.doc.state;
    return results && state ? completionsOf(results, { doc: state.doc, toBuffer: null }) : null;
  }

  /** The `rename` slot at `pos` without a name: the symbol there, asked about the buffer now. */
  async prepareRename(pos: number): Promise<{ place: RenamePlace | null } | null> {
    if (!this.editable()) return null;
    const results = await this.atPlace("rename", pos);
    const state = this.doc.state;
    return results && state ? { place: renamePlaceOf(results, { doc: state.doc, toBuffer: null }) } : null;
  }

  /** The `rename` slot at `pos` with `newName`: the edits, against the buffer now. */
  async rename(pos: number, newName: string): Promise<{ edits: RenameEdits | null } | null> {
    if (!this.editable()) return null;
    const results = await this.atPlace("rename", pos, { newName });
    return results ? { edits: renameEditsOf(results) } : null;
  }

  /** The `actions` slot for `range`, asked about the buffer now. */
  async actions(range: { from: number; to: number }, only?: CodeActionKind): Promise<CodeAction[] | null> {
    const state = this.doc.state;
    if (!this.editable() || !state) return null;
    const results = await this.atPlace("actions", range.from, { range: rangeArg(state, range), ...(only === undefined ? {} : { only }) });
    return results ? actionsOf(results, only) : null;
  }

  /** The `highlights` slot at `pos`, asked about the buffer now; null when the buffer moved meanwhile. */
  async highlights(pos: number): Promise<HighlightMark[] | null> {
    const state = this.doc.state;
    const results = await this.atPlace("highlights", pos);
    return results && state ? highlightsOf(results, { doc: state.doc, toBuffer: null }) : null;
  }

  /** The `format` slot for `range` (or the whole text), asked about the buffer now. */
  async format(range: { from: number; to: number } | null, options: FormatOptions): Promise<FormatAnswer | null> {
    const state = this.doc.state;
    if (!this.editable() || !state) return null;
    const results = await this.atPlace("format", range?.from ?? 0, { options, ...(range ? { range: rangeArg(state, range) } : {}) });
    const now = this.doc.state;
    return results && now ? formatOf(results, { doc: now.doc, toBuffer: null }) : null;
  }

  /** The `signature` slot at `pos`, asked about the buffer now; null when the buffer moved meanwhile. */
  async signature(pos: number): Promise<{ help: SignatureHelp | null } | null> {
    if (!this.editable()) return null;
    const results = await this.atPlace("signature", pos);
    return results ? { help: signaturesOf(results) } : null;
  }

  /** Whether the text can be edited: completion and signature help are for that only. */
  private editable(): boolean {
    return !this.readOnly && !this.doc.info.readOnly;
  }

  private async atPlace(name: (typeof EDITOR_PLACED_SLOTS)[number], pos: number, extra: AskExtra = {}): Promise<unknown[] | null> {
    const doc = this.doc;
    const slot = this.slots.get(name);
    if (!slot || !this.usable) return null;
    if (doc.info.dirty) await this.flush();
    const state = doc.state;
    const version = doc.base;
    if (!state || version === null) return null;
    const rev = doc.rev;
    const params: EditorExtendParams = { path: doc.path, version, rev, slot, dirty: doc.info.dirty, position: lineColOf(state, Math.min(pos, state.doc.length)), ...extra };
    const answer = await this.call(`${doc.source}.extend`, params);
    if (answer === undefined || doc.rev !== rev) return null;
    const read = resultsOf(answer);
    if (!read) {
      this.bad(`${doc.source}.extend`);
      return null;
    }
    return read.results.filter((r) => revOf(r, rev) === rev);
  }

  /** Calls the backend; a failure is told the view once per handler, and answers undefined. */
  private async call(handler: string, params: EditorExtendParams | EditorLiveParams): Promise<unknown> {
    try {
      const answer = await this.doc.call(handler, { ...params });
      this.failed.delete(handler);
      return answer;
    } catch (error) {
      if (!this.failed.has(handler)) {
        this.failed.add(handler);
        this.doc.emit?.("error", errorOf(error));
      }
      return undefined;
    }
  }

  private bad(handler: string): void {
    if (this.failed.has(handler)) return;
    this.failed.add(handler);
    this.doc.emit?.("error", { code: "bad-answer", message: `${handler} answered something that is not { results }.` });
  }
}

const clients = new WeakMap<EditorDocument, ExtensionClient>();

/** The document's client, made on first use. */
export function extensionClientOf(doc: EditorDocument): ExtensionClient {
  let client = clients.get(doc);
  if (!client) {
    client = new ExtensionClient(doc);
    clients.set(doc, client);
  }
  return client;
}
