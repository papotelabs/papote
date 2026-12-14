// Ctrl P, Files' own file picker (wiki: Files plugin › Quick open and search, decision 11): a
// dialog with a field and the best matching names under it, asked of the backend's `files.find`
// as the person types. Enter opens the best match for the text as typed: the file it names when
// it is a path among the results, else the first; pressed before that text's results came back, it
// waits for them, and with no match it leaves the dialog open. A click or Enter in the list opens
// that one. `main.rs:12` opens line 12. The names are those search sees: excluded and .gitignored files
// are left out (decision 12).

import { el, send, setProp, setText, text, type ChoiceOption, type ElementNode } from "@papote/plugin/view";
import { isFound } from "../shared/types.ts";
import { dirOf, iconOf, nameOf } from "./address.ts";
import { call } from "./root.ts";
import type { Strings } from "./strings.ts";
import { reason } from "./util.ts";

/** The pause after a letter before the backend is asked. */
const TYPING_PAUSE_MS = 60;
/** Names shown at most. */
const SHOWN = 50;

/** A file chosen, with the line a `name:12` query named. */
export interface Pick {
  path: string;
  line?: number;
}

const valueOf = (p: Pick) => (p.line === undefined ? p.path : `${p.path}\n${p.line}`);

function pickOf(value: string): Pick {
  const [path = "", line] = value.split("\n");
  return line === undefined ? { path } : { path, line: Number(line) };
}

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

  private readonly strings: () => Strings;
  private readonly chosen: (pick: Pick) => unknown;

  constructor(strings: () => Strings, chosen: (pick: Pick) => unknown) {
    this.strings = strings;
    this.chosen = chosen;
    const s = strings();
    this.field = el("ui-text-field", { label: s.t("quickLabel"), placeholder: s.t("quickHint") }, [], {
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

  open(): void {
    if (this.isOpen) return;
    this.isOpen = true;
    this.fresh = true;
    this.picks = [];
    this.shown = null;
    this.enter = null;
    send(setProp(this.field, "value", ""), setProp(this.list, "options", []), setText(this.note, ""), setProp(this.node, "open", true));
    this.typed("");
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
    const s = this.strings();
    send(
      setProp(this.node, "title", s.t("quickTitle")),
      setProp(this.field, "label", s.t("quickLabel")),
      setProp(this.field, "placeholder", s.t("quickHint")),
      setProp(this.list, "label", s.t("quickResults")),
    );
  }

  private typed(query: string): void {
    this.query = query;
    // An `input` for the text Enter was just pressed on (the field echoing it) keeps that Enter.
    if (query !== this.enter) this.enter = null;
    clearTimeout(this.timer);
    const seq = ++this.seq;
    this.timer = setTimeout(() => void this.ask(query, seq), TYPING_PAUSE_MS);
  }

  private async ask(query: string, seq: number): Promise<void> {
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
    else if (more > 0) note = s.plural("moreFiles", more);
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
    const query = typeof value === "string" ? value : this.query;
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
    const pick = bestPick(query, this.picks);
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
