// Go to symbol in file (Ctrl+Shift+O): a filter and the file's symbols under it in a strip above the
// text; ↑ ↓ (and PageUp, PageDown) move among the matches and the text scrolls to the active one
// without moving the cursor, Enter puts the cursor on it, Esc (or leaving the filter) puts the
// scroll back where it was. A document's editor only (codeSymbols.ts).

import { StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, showPanel, type Panel } from "@codemirror/view";
import { symbolsOf } from "./extensionField";
import { isLive } from "./liveView";
import { t } from "./strings";
import { badge, jumpToSymbol, symbolName } from "./symbolParts";
import { filterSymbols, flatten, type FlatSymbol } from "./symbolsModel";

interface Pick {
  create: (view: EditorView) => Panel;
  /** The position the list is previewing, or null. */
  preview: number | null;
}

const setPick = StateEffect.define<Pick | null>();
const setPreview = StateEffect.define<number | null>();
const previewLine = Decoration.line({ class: "cm-sym-preview" });

/** The list open, if any: its panel, and the line previewed. */
export const pickField = StateField.define<Pick | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) {
      if (e.is(setPick)) return e.value;
      if (e.is(setPreview) && value) value = { ...value, preview: e.value };
    }
    return value;
  },
  provide: (f) => [
    showPanel.from(f, (v) => (v ? v.create : null)),
    EditorView.decorations.compute([f], (state) => {
      const at = state.field(f)?.preview ?? null;
      return at === null || at > state.doc.length ? Decoration.none : Decoration.set([previewLine.range(state.doc.lineAt(at).from)]);
    }),
  ],
});

/** How many rows PageUp and PageDown move in the list. */
const PAGE = 8;

let pickers = 0;

/** The list: a filter, the symbols that match, the view previewing the active one. */
class Picker implements Panel {
  readonly dom: HTMLElement;
  readonly top = true;
  private readonly input: HTMLInputElement;
  private readonly list: HTMLUListElement;
  private readonly all: FlatSymbol[];
  private shown: FlatSymbol[] = [];
  private active = 0;
  private closed = false;
  private readonly origin: { top: number; left: number };
  private readonly id = `cm-sympick-${++pickers}`;

  constructor(private readonly view: EditorView, path: string) {
    this.all = flatten(symbolsOf(view.state));
    this.origin = { top: view.scrollDOM.scrollTop, left: view.scrollDOM.scrollLeft };
    this.dom = document.createElement("div");
    this.dom.className = "cm-sympick";
    this.dom.setAttribute("role", "dialog");
    this.dom.setAttribute("aria-label", t("symbols.pick", { path }));
    this.input = document.createElement("input");
    this.input.type = "text";
    this.input.className = "cm-sympick-input";
    this.input.placeholder = t("symbols.filter");
    this.input.spellcheck = false;
    this.input.autocomplete = "off";
    this.input.setAttribute("role", "combobox");
    this.input.setAttribute("aria-autocomplete", "list");
    this.input.setAttribute("aria-expanded", "true");
    this.input.setAttribute("aria-controls", `${this.id}-list`);
    this.input.setAttribute("aria-label", t("symbols.filter"));
    this.list = document.createElement("ul");
    this.list.className = "cm-sympick-list";
    this.list.id = `${this.id}-list`;
    this.list.setAttribute("role", "listbox");
    this.list.setAttribute("aria-label", t("symbols.list"));
    // Pressing a row must not take the focus from the filter.
    this.list.addEventListener("mousedown", (e) => { e.preventDefault(); });
    const hint = document.createElement("span");
    hint.className = "cm-sympick-hint";
    hint.textContent = t("symbols.hint");
    this.dom.append(this.input, hint, this.list);
    this.input.addEventListener("input", () => { this.filter(true); });
    this.input.addEventListener("keydown", (e) => { this.keys(e); });
    this.input.addEventListener("blur", () => { this.close(true, false); });
    // Not previewed yet: a panel is made inside a view update, where nothing may be dispatched.
    this.filter(false);
  }

  mount(): void {
    this.input.focus();
  }

  private filter(preview: boolean): void {
    this.shown = filterSymbols(this.all, this.input.value);
    this.active = 0;
    this.draw();
    if (preview) this.preview();
  }

  private draw(): void {
    const rows = this.shown.map((f, i) => {
      const li = document.createElement("li");
      li.id = `${this.id}-${i}`;
      li.className = "cm-sympick-row";
      li.setAttribute("role", "option");
      li.setAttribute("aria-selected", String(i === this.active));
      li.setAttribute("aria-label", symbolName(f.mark.name, f.mark.kind, f.parents));
      li.style.paddingInlineStart = `calc(var(--space-2) + ${Math.min(f.depth, 6)} * 0.75rem)`;
      const name = document.createElement("span");
      name.className = "cm-sympick-name";
      name.textContent = f.mark.name;
      li.append(badge(f.mark.kind), name);
      if (f.mark.detail) {
        const detail = document.createElement("span");
        detail.className = "cm-sympick-detail";
        detail.textContent = f.mark.detail;
        li.append(detail);
      }
      if (f.parents.length) {
        const where = document.createElement("span");
        where.className = "cm-ext-from";
        where.textContent = f.parents.join(" › ");
        li.append(where);
      }
      li.addEventListener("click", () => { this.choose(f); });
      return li;
    });
    if (!rows.length) {
      const none = document.createElement("li");
      none.className = "cm-sympick-none";
      none.setAttribute("role", "status");
      none.textContent = t("symbols.none");
      rows.push(none);
    }
    this.list.replaceChildren(...rows);
    this.input.setAttribute("aria-activedescendant", this.shown.length ? `${this.id}-${this.active}` : "");
    this.reveal();
  }

  private reveal(): void {
    const row = this.list.children[this.active];
    if (row instanceof HTMLElement && typeof row.scrollIntoView === "function") row.scrollIntoView({ block: "nearest" });
  }

  /** Moves the active row, and shows its symbol without moving the cursor. */
  private move(to: number): void {
    if (!this.shown.length) return;
    const next = Math.max(0, Math.min(this.shown.length - 1, to));
    const rows = this.list.children;
    rows[this.active]?.setAttribute("aria-selected", "false");
    this.active = next;
    rows[next]?.setAttribute("aria-selected", "true");
    this.input.setAttribute("aria-activedescendant", `${this.id}-${next}`);
    this.reveal();
    this.preview();
  }

  private preview(): void {
    const view = this.view;
    const at = this.shown[this.active]?.mark.selFrom;
    if (!isLive(view) || this.closed) return;
    if (at === undefined) {
      this.restore();
      return;
    }
    const pos = Math.min(at, view.state.doc.length);
    view.dispatch({ effects: [EditorView.scrollIntoView(pos, { y: "center" }), setPreview.of(pos)] });
  }

  private restore(): void {
    const view = this.view;
    if (!isLive(view)) return;
    view.scrollDOM.scrollTop = this.origin.top;
    view.scrollDOM.scrollLeft = this.origin.left;
  }

  private keys(e: KeyboardEvent): void {
    if (e.isComposing) return;
    const step: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, PageDown: PAGE, PageUp: -PAGE };
    const by = step[e.key];
    if (by !== undefined) {
      e.preventDefault();
      this.move(this.active + by);
    } else if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      const f = this.shown[this.active];
      if (f) this.choose(f);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      this.close(true, true);
    }
  }

  private choose(f: FlatSymbol): void {
    this.close(false, false);
    jumpToSymbol(this.view, f.mark);
  }

  /** Closes the list once; `restore` puts the scroll back where it was, `focus` gives the text the focus. */
  private close(restore: boolean, focus: boolean): void {
    if (this.closed) return;
    this.closed = true;
    const view = this.view;
    if (!isLive(view)) return;
    view.dispatch({ effects: setPick.of(null) });
    if (restore) this.restore();
    if (focus) view.focus();
  }

  destroy(): void {
    this.closed = true;
  }
}

/** Opens Go to symbol in file; false when the file has no symbols (the key is left to others). */
export function openSymbolPicker(view: EditorView, path: string): boolean {
  if (!isLive(view) || !symbolsOf(view.state).length) return false;
  if (view.state.field(pickField, false) === undefined) return false;
  if (view.state.field(pickField)) return true;
  view.dispatch({ effects: setPick.of({ create: (v) => new Picker(v, path), preview: null }) });
  return true;
}
