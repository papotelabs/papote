// Rename and code actions as the drawn editor shows them (wiki: Code editor widget, "Extension
// points"): F2 or the menu's "Rename symbol" (the `rename` slot: asked without a name to find the
// symbol, then an input over it, then asked with the name), and quick fixes and refactorings (the
// `actions` slot: a lightbulb in the gutter on the cursor's line, Ctrl+. and the menu's "Quick
// fix…" and "Refactor…" open a list). The edits to the shown file go in as one undo step; those to
// other files reach the view in the `edits` event. Neither in a read-only text. What is asked, and
// how it is read, is refactorItems.ts's and the clients'; a stale answer is never applied (the
// text must be the one it was asked about).

import { isolateHistory } from "@codemirror/commands";
import { Prec, RangeSet, StateEffect, StateField, type Extension, type Text } from "@codemirror/state";
import { EditorView, GutterMarker, ViewPlugin, gutter, keymap, showTooltip, type PluginValue, type Tooltip, type TooltipView, type ViewUpdate } from "@codemirror/view";
import type { CodeActionKind, FileEdit } from "@papote/plugin";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { keyLabel, onMac } from "../plugins/keys";
import type { MenuEntry } from "../ui/lib/contextMenu";
import { Glyph } from "../ui/lib/Icon";
import type { PlaceClient } from "./extensionClient";
import { solidDom } from "./extensionView";
import { isLive } from "./liveView";
import { splitEdits, type CodeAction } from "./refactorItems";
import { t } from "./strings";

type Emit = (name: string, payload: unknown) => void;

/** What F2, Ctrl+. and the menu run; each acts on a view and answers false when the node does not offer its slot (or the text is read-only). */
export interface RefactorActions {
  offers: (name: "rename" | "actions") => boolean;
  /** Rename the symbol at `pos`. */
  rename: (view: EditorView, pos: number) => boolean;
  /** List the actions for the selection (`only`: one kind). */
  actions: (view: EditorView, only?: CodeActionKind) => boolean;
}

const registry = new WeakMap<EditorView, RefactorActions>();

/** The rename and action commands of a drawn editor, or null when it has no extension points. */
export function refactorActionsOf(view: EditorView): RefactorActions | null {
  return registry.get(view) ?? null;
}

/**
 * The menu's items: Rename symbol (F2), Quick fix… (Ctrl .), Refactor…, each when its slot is
 * offered, none in a read-only text. `pos` is where Rename looks (the pointer's, or the cursor).
 */
export function refactorEntries(view: EditorView, pos: number, mac = onMac()): MenuEntry[] {
  const actions = refactorActionsOf(view);
  if (!actions || view.state.readOnly) return [];
  return [
    ...(actions.offers("rename") ? [{ id: "editor.rename", label: t("menu.rename"), keys: keyLabel("F2", mac), run: () => { actions.rename(view, pos); } }] : []),
    ...(actions.offers("actions")
      ? [
          { id: "editor.quick-fix", label: t("menu.quickFix"), keys: keyLabel("Mod+.", mac), run: () => { actions.actions(view, "quickfix"); } },
          { id: "editor.refactor", label: t("menu.refactor"), run: () => { actions.actions(view, "refactor"); } },
        ]
      : []),
  ];
}

/**
 * Puts the edits of a rename or an action in: those to the file `path` (the buffer `doc`) as one
 * undo step, those to the other files in the view's `edits` event. False, and nothing changed, when
 * the text is no longer `doc` or the edits do not fit it (then `error` tells the view why).
 */
export function applyFileEdits(view: EditorView, doc: Text, path: string, edits: readonly FileEdit[], label: string, partial: boolean, emit: Emit): boolean {
  if (!isLive(view) || view.state.doc !== doc) return false;
  const split = splitEdits(doc, path, edits);
  if (!split) {
    emit("error", { code: "bad-edits", message: t("refactor.badEdits") });
    return false;
  }
  if (split.here.length) view.dispatch({ changes: split.here, userEvent: "input.refactor", annotations: isolateHistory.of("full") });
  if (split.others.length || partial) emit("edits", { label, edits: split.others, here: split.here.length > 0, ...(partial ? { partial: true } : {}) });
  return true;
}

/* ---------- A short note near the cursor ---------- */

interface Note {
  pos: number;
  text: string;
}

const setNote = StateEffect.define<Note | null>();

const noteField = StateField.define<Note | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setNote)) return e.value;
    return value && (tr.docChanged || tr.selection) ? null : value;
  },
  provide: (f) => showTooltip.from(f, (n): Tooltip | null => (n
    ? {
        pos: n.pos,
        above: true,
        create: (): TooltipView => {
          const drawn = solidDom("cm-ext-card cm-ext-note-card", () => <p class="cm-ext-sec">{n.text}</p>);
          drawn.dom.setAttribute("role", "status");
          return drawn;
        },
      }
    : null)),
});

/** How long a note stays. */
const NOTE_MS = 3000;

/** Says `text` in a card at `pos` until the cursor moves, the text changes or a few seconds pass. */
export function note(view: EditorView, pos: number, text: string): void {
  if (!isLive(view)) return;
  view.dispatch({ effects: setNote.of({ pos: Math.min(pos, view.state.doc.length), text }) });
  setTimeout(() => {
    if (isLive(view) && view.state.field(noteField, false)?.text === text) view.dispatch({ effects: setNote.of(null) });
  }, NOTE_MS);
}

/** The input over the symbol: where the symbol starts, where it was asked (`pos`), its name, and the text asked about. */
interface RenameState {
  pos: number;
  from: number;
  placeholder: string;
  doc: Text;
}

/* ---------- The list of actions ---------- */

/** The actions listed, where, and the text they were asked about. */
interface ListState {
  pos: number;
  title: string;
  actions: CodeAction[];
  doc: Text;
}

/** The list: ↑ ↓ move, Enter or a click chooses, Esc closes. */
function ActionList(props: { title: string; actions: CodeAction[]; choose: (a: CodeAction) => void; close: () => void }) {
  const keys = (e: KeyboardEvent & { currentTarget: HTMLElement }) => {
    const items = Array.from(e.currentTarget.querySelectorAll("button"));
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      items[(at + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      items[e.key === "Home" ? 0 : items.length - 1]?.focus();
    } else if (e.key === "Escape") {
      e.preventDefault();
      props.close();
    }
  };
  return (
    <fieldset class="m-0 min-inline-0 border-0 p-0" aria-label={props.title} onKeyDown={keys}>
      <p class="cm-ext-defs-head">{props.title}</p>
      <ul class="cm-ext-defs">
        <For each={props.actions}>
          {(a) => (
            <li>
              <button type="button" class="cm-ext-def" onClick={() => { props.choose(a); }}>
                <span>{a.title}</span>
                <span class="cm-ext-from">
                  {a.preferred ? `${t("actions.preferred")} · ` : ""}
                  {a.kind ? t(`actions.kind.${a.kind}`) : a.plugin}
                </span>
              </button>
            </li>
          )}
        </For>
      </ul>
    </fieldset>
  );
}

/* ---------- The lightbulb ---------- */

/** The actions known for the cursor's line, and where: the bulb stands on the line starting at `line`. */
interface Bulb {
  line: number;
  pos: number;
  actions: CodeAction[];
  doc: Text;
}

const setBulb = StateEffect.define<Bulb | null>();

const bulbField = StateField.define<Bulb | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setBulb)) return e.value;
    if (!value) return null;
    if (tr.docChanged) return null;
    // The cursor left the line: those actions were about another one.
    return tr.selection && tr.state.doc.lineAt(tr.state.selection.main.head).from !== value.line ? null : value;
  },
});

const bulbIcons = new WeakMap<HTMLElement, () => void>();

/** The lightbulb: a button in the gutter; pressing it lists the actions. `open` null: the empty spacer. */
class BulbMarker extends GutterMarker {
  constructor(private readonly open: ((view: EditorView) => void) | null, readonly count: number) {
    super();
  }
  override eq(o: BulbMarker): boolean {
    return o.count === this.count && (o.open === null) === (this.open === null);
  }
  override toDOM(view: EditorView): Node {
    const el = document.createElement("button");
    el.type = "button";
    el.className = "cm-bulb";
    el.tabIndex = -1;
    const open = this.open;
    if (open === null) {
      el.setAttribute("aria-hidden", "true");
      el.style.visibility = "hidden";
    } else {
      el.title = t("actions.bulb");
      el.setAttribute("aria-label", t("actions.bulb"));
      el.setAttribute("aria-haspopup", "listbox");
      // Pressing must not take the focus from the text: the list is the cursor's.
      el.addEventListener("mousedown", (e) => { e.preventDefault(); });
      el.addEventListener("click", () => { open(view); });
    }
    bulbIcons.set(el, render(() => <Glyph name="lightbulb" />, el));
    return el;
  }
  override destroy(dom: Node): void {
    if (dom instanceof HTMLElement) bulbIcons.get(dom)?.();
  }
}

/** Pause after the cursor rests before the actions are asked, in milliseconds. */
export const BULB_MS = 400;

/** Asks the `actions` slot when the cursor rests, and tells the view: the bulb. */
class BulbAsker implements PluginValue {
  private seq = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly view: EditorView, private readonly client: PlaceClient) {}

  private cancel(): void {
    this.seq++;
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }

  private ask(): void {
    const view = this.view;
    if (!isLive(view) || view.state.readOnly || !view.hasFocus || !this.client.slotId("actions")) return;
    const mine = ++this.seq;
    const doc = view.state.doc;
    const { from, to, head } = view.state.selection.main;
    void this.client.actions({ from, to }).then((actions) => {
      if (mine !== this.seq || !isLive(view) || view.state.doc !== doc || view.state.selection.main.head !== head) return;
      const shown = view.state.field(bulbField);
      if (!actions?.length) {
        if (shown) view.dispatch({ effects: setBulb.of(null) });
        return;
      }
      view.dispatch({ effects: setBulb.of({ line: doc.lineAt(head).from, pos: head, actions, doc }) });
    });
  }

  update(u: ViewUpdate): void {
    if (u.state.readOnly || !(u.docChanged || u.selectionSet || u.focusChanged)) return;
    this.cancel();
    if (!u.view.hasFocus) return;
    this.timer = setTimeout(() => { this.timer = null; this.ask(); }, BULB_MS);
  }

  destroy(): void {
    this.cancel();
  }
}

/* ---------- The extension ---------- */

/** The rename and code actions of one drawn editor: `client` asks, `emit` tells the view (`edits`, `error`). */
export function codeRefactor(client: PlaceClient, emit: Emit): Extension {
  const setRename = StateEffect.define<RenameState | null>();
  const setList = StateEffect.define<ListState | null>();

  /* Rename */

  const runRename = (view: EditorView, at: RenameState, name: string): void => {
    void client.rename(at.pos, name).then((answer) => {
      if (!answer || !isLive(view) || view.state.doc !== at.doc) return;
      if (!answer.edits) {
        note(view, at.pos, t("rename.nothing"));
        return;
      }
      applyFileEdits(view, at.doc, client.path, answer.edits.edits, t("rename.done", { name }), answer.edits.partial, emit);
    });
  };

  const renameTooltip = (at: RenameState): Tooltip => ({
    pos: at.from,
    above: true,
    create: (view): TooltipView => {
      const dom = document.createElement("form");
      dom.className = "cm-ext-card cm-rename";
      dom.setAttribute("role", "group");
      dom.setAttribute("aria-label", t("menu.rename"));
      const input = document.createElement("input");
      input.type = "text";
      input.className = "cm-rename-input";
      input.value = at.placeholder;
      input.spellcheck = false;
      input.autocomplete = "off";
      input.setAttribute("aria-label", t("rename.label", { name: at.placeholder }));
      const hint = document.createElement("span");
      hint.className = "cm-ext-from cm-rename-hint";
      hint.textContent = t("rename.hint");
      dom.append(input, hint);
      let done = false;
      const close = (): boolean => {
        if (done) return false;
        done = true;
        if (isLive(view)) view.dispatch({ effects: setRename.of(null) });
        return true;
      };
      dom.addEventListener("submit", (e) => { e.preventDefault(); });
      input.addEventListener("keydown", (e) => {
        if (e.isComposing) return;
        if (e.key === "Enter") {
          e.preventDefault();
          e.stopPropagation();
          const name = input.value.trim();
          if (!close()) return;
          view.focus();
          if (name !== "" && name !== at.placeholder) runRename(view, at, name);
        } else if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          if (close()) view.focus();
        }
      });
      input.addEventListener("blur", () => { close(); });
      return {
        dom,
        mount: () => {
          input.focus();
          input.select();
        },
      };
    },
  });

  const renameField = StateField.define<RenameState | null>({
    create: () => null,
    update(value, tr) {
      for (const e of tr.effects) if (e.is(setRename)) return e.value;
      return value && tr.docChanged ? null : value;
    },
    provide: (f) => showTooltip.from(f, (v) => (v ? renameTooltip(v) : null)),
  });

  /** F2 or the menu: prepare, then the input over the symbol; "Nothing to rename here" when there is none. */
  const startRename = (view: EditorView, pos: number): boolean => {
    if (view.state.readOnly || !client.slotId("rename")) return false;
    const doc = view.state.doc;
    void client.prepareRename(pos).then((answer) => {
      if (!answer || !isLive(view) || view.state.doc !== doc) return;
      if (!answer.place) {
        note(view, pos, t("rename.none"));
        return;
      }
      view.dispatch({ effects: setRename.of({ pos, from: answer.place.from, placeholder: answer.place.placeholder, doc }) });
    });
    return true;
  };

  /* The list */

  const closeList = (view: EditorView): void => {
    if (isLive(view)) view.dispatch({ effects: setList.of(null) });
    view.focus();
  };

  const choose = (view: EditorView, list: ListState, action: CodeAction): void => {
    closeList(view);
    applyFileEdits(view, list.doc, client.path, action.edits, action.title, false, emit);
  };

  const listField = StateField.define<ListState | null>({
    create: () => null,
    update(value, tr) {
      for (const e of tr.effects) if (e.is(setList)) return e.value;
      return value && (tr.docChanged || tr.selection) ? null : value;
    },
    provide: (f) => showTooltip.from(f, (list): Tooltip | null => (list
      ? {
          pos: list.pos,
          above: false,
          create: (view): TooltipView => {
            const drawn = solidDom("cm-ext-card", () => <ActionList title={list.title} actions={list.actions} choose={(a) => { choose(view, list, a); }} close={() => { closeList(view); }} />);
            return { ...drawn, mount: () => { drawn.dom.querySelector("button")?.focus(); } };
          },
        }
      : null)),
  });

  const titleOf = (only: CodeActionKind | undefined): string => (only === "quickfix" ? t("actions.quickFix") : only === "refactor" ? t("actions.refactor") : t("actions.list"));

  /** Ctrl+., the menu: ask for the selection's actions and list them; "No quick fix…" when there are none. */
  const startActions = (view: EditorView, only?: CodeActionKind): boolean => {
    if (view.state.readOnly || !client.slotId("actions")) return false;
    const doc = view.state.doc;
    const { from, to, head } = view.state.selection.main;
    void client.actions({ from, to }, only).then((actions) => {
      if (!actions || !isLive(view) || view.state.doc !== doc) return;
      if (!actions.length) {
        note(view, head, t("actions.none"));
        return;
      }
      view.dispatch({ effects: setList.of({ pos: head, title: titleOf(only), actions, doc }) });
    });
    return true;
  };

  /** The bulb pressed: the actions already known for the line. */
  const openBulb = (view: EditorView): void => {
    const bulb = view.state.field(bulbField);
    if (!bulb || view.state.doc !== bulb.doc) return;
    view.dispatch({ effects: setList.of({ pos: bulb.pos, title: titleOf(undefined), actions: bulb.actions, doc: bulb.doc }) });
  };

  const actions: RefactorActions = {
    offers: (name) => client.slotId(name) !== null,
    rename: startRename,
    actions: startActions,
  };
  const register = ViewPlugin.define((view) => {
    registry.set(view, actions);
    return { destroy: () => { registry.delete(view); } };
  });

  const bulbGutter = gutter({
    class: "cm-bulb-gutter",
    markers: (view) => {
      const bulb = view.state.field(bulbField);
      return bulb ? RangeSet.of([new BulbMarker(openBulb, bulb.actions.length).range(bulb.line)]) : RangeSet.empty;
    },
    initialSpacer: () => new BulbMarker(null, 0),
  });

  return [
    bulbField,
    noteField,
    renameField,
    listField,
    register,
    ViewPlugin.define((view) => new BulbAsker(view, client)),
    // Only when the node asks for the slot: a gutter column is not drawn for nothing.
    client.slotId("actions") ? Prec.highest(bulbGutter) : [],
    Prec.high(keymap.of([
      { key: "F2", preventDefault: true, run: (view) => startRename(view, view.state.selection.main.head) },
      { key: "Mod-.", preventDefault: true, run: (view) => startActions(view) },
      {
        key: "Escape",
        run: (view) => {
          if (view.state.field(noteField) === null) return false;
          view.dispatch({ effects: setNote.of(null) });
          return true;
        },
      },
    ])),
    refactorLook,
  ];
}

/** The look of the rename input and the lightbulb (the list and the cards are extensionLook's). */
const refactorLook = EditorView.theme({
  ".cm-rename": { display: "flex", alignItems: "center", gap: "var(--space-2)", padding: "var(--space-2) var(--space-3)", inlineSize: "min(24rem, 80vw)" },
  ".cm-rename-input": {
    flex: "1", minInlineSize: "0", padding: "0.15rem 0.4rem", border: "1px solid var(--border-strong)", borderRadius: "var(--radius-sm)",
    background: "var(--surface-2)", color: "var(--text)", fontFamily: "var(--font-mono)", fontSize: "0.8rem",
  },
  ".cm-rename-input:focus-visible": { outline: "2px solid var(--accent)", outlineOffset: "1px" },
  ".cm-rename-hint": { marginInlineStart: "0", fontWeight: "400" },
  ".cm-ext-note-card": { inlineSize: "auto", maxInlineSize: "min(24rem, 80vw)" },
  ".cm-bulb-gutter .cm-gutterElement": { display: "flex", alignItems: "center", justifyContent: "center", paddingInline: "2px" },
  ".cm-bulb": {
    display: "inline-grid", placeItems: "center", inlineSize: "0.95rem", blockSize: "0.95rem", border: "0", borderRadius: "3px",
    padding: "0", background: "none", color: "var(--pending-text)", cursor: "pointer",
  },
  ".cm-bulb:hover": { backgroundColor: "var(--surface-2)" },
  ".cm-bulb svg": { inlineSize: "0.8rem", blockSize: "0.8rem" },
});
