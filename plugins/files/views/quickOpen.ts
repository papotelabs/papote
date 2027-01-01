// Ctrl P, Files' own file picker (wiki: Files plugin › Quick open and search, decision 11): a
// dialog with a field and the best matching names under it, asked of the backend's `files.find`
// as the person types. Enter opens the best match for the text as typed: the file it names when
// it is a path among the results, else the first; pressed before that text's results came back, it
// waits for them, and with no match it leaves the dialog open. A click or Enter in the list opens
// that one. `main.rs:12` opens line 12. The names are those search sees: excluded and .gitignored files
// are left out (decision 12). A `#` first turns it into Go to symbol in workspace (Ctrl T opens it so,
// with the `#` implied and the field empty): the text after it is asked of Files' `symbols.search` as the person types, an answer for text typed
// since dropped, and a choice opens the symbol's file at its line.

import { el, send, setProp, setText, text, type ChoiceOption, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { isFound } from "../shared/types.ts";
import { dirOf, iconOf, nameOf } from "./address.ts";
import { call } from "./root.ts";
import type { Strings } from "./strings.ts";
import { KIND_ICON, readWorkspaceSymbols } from "./symbolsModel.ts";
import { reason } from "./util.ts";

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

/** The pause after a letter before the backend is asked. */
const TYPING_PAUSE_MS = 60;
/** Names shown at most. */
const SHOWN = 50;

/** A file chosen, with the line a `name:12` query named; or a symbol's place (`#name`: its line and column). */
export interface Pick {
  path: string;
  line?: number;
  col?: number;
}

const valueOf = (p: Pick) => (p.line === undefined ? p.path : p.col === undefined ? `${p.path}\n${p.line}` : `${p.path}\n${p.line}\n${p.col}`);

function pickOf(value: string): Pick {
  const [path = "", line, col] = value.split("\n");
  if (line === undefined) return { path };
  return col === undefined ? { path, line: Number(line) } : { path, line: Number(line), col: Number(col) };
}

/** `#` before the text asks for the symbols of the workspace, not the files. */
export const SYMBOL_PREFIX = "#";

/** What Enter opens among the results for `query`: the file it names when it is one of them, else the first. */
export function bestPick(query: string, picks: readonly Pick[]): Pick | undefined {
  const path = query
    .trim()
    .replace(/:\d+$/, "")
    .replaceAll("\\", "/")
    .replace(/^\.\//, "");
  return picks.find((p) => p.path === path) ?? picks[0];
}

export class QuickOpen {
  readonly node: ElementNode<"ui-dialog">;
  private readonly field: ElementNode<"ui-text-field">;
  private readonly list: ElementNode<"ui-listbox">;
  private readonly note = text("");
  private picks: Pick[] = [];
  /** The text `picks` answer, `null` before the first answer. */
  private shown: string | null = null;
  /** The text typed last. */
  private query = "";
  /** Enter was pressed on this text before its results came back: they open their best on arrival. */
  private enter: string | null = null;
  private seq = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private fresh = true;
  private isOpen = false;
  /** Whether the text asks for symbols (`#`): the dialog says so in its words. */
  private symbolMode = false;
  /**
   * Opened as Go to symbol (Ctrl T): the field holds the name alone and the `#` is implied. A `#` in
   * the field would open selected (`autoFocus`), so the first key typed would replace it and turn
   * the dialog into Go to file.
   */
  private symbolsOnly = false;

  private readonly strings: () => Strings;
  private readonly chosen: (pick: Pick) => unknown;

  constructor(strings: () => Strings, chosen: (pick: Pick) => unknown) {
    this.strings = strings;
    this.chosen = chosen;
    const s = strings();
    // `autoFocus`: the field, not the dialog's ✕, has the focus each time the dialog opens.
    this.field = el("ui-text-field", { label: s.t("quickLabel"), placeholder: s.t("quickHint"), autoFocus: true }, [], {
      input: ({ value }) => this.typed(value),
      submit: ({ value }) => this.submitted(value),
    });
    this.list = el("ui-listbox", { label: s.t("quickResults"), options: [] }, [], {
      change: ({ value }) => this.choose(pickOf(value)),
    });
    this.node = el("ui-dialog", { open: false, title: s.t("quickTitle") }, [el("ui-stack", { gap: 2 }, [this.field, el("ui-text", { emphasis: "low" }, [this.note]), this.list])], {
      close: () => this.closed(),
    });
  }

  /**
   * Opens the picker, with `initial` typed; `#…` opens Go to symbol, the field holding what follows
   * the `#`. Open already: its text becomes `initial`.
   */
  open(initial = ""): void {
    const symbols = initial.startsWith(SYMBOL_PREFIX);
    const text = symbols ? initial.slice(SYMBOL_PREFIX.length) : initial;
    if (this.isOpen) {
      if (initial !== "" && this.query !== initial) {
        this.symbolsOnly = symbols;
        send(setProp(this.field, "value", text));
        this.typed(text);
      }
      return;
    }
    this.symbolsOnly = symbols;
    this.isOpen = true;
    this.fresh = true;
    this.picks = [];
    this.shown = null;
    this.enter = null;
    this.symbolMode = false;
    send(setProp(this.field, "value", text), setProp(this.list, "options", []), setText(this.note, ""), setProp(this.node, "open", true), ...this.words());
    this.typed(text);
  }

  /** What the field's `value` asks: in Go to symbol, the name behind its implied `#`. */
  private queryOf(value: string): string {
    return this.symbolsOnly && !value.startsWith(SYMBOL_PREFIX) ? SYMBOL_PREFIX + value : value;
  }

  /** The dialog's words for files or for symbols, as the text asks. */
  private words(): MutationRecord[] {
    const s = this.strings();
    const sym = this.symbolMode;
    return [
      setProp(this.node, "title", s.t(sym ? "symbolsTitle" : "quickTitle")),
      setProp(this.field, "label", s.t(sym ? "symbolsLabel" : "quickLabel")),
      setProp(this.field, "placeholder", s.t(sym ? "symbolsHint" : "quickHint")),
      setProp(this.list, "label", s.t(sym ? "symbolsResults" : "quickResults")),
    ];
  }

  /** Closes the picker when open, its results dropped (the tab shows another root). */
  close(): void {
    if (!this.isOpen) return;
    send(setProp(this.node, "open", false), setProp(this.list, "options", []));
    this.picks = [];
    this.shown = null;
    this.closed();
  }

  relabel(): void {
    send(...this.words());
  }

  private typed(value: string): void {
    const query = this.queryOf(value);
    this.query = query;
    const sym = query.startsWith(SYMBOL_PREFIX);
    if (sym !== this.symbolMode) {
      this.symbolMode = sym;
      send(...this.words());
    }
    // An `input` for the text Enter was just pressed on (the field echoing it) keeps that Enter.
    if (query !== this.enter) this.enter = null;
    clearTimeout(this.timer);
    const seq = ++this.seq;
    this.timer = setTimeout(() => void this.ask(query, seq), TYPING_PAUSE_MS);
  }

  /**
   * The symbols of the workspace matching `term` (`#term`), from Files' `symbols.search`; the answer of
   * a text typed since is dropped. Nothing is asked for an empty term.
   */
  private async askSymbols(query: string, term: string, seq: number): Promise<void> {
    const s = this.strings();
    let answer: unknown;
    if (term !== "") {
      try {
        answer = await call<unknown>("symbols.search", { query: term, limit: SHOWN });
      } catch (error) {
        if (seq === this.seq) {
          this.enter = null;
          send(setText(this.note, s.t("symbolsFailed", { reason: reason(error) })));
        }
        return;
      }
      if (seq !== this.seq || !this.isOpen) return;
    }
    const hits = term === "" ? [] : readWorkspaceSymbols(answer);
    if (hits === null) {
      this.enter = null;
      return;
    }
    this.picks = hits.map((h) => ({ path: h.path, line: h.line, ...(h.col === undefined ? {} : { col: h.col }) }));
    const options: ChoiceOption[] = hits.map((h) => {
      const where = h.container === undefined ? s.t("symbolsAt", { path: h.path, line: h.line }) : s.t("symbolsIn", { container: h.container, path: h.path, line: h.line });
      return { value: valueOf({ path: h.path, line: h.line, ...(h.col === undefined ? {} : { col: h.col }) }), label: h.name, detail: where, icon: KIND_ICON[h.kind] };
    });
    const failed = isRecord(answer) && Array.isArray(answer.errors) ? answer.errors.length : 0;
    let note = "";
    if (term === "") note = s.t("symbolsHint");
    else if (hits.length === 0) note = s.t("symbolsNone");
    else if (failed > 0) note = s.plural("symbolsPartial", failed);
    send(setProp(this.list, "options", options), setText(this.note, note));
    this.shown = query;
    if (this.enter === query) {
      this.enter = null;
      this.openBest(query);
    }
  }

  private async ask(query: string, seq: number): Promise<void> {
    if (query.startsWith(SYMBOL_PREFIX)) return this.askSymbols(query, query.slice(SYMBOL_PREFIX.length).trim(), seq);
    let answer: unknown;
    try {
      answer = await call<unknown>("files.find", { query, limit: SHOWN, fresh: this.fresh });
    } catch (error) {
      if (seq === this.seq) {
        this.enter = null;
        send(setText(this.note, reason(error)));
      }
      return;
    }
    this.fresh = false;
    if (seq !== this.seq || !this.isOpen) return;
    if (!isFound(answer)) {
      this.enter = null;
      return;
    }
    const s = this.strings();
    this.picks = answer.files.map((f) => (f.line === undefined ? { path: f.path } : { path: f.path, line: f.line }));
    const options: ChoiceOption[] = this.picks.map((p) => {
      const folder = dirOf(p.path);
      const label = p.line === undefined ? nameOf(p.path) : s.t("quickLine", { name: nameOf(p.path), line: p.line });
      return { value: valueOf(p), label, ...(folder ? { detail: folder } : {}), icon: iconOf(p.path, false) };
    });
    const more = answer.total - this.picks.length;
    let note = "";
    if (this.picks.length === 0) note = s.t("quickNone");
    // Nothing typed yet: the list is a start, not a search cut short, so no count of the rest.
    else if (more > 0 && query.trim() !== "") note = s.plural("moreFiles", more);
    send(setProp(this.list, "options", options), setText(this.note, note));
    this.shown = query;
    if (this.enter === query) {
      this.enter = null;
      this.openBest(query);
    }
  }

  /**
   * Enter in the field: the best of the results for the text as typed, at once when they are
   * shown, else when they come back (the field's value may be ahead of the last `input`).
   */
  private submitted(value: unknown): void {
    const query = typeof value === "string" ? this.queryOf(value) : this.query;
    if (query === this.shown && query === this.query) {
      this.openBest(query);
      return;
    }
    this.query = query;
    this.enter = query;
    clearTimeout(this.timer);
    void this.ask(query, ++this.seq);
  }

  /** Opens the best result for `query`; with none the dialog stays open, its note saying so. */
  private openBest(query: string): void {
    const pick = query.startsWith(SYMBOL_PREFIX) ? this.picks[0] : bestPick(query, this.picks);
    if (pick) this.choose(pick);
  }

  private choose(pick: Pick): void {
    send(setProp(this.node, "open", false));
    this.closed();
    this.chosen(pick);
  }

  private closed(): void {
    this.isOpen = false;
    this.enter = null;
    clearTimeout(this.timer);
    this.seq += 1;
  }
}
