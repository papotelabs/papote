// The Search side of the Files tab (Ctrl ⇧ F; wiki: Files plugin › Quick open and search, and
// Files search redesign): the query searches as it is typed (300 ms after the last key, Enter at
// once), with Match case and Regular expression beside it; a summary row with the count, Collapse
// all and Search again; then counts per file first, as the agent's search answers. Opening a file's
// row (a click, Enter, → or its chevron) lists its matching lines, their matches highlighted (searchLabel.ts), and a line opens the
// file there. The same search as the agent's `files.search`, so the same skips (decision 12):
// excluded, .gitignored and binary files are not searched. Replace is not built.

import { el, fail, insert, remove, send, setProp, virtualRows, type ElementNode, type VirtualRows, type MutationRecord } from "@papote/plugin/view";
import { isSearchFile, isSearchRun } from "../shared/types.ts";
import { SIDE_TOP } from "./inset.ts";
import { ReferenceResults, readReferences, type ReferenceRow } from "./referencesModel.ts";
import { SearchResults, type SearchRow } from "./searchModel.ts";
import { buildControls, controlRecords, relabelRecords, type ControlHandlers, type ControlState, type Controls } from "./searchControls.ts";
import { lineLabel } from "./searchLabel.ts";
import { fileRowNode, replaceChildren } from "./searchNodes.ts";
import { Debounce, Recents, SEARCH_DELAY_MS, outcomeOf, regexReason, type Outcome, type SearchMemory } from "./searchState.ts";
import { call, rootKey } from "./root.ts";
import type { Strings } from "./strings.ts";
import { reason } from "./util.ts";

/** Alt C and Alt R toggle the options while the focus is in the side; not on macOS, where Option C and R type characters. */
const SHORTCUTS = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.userAgent) ? [] : ["Alt+C", "Alt+R"];

/** The Search side's nodes while it is shown: built afresh each time (see `mount`). */
interface SearchUi {
  /** The block above the results: the query's controls, or the References header. */
  top: ElementNode<"ui-stack">;
  /** The query's controls; null while the References header is shown. */
  controls: Controls | null;
  list: ElementNode<"ui-tree">;
  rows: VirtualRows;
}

export class SearchSide {
  /** Its nodes while shown, `null` while the Explorer is: no record is sent then. */
  private ui: SearchUi | null = null;
  private readonly results = new SearchResults();
  private readonly recents: Recents;
  /** The pause after the last key: the search runs when it ends. */
  private readonly delay = new Debounce(SEARCH_DELAY_MS);
  private query = "";
  private caseSensitive = false;
  private regex = false;
  private searching = false;
  private outcome: Outcome = { kind: "idle" };
  private regexError: string | null = null;
  private note: string | null = null;
  /** What the results on screen were searched with, for a file's lines asked later. */
  private ran = { query: "", regex: false, caseSensitive: false };
  /** Rises with each search and each clear: an answer to an older one is dropped. */
  private seq = 0;
  /** Find references' results (referencesModel.ts), shown in place of the text search while `refsMode`. */
  private readonly refs = new ReferenceResults();
  private refsMode = false;
  /**
   * The marks of the line rows just built, sent after the rows and not in them: Papote 0.2.0 does not
   * know `marks` and refuses a whole row that holds it, but only the mark when it comes alone.
   */
  private readonly marking: MutationRecord[] = [];
  /** How many nodes the block above the list holds now. */
  private topCount = 0;
  /** The next build of the controls puts the keyboard focus in the field (`focusField`). */
  private focusNext = false;

  private readonly strings: () => Strings;
  private readonly openAt: (path: string, line: number) => unknown;

  private readonly memory: SearchMemory | null;

  constructor(strings: () => Strings, openAt: (path: string, line: number) => unknown, memory?: SearchMemory) {
    this.strings = strings;
    this.openAt = openAt;
    this.memory = memory ?? null;
    this.recents = new Recents(memory?.recents);
  }

  /** The query and options kept (`memory`), taken back before the side is first drawn; a query runs again. */
  restore(): void {
    if (!this.memory) return;
    const options = this.memory.options.get();
    this.caseSensitive = options.caseSensitive;
    this.regex = options.regex;
    this.query = this.memory.query.get();
    if (this.query.trim() !== "") void this.run();
  }

  /** The query changed: kept as a draft (typed text). */
  private keepQuery(): void {
    this.memory?.query.set(this.query);
  }

  /** An option changed: kept at once. */
  private keepOptions(): void {
    this.memory?.options.set({ caseSensitive: this.caseSensitive, regex: this.regex });
  }

  /**
   * The Search side's node, built from what it holds now (the query, the options, the results),
   * to insert in the tab; a removed node cannot be inserted again (see `Explorer.mount`).
   */
  mount(): ElementNode<"ui-stack"> {
    const s = this.strings();
    const rows = virtualRows({ insert, remove }, () => this.rowCount(), (i) => this.rowNode(i), { margin: 20 });
    const list = el("ui-tree", { count: this.rowCount(), label: s.t(this.refsMode ? "referencesResults" : "searchResults"), density: "compact" }, [], {
      range: ({ from, to }) => send(...this.marked(rows.range(from, to))),
      toggle: ({ key, expanded }) => void this.setFileOpen(key, expanded),
      // A plain click does what Enter (`activate`) does: on a line it opens the file there, on a
      // file's row it shows or hides its lines (its chevron too, through `toggle`). The keys, a
      // right-click and a Ctrl or Shift click only select.
      select: ({ key, via, mods }) => {
        if (via === "click" && !mods.ctrl && !mods.shift) this.activate(key);
      },
      activate: ({ key }) => this.activate(key),
    });
    rows.attach(list);
    const built = this.topNodes();
    // The field, options and summary (or the References header) pad off the edges; the results run to them.
    this.topCount = built.nodes.length;
    const top = el("ui-stack", { gap: 1, ...SIDE_TOP }, built.nodes);
    this.ui = { top, controls: built.controls, list, rows };
    return el("ui-stack", { gap: 1, keys: SHORTCUTS }, [top, list], { key: ({ name }) => this.shortcut(name) });
  }

  /** The nodes of the block above the results, built afresh: the controls or the References header. */
  private topNodes(): { nodes: ElementNode[]; controls: Controls | null } {
    const s = this.strings();
    if (this.refsMode) {
      const meta = this.refs.count === 0 ? s.t("referencesNone") : s.plural("referencesCount", this.refs.count, { files: s.plural("files", this.refs.files) });
      const nodes = [
        el("ui-row", { gap: 2, wrap: true }, [
          el("ui-text", { emphasis: "high" }, [s.t("referencesTo", { word: this.refs.word })]),
          el("ui-button", { size: "small", emphasis: "low", icon: "x" }, [s.t("referencesClear")], { press: () => this.clearReferences() }),
        ]),
        el("ui-text", { emphasis: "low" }, [meta]),
      ];
      return { nodes, controls: null };
    }
    const focus = this.focusNext;
    this.focusNext = false;
    return buildControls(s, this.controlState(), this.handlers, focus);
  }

  /**
   * Ctrl ⇧ F or an address's `search`: the field takes the keyboard focus, when the side is next
   * mounted or, shown already, at once (the controls are built again with `autoFocus`; the field's
   * text is the query kept). Find references' header gives way to the field. A click on the Search
   * tab does not call this, so the focus stays where it was.
   */
  focusField(): void {
    this.focusNext = true;
    if (this.refsMode) this.clearReferences();
    else this.replaceTop();
  }

  /** Builds the block above the list again, in place of what it holds. */
  private replaceTop(): void {
    const ui = this.ui;
    if (!ui) return;
    const built = this.topNodes();
    ui.controls = built.controls;
    send(...replaceChildren(ui.top, this.topCount, built.nodes));
    this.topCount = built.nodes.length;
  }

  private readonly handlers: ControlHandlers = {
    typed: (value) => this.typed(value),
    submit: (value) => {
      this.query = value;
      this.keepQuery();
      this.remember();
      void this.run();
    },
    clear: () => {
      this.setQuery("");
      this.clearResults();
    },
    toggle: (key) => this.toggle(key),
    collapseAll: () => {
      this.results.closeAll();
      this.paint();
      this.draw();
    },
    again: () => void this.run(),
    recent: (query) => {
      this.setQuery(query);
      this.remember();
      void this.run();
    },
    plainText: () => {
      this.regex = false;
      this.keepOptions();
      void this.run();
    },
    matchCaseOff: () => {
      this.caseSensitive = false;
      this.keepOptions();
      void this.run();
    },
    retry: () => void this.run(),
  };

  private controlState(): ControlState {
    return {
      query: this.query,
      caseSensitive: this.caseSensitive,
      regex: this.regex,
      anyOpen: this.results.rows().some((r) => r.depth === 0 && r.expanded),
      view: { outcome: this.outcome, searching: this.searching, regexError: this.regexError, note: this.note, recents: this.recents.of(rootKey()) },
    };
  }

  /** The controls show the state now; `force` draws the summary and the block under it again (new words). */
  private paint(force = false): void {
    const c = this.ui?.controls;
    if (c) send(...controlRecords(this.strings(), c, this.controlState(), this.handlers, force));
  }

  /** The tab removed the node `mount` gave: nothing is sent until it is mounted again. */
  unmount(): void {
    this.ui = null;
  }

  /**
   * The editor's `references` event (Find references): the places replace the controls' block with
   * a header, "References to `word`", and the list shows them by file. False when the payload is
   * not one (the side keeps what it had).
   */
  showReferences(payload: unknown): boolean {
    const read = readReferences(payload);
    if (!read) return false;
    this.refs.set(read.word, read.items);
    this.setMode(true);
    return true;
  }

  /** Leaves the References for the text search, with the query and results it had. */
  clearReferences(): void {
    if (!this.refsMode) return;
    this.refs.set("", []);
    this.setMode(false);
  }

  /** Swaps the block above the list and redraws the rows, for the References or the text search. */
  private setMode(refs: boolean): void {
    this.refsMode = refs;
    this.replaceTop();
    this.draw((u) => [setProp(u.list, "label", this.strings().t(refs ? "referencesResults" : "searchResults"))]);
  }

  /** Fills the field with `query` and runs it (Ctrl K's "Search in all files"). */
  async search(query: string): Promise<void> {
    this.clearReferences();
    this.setQuery(query);
    this.remember();
    await this.run();
  }

  /**
   * The tab shows another root: a search waiting for its pause or running is dropped and the rows go
   * at once (one opened there would open the new root's file of that path), the query runs again
   * there, and an empty side shows that root's recent searches.
   */
  async rerun(): Promise<void> {
    this.clearReferences();
    this.clearResults();
    if (this.query.trim() !== "") await this.run();
  }

  relabel(): void {
    const s = this.strings();
    if (this.refsMode) {
      this.setMode(true);
      return;
    }
    this.draw((ui) => [...(ui.controls ? relabelRecords(s, ui.controls) : []), setProp(ui.list, "label", s.t("searchResults"))]);
    this.paint(true);
  }

  /** The field's text changed: an empty field clears at once, any other text searches after a pause. */
  private typed(value: string): void {
    this.query = value;
    this.keepQuery();
    if (value.trim() === "") {
      this.clearResults();
      return;
    }
    this.delay.schedule(() => void this.run());
    this.paint();
  }

  private setQuery(query: string): void {
    this.query = query;
    this.keepQuery();
    if (this.ui?.controls) send(setProp(this.ui.controls.field, "value", query));
  }

  /** No query: no result, no count, and the search waiting or running is dropped. */
  private clearResults(): void {
    this.delay.cancel();
    this.seq += 1;
    this.searching = false;
    this.regexError = null;
    this.note = null;
    this.outcome = { kind: "idle" };
    this.ran = { ...this.ran, query: "" };
    this.results.set([]);
    this.paint();
    this.draw();
  }

  /** The query is one the person meant (Enter, a line opened, Ctrl K): kept among the recent searches. */
  private remember(): void {
    this.recents.add(rootKey(), this.query);
  }

  /** A toggle of the options (the toolbar, Alt C, Alt R): the query runs again at once. */
  private toggle(key: string): void {
    if (key === "case") this.caseSensitive = !this.caseSensitive;
    else if (key === "regex") this.regex = !this.regex;
    else return;
    this.keepOptions();
    if (this.query.trim() === "") this.paint();
    else void this.run();
  }

  private shortcut(name: string): void {
    if (this.refsMode) return;
    this.toggle(name === "Alt+C" ? "case" : "regex");
  }

  /** The rows show what an earlier search found: a search runs, or the regex was refused. */
  private stale(): boolean {
    return this.searching || this.regexError !== null;
  }

  private activate(key: string): void {
    const r = this.refsMode ? this.refs.row(key) : this.results.row(key);
    if (r?.depth === 0) void this.setFileOpen(r.path, !r.expanded);
    else this.openLine(key);
  }

  /** Opens the file of the line row `key` at that line; any other row: nothing. */
  private openLine(key: string): void {
    const r = this.refsMode ? this.refs.row(key) : this.results.row(key);
    if (r?.depth !== 1 || r.line === undefined) return;
    if (!this.refsMode) this.remember();
    this.openAt(r.path, r.line);
  }

  /** `records` of the rows, then the marks of the line rows they insert (`marking`). */
  private marked(records: readonly MutationRecord[]): MutationRecord[] {
    return [...records, ...this.marking.splice(0)];
  }

  private rowCount(): number {
    return this.refsMode ? this.refs.rows().length : this.results.rows().length;
  }

  private rowNode(index: number): ElementNode<"ui-list-item"> | null {
    if (this.refsMode) return this.referenceNode(index);
    const r: SearchRow | undefined = this.results.rows()[index];
    if (!r) return null;
    const s = this.strings();
    const dim = this.stale();
    if (r.more !== undefined) return el("ui-list-item", { index, key: r.key, depth: 1, label: s.plural("moreLines", r.more), dim: true });
    if (r.depth === 1) {
      const { label, marks } = lineLabel(s, r.line ?? 0, r.label, r.ranges);
      const node = el("ui-list-item", dim ? { index, key: r.key, depth: 1, label, dim } : { index, key: r.key, depth: 1, label });
      if (marks.length > 0) this.marking.push(setProp(node, "marks", marks));
      return node;
    }
    return fileRowNode(s, { index, key: r.key, path: r.path, count: r.count ?? 0, expanded: r.expanded, dim });
  }

  private referenceNode(index: number): ElementNode<"ui-list-item"> | null {
    const r: ReferenceRow | undefined = this.refs.rows()[index];
    if (!r) return null;
    const s = this.strings();
    if (r.depth === 1) return el("ui-list-item", { index, key: r.key, depth: 1, label: s.t("searchLine", { line: r.line ?? 0, text: r.label }) });
    return fileRowNode(s, { index, key: r.key, path: r.path, count: r.count ?? 0, expanded: r.expanded, dim: false });
  }

  /**
   * The results changed: the count and the rows in view, and `more` of the shown nodes, in one
   * batch. The model keeps them while the side is not shown.
   */
  private draw(more: (ui: SearchUi) => MutationRecord[] = () => []): void {
    const ui = this.ui;
    if (!ui) return;
    send(setProp(ui.list, "count", this.rowCount()), ...this.marked(ui.rows.refresh()), ...more(ui));
  }

  /** Runs the query now: the rows on screen stay, dimmed, until the answer. */
  private async run(): Promise<void> {
    this.delay.cancel();
    const query = this.query;
    if (query.trim() === "") {
      this.clearResults();
      return;
    }
    const seq = ++this.seq;
    const asked = { query, regex: this.regex, caseSensitive: this.caseSensitive };
    this.searching = true;
    this.note = null;
    this.paint();
    this.draw();
    let answer: unknown;
    try {
      answer = await call<unknown>("search.run", asked);
    } catch (error) {
      if (seq === this.seq) this.failed(asked.regex, reason(error));
      return;
    }
    if (seq !== this.seq) return;
    if (!isSearchRun(answer)) {
      this.failed(false, "the backend answered something else");
      return;
    }
    const outcome = outcomeOf(answer, query, asked.caseSensitive, this.strings());
    if (outcome.kind === "failed") {
      this.failed(false, outcome.reason);
      return;
    }
    this.searching = false;
    this.regexError = null;
    this.ran = asked;
    this.results.set(answer.files);
    this.outcome = outcome;
    this.paint();
    this.draw();
  }

  /** The search failed: a refused regex keeps the last good results, any other failure says why. */
  private failed(regex: boolean, why: string): void {
    this.searching = false;
    const bad = regex ? regexReason(why) : null;
    if (bad === null) {
      this.regexError = null;
      this.results.set([]);
      this.outcome = { kind: "failed", reason: why };
      const s = this.strings();
      fail(s.t("searchFailedToast", { reason: why }), { id: "files-search", action: { label: s.t("searchRetry"), run: () => void this.run() } });
    } else {
      this.regexError = bad;
    }
    this.paint();
    this.draw();
  }

  /** Opens or closes a file's row, asking for its lines the first time. */
  private async setFileOpen(path: string, open: boolean): Promise<void> {
    if (this.refsMode) {
      this.refs.setOpen(path, open);
      this.draw();
      return;
    }
    this.results.setOpen(path, open);
    if (open && !this.results.listed(path)) {
      // The lines belong to the results on screen, not to a search that may be running over them
      // (`seq`): `ran` is a new object with each new results, so lines of older ones are dropped.
      const ran = this.ran;
      try {
        const answer = await call<unknown>("search.file", { path, ...ran });
        if (ran !== this.ran) return;
        if (isSearchFile(answer)) this.results.setLines(path, answer.matches, answer.more ?? 0);
        else this.results.setLines(path, []);
      } catch (error) {
        if (ran !== this.ran) return;
        if (reason(error).includes("file not found")) return this.gone(path);
        this.results.setOpen(path, false);
        this.note = this.strings().t("searchFileFailed", { path, reason: reason(error) });
      }
    }
    this.paint();
    this.draw();
  }

  /**
   * `path`, a file or a folder, was deleted or moved (the Explorer, or a result found gone): its
   * results go, the count follows, and a note says so with Search again, until the next search.
   */
  gone(path: string): void {
    const { files, lines } = this.results.drop(path);
    if (files === 0) return;
    const o = this.outcome;
    if (o.kind === "results") {
      const listed = o.listed - files;
      const { query, caseSensitive } = this.ran;
      this.outcome = listed + o.moreFiles > 0 ? { ...o, matches: o.matches - lines, listed } : { kind: "none", query, caseSensitive };
    }
    this.note = this.strings().t("searchGone", { path });
    this.paint();
    this.draw();
  }
}
