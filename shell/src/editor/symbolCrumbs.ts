// The breadcrumbs: a strip above the text with the symbols the cursor is in (outermost first), each
// crumb a button that lists the symbols beside it; choosing one puts the cursor on it. Shown while
// the file has symbols; a document's editor only (codeSymbols.ts). ← → move among the crumbs, ↓ or a
// press opens the list, ↑ ↓ move in it, Esc closes it.

import { showPanel, type EditorView, type Panel, type PanelConstructor, type ViewUpdate } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { extensionField, symbolsOf } from "./extensionField";
import type { SymbolMark } from "./extensionItems";
import { t } from "./strings";
import { arrowFocus, badge, jumpToSymbol, symbolName } from "./symbolParts";
import { crumbsAt } from "./symbolsModel";

/** The strip above the text: the symbols the cursor is in, each a button that lists its siblings. */
class Crumbs implements Panel {
  readonly dom: HTMLElement;
  readonly top = true;
  private menu: HTMLElement | null = null;
  private readonly outside = (e: MouseEvent) => { if (this.menu && e.target instanceof Node && !this.dom.contains(e.target)) this.closeMenu(false); };

  constructor(private readonly view: EditorView, private readonly path: string) {
    this.dom = document.createElement("nav");
    this.dom.className = "cm-crumbs";
    this.dom.setAttribute("aria-label", t("symbols.crumbs", { path }));
    this.draw();
  }

  private closeMenu(focus: boolean): void {
    const menu = this.menu;
    if (!menu) return;
    this.menu = null;
    document.removeEventListener("mousedown", this.outside, true);
    const owner = this.dom.querySelector<HTMLElement>("[aria-expanded=\"true\"]");
    owner?.setAttribute("aria-expanded", "false");
    menu.remove();
    if (focus) owner?.focus();
  }

  private openMenu(button: HTMLElement, siblings: readonly SymbolMark[], current: SymbolMark): void {
    this.closeMenu(false);
    button.setAttribute("aria-expanded", "true");
    const list = document.createElement("ul");
    list.className = "cm-crumb-menu";
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-label", t("symbols.crumbSiblings", { name: current.name }));
    list.style.insetInlineStart = `${button.offsetLeft}px`;
    const options: HTMLElement[] = [];
    for (const s of siblings) {
      const li = document.createElement("li");
      li.setAttribute("role", "none");
      const option = document.createElement("button");
      option.type = "button";
      option.className = "cm-crumb-option";
      option.setAttribute("role", "option");
      option.setAttribute("aria-selected", String(s === current));
      option.setAttribute("aria-label", symbolName(s.name, s.kind, []));
      const name = document.createElement("span");
      name.textContent = s.name;
      option.append(badge(s.kind), name);
      option.addEventListener("click", () => { this.closeMenu(false); jumpToSymbol(this.view, s); });
      li.append(option);
      list.append(li);
      options.push(option);
    }
    list.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        this.closeMenu(true);
      } else arrowFocus(e, options, { next: "ArrowDown", previous: "ArrowUp" });
    });
    this.menu = list;
    this.dom.append(list);
    document.addEventListener("mousedown", this.outside, true);
    (options[siblings.indexOf(current)] ?? options[0])?.focus();
  }

  private draw(): void {
    this.closeMenu(false);
    const state = this.view.state;
    const crumbs = crumbsAt(symbolsOf(state), state.selection.main.head);
    const buttons: HTMLElement[] = [];
    const parts: Node[] = [];
    crumbs.forEach((c, i) => {
      if (i > 0) {
        const sep = document.createElement("span");
        sep.className = "cm-crumb-sep";
        sep.setAttribute("aria-hidden", "true");
        sep.textContent = "›";
        parts.push(sep);
      }
      const b = document.createElement("button");
      b.type = "button";
      b.className = "cm-crumb";
      b.setAttribute("aria-haspopup", "listbox");
      b.setAttribute("aria-expanded", "false");
      b.setAttribute("aria-label", symbolName(c.mark.name, c.mark.kind, crumbs.slice(0, i).map((p) => p.mark.name)));
      const name = document.createElement("span");
      name.textContent = c.mark.name;
      b.append(badge(c.mark.kind), name);
      b.addEventListener("click", () => {
        if (b.getAttribute("aria-expanded") === "true") this.closeMenu(true);
        else this.openMenu(b, c.siblings, c.mark);
      });
      b.addEventListener("keydown", (e) => {
        if (e.key === "ArrowDown" && b.getAttribute("aria-expanded") !== "true") {
          e.preventDefault();
          this.openMenu(b, c.siblings, c.mark);
        } else if (e.key === "Escape") {
          e.preventDefault();
          this.view.focus();
        } else arrowFocus(e, buttons, { next: "ArrowRight", previous: "ArrowLeft" });
      });
      buttons.push(b);
      parts.push(b);
    });
    if (!crumbs.length) {
      const file = document.createElement("span");
      file.className = "cm-crumb-file";
      file.textContent = this.path.slice(this.path.lastIndexOf("/") + 1);
      parts.push(file);
    }
    this.dom.replaceChildren(...parts);
  }

  update(u: ViewUpdate): void {
    if (u.docChanged || u.selectionSet || symbolsOf(u.state) !== symbolsOf(u.startState)) this.draw();
  }

  destroy(): void {
    this.closeMenu(false);
  }
}

/** The strip for the file at `path`, shown while it has symbols. */
export function breadcrumbs(path: string): Extension {
  // One constructor for the extension: CodeMirror keeps a panel while its constructor is the same.
  const make: PanelConstructor = (view) => new Crumbs(view, path);
  return showPanel.compute([extensionField], (state) => (symbolsOf(state).length ? make : null));
}
