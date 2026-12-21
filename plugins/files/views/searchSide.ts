// The Search side of the Files tab (Ctrl ⇧ F; wiki: Files plugin › Quick open and search): a
// query, Match case and Regular expression, then counts per file first, as the agent's search
// answers; opening a file's row lists its matching lines, and a line opens the file there. The
// same search as the agent's `files.search`, so the same skips (decision 12): excluded,
// .gitignored and binary files are not searched. Replace is not built.

import { el, insert, remove, send, setProp, setText, text, virtualRows, type ElementNode, type VirtualRows, type MutationRecord, type WireText } from "@papote/plugin/view";
import { isSearchFile, isSearchRun } from "../shared/types.ts";
import { iconOf } from "./address.ts";
import { SIDE_TOP } from "./inset.ts";
import { ReferenceResults, readReferences, type ReferenceRow } from "./referencesModel.ts";
import { SearchResults, type SearchRow } from "./searchModel.ts";
import { call } from "./root.ts";
import type { Strings } from "./strings.ts";
import { reason } from "./util.ts";

/** The query's controls. */
interface Controls {
  field: ElementNode<"ui-text-field">;
  caseBox: ElementNode<"ui-checkbox">;
  regexBox: ElementNode<"ui-checkbox">;
  summary: WireText;
}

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
  private query = "";
  private caseSensitive = false;
  private regex = false;
  private summaryText = "";
  /** What the results on screen were searched with, for a file's lines asked later. */
  private ran = { query: "", regex: false, caseSensitive: false };
  private seq = 0;
  /** Find references' results (referencesModel.ts), shown in place of the text search while `refsMode`. */
  private readonly refs = new ReferenceResults();
  private refsMode = false;
  /** How many nodes the block above the list holds now. */
  private topCount = 0;

  private readonly strings: () => Strings;
  private readonly openAt: (path: string, line: number) => unknown;

  constructor(strings: () => Strings, openAt: (path: string, line: number) => unknown) {
    this.strings = strings;
    this.openAt = openAt;
  }

  /**
   * The Search side's node, built from what it holds now (the query, the options, the results),
   * to insert in the tab; a removed node cannot be inserted again (see `Explorer.mount`).
   */
  mount(): ElementNode<"ui-stack"> {
    const s = this.strings();
    const rows = virtualRows({ insert, remove }, () => this.rowCount(), (i) => this.rowNode(i), { margin: 20 });
    const list = el("ui-tree", { count: this.rowCount(), label: s.t(this.refsMode ? "referencesResults" : "searchResults"), density: "compact" }, [], {
      range: ({ from, to }) => send(...rows.range(from, to)),
      toggle: ({ key, expanded }) => void this.setFileOpen(key, expanded),
      activate: ({ key }) => {
        const r = this.refsMode ? this.refs.row(key) : this.results.row(key);
        if (!r) return;
        if (r.depth === 0) void this.setFileOpen(r.path, !r.expanded);
        else if (r.line !== undefined) this.openAt(r.path, r.line);
      },
    });
    rows.attach(list);
    const built = this.topNodes();
    // The field, options and summary (or the References header) pad off the edges; the results run to them.
    this.topCount = built.nodes.length;
    const top = el("ui-stack", { gap: 1, ...SIDE_TOP }, built.nodes);
    this.ui = { top, controls: built.controls, list, rows };
    return el("ui-stack", { gap: 1 }, [top, list]);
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
    const field = el("ui-text-field", { label: s.t("searchLabel"), value: this.query }, [], {
      input: ({ value }) => {
        this.query = value;
      },
      submit: ({ value }) => {
        this.query = value;
        void this.run(value);
      },
    });
    const caseBox = el("ui-checkbox", { label: s.t("matchCase"), checked: this.caseSensitive }, [], {
      change: ({ checked }) => {
        this.caseSensitive = checked;
        void this.run(this.query);
      },
    });
    const regexBox = el("ui-checkbox", { label: s.t("regex"), checked: this.regex }, [], {
      change: ({ checked }) => {
        this.regex = checked;
        void this.run(this.query);
      },
    });
    const summary = text(this.summaryText);
    const nodes = [field, el("ui-row", { gap: 2, wrap: true }, [caseBox, regexBox]), el("ui-text", { emphasis: "low" }, [summary])];
    return { nodes, controls: { field, caseBox, regexBox, summary } };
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
    const ui = this.ui;
    if (!ui) return;
    const built = this.topNodes();
    ui.controls = built.controls;
    send(
      ...Array.from({ length: this.topCount }, () => remove(ui.top, 0)),
      ...built.nodes.map((n, i) => insert(ui.top, i, n)),
    );
    this.topCount = built.nodes.length;
    this.draw(undefined, (u) => [setProp(u.list, "label", this.strings().t(refs ? "referencesResults" : "searchResults"))]);
  }

  /** Fills the field with `query` and runs it (Ctrl K's "Search in all files"). */
  async search(query: string): Promise<void> {
    this.query = query;
    this.clearReferences();
    if (this.ui?.controls) send(setProp(this.ui.controls.field, "value", query));
    await this.run(query);
  }

  /** The tab shows another root: the search on screen runs again there. */
  async rerun(): Promise<void> {
    this.clearReferences();
    if (this.ran.query !== "") await this.run(this.ran.query);
  }

  relabel(): void {
    const s = this.strings();
    if (this.refsMode) {
      this.setMode(true);
      return;
    }
    this.draw(undefined, (ui) => [
      ...(ui.controls
        ? [
            setProp(ui.controls.field, "label", s.t("searchLabel")),
            setProp(ui.controls.caseBox, "label", s.t("matchCase")),
            setProp(ui.controls.regexBox, "label", s.t("regex")),
          ]
        : []),
      setProp(ui.list, "label", s.t("searchResults")),
    ]);
  }

  private rowCount(): number {
    return this.refsMode ? this.refs.rows().length : this.results.rows().length;
  }

  private rowNode(index: number): ElementNode<"ui-list-item"> | null {
    if (this.refsMode) return this.referenceNode(index);
    const r: SearchRow | undefined = this.results.rows()[index];
    if (!r) return null;
    const s = this.strings();
    if (r.more !== undefined) return el("ui-list-item", { index, key: r.key, depth: 1, label: s.plural("moreLines", r.more), dim: true });
    if (r.depth === 1) return el("ui-list-item", { index, key: r.key, depth: 1, label: s.t("searchLine", { line: r.line ?? 0, text: r.label.trim() }) });
    return el("ui-list-item", { index, key: r.key, depth: 0, label: r.label, icon: iconOf(r.path, false), expandable: true, expanded: r.expanded }, [
      el("ui-badge", {}, [s.count(r.count ?? 0)]),
    ]);
  }

  private referenceNode(index: number): ElementNode<"ui-list-item"> | null {
    const r: ReferenceRow | undefined = this.refs.rows()[index];
    if (!r) return null;
    const s = this.strings();
    if (r.depth === 1) return el("ui-list-item", { index, key: r.key, depth: 1, label: s.t("searchLine", { line: r.line ?? 0, text: r.label }) });
    return el("ui-list-item", { index, key: r.key, depth: 0, label: r.label, icon: iconOf(r.path, false), expandable: true, expanded: r.expanded }, [
      el("ui-badge", {}, [s.count(r.count ?? 0)]),
    ]);
  }

  /**
   * The results changed: the count and the rows in view, the summary when given, and `more` of
   * the shown nodes, in one batch. The model keeps them while the side is not shown.
   */
  private draw(summary?: string, more: (ui: SearchUi) => MutationRecord[] = () => []): void {
    if (summary !== undefined) this.summaryText = summary;
    const ui = this.ui;
    if (!ui) return;
    send(setProp(ui.list, "count", this.rowCount()), ...ui.rows.refresh(), ...(summary !== undefined && ui.controls ? [setText(ui.controls.summary, summary)] : []), ...more(ui));
  }

  private async run(query: string): Promise<void> {
    const seq = ++this.seq;
    const s = this.strings();
    if (query.trim() === "") {
      this.results.set([]);
      this.draw("");
      return;
    }
    this.summaryText = s.t("searching");
    if (this.ui?.controls) send(setText(this.ui.controls.summary, this.summaryText));
    try {
      const asked = { query, regex: this.regex, caseSensitive: this.caseSensitive };
      const answer = await call<unknown>("search.run", asked);
      if (seq !== this.seq) return;
      this.ran = asked;
      if (!isSearchRun(answer)) throw new Error("the backend answered something else");
      this.results.set(answer.files);
      const files = s.plural("files", answer.files.length + (answer.moreFiles ?? 0));
      const line = answer.files.length === 0 ? s.t("searchNone") : s.plural("matches", answer.matches, { files });
      this.draw(answer.moreFiles ? s.t("searchMore", { summary: line, more: s.plural("moreFiles", answer.moreFiles) }) : line);
    } catch (error) {
      if (seq !== this.seq) return;
      this.results.set([]);
      this.draw(s.t("searchFailed", { reason: reason(error) }));
    }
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
      const seq = this.seq;
      try {
        const answer = await call<unknown>("search.file", { path, ...this.ran });
        if (seq !== this.seq) return;
        if (isSearchFile(answer)) this.results.setLines(path, answer.matches, answer.more ?? 0);
        else this.results.setLines(path, []);
      } catch (error) {
        if (seq !== this.seq) return;
        this.results.setOpen(path, false);
        this.draw(this.strings().t("searchFailed", { reason: reason(error) }));
        return;
      }
    }
    this.draw();
  }
}
