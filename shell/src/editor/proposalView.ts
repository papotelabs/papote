// How an inline proposal is drawn in the editor (wiki: Code editor widget, "Inline proposals";
// mockups files/agent-files.html's `.proposal` and dev/dev-editor.html's `.iprop`, `.pdel`,
// `.padd`): a head line above its first changed line with its label, **Accept** and **Reject**
// (**Dismiss** and "Out of date" once stale), kept in sight however long the lines are (pinHeads);
// the lines it changes struck through, and the lines
// they become shown under them, highlighted, not in the buffer. Mod+Enter accepts the proposal the
// cursor is on, Mod+Shift+Enter rejects (or dismisses) it. Drawn from the document's own field
// (proposals.ts): `@codemirror/merge`'s unified view would need the buffer to hold the new text.

import type { EditorState, Extension, Range } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type KeyBinding, type ViewUpdate } from "@codemirror/view";
import { buttonClass } from "../ui/lib/Button";
import { proposalAt, proposalField, proposalsOf, type Proposal } from "./proposals";
import { t } from "./strings";

export type Settle = (id: string, action: "accept" | "reject" | "dismiss") => void;

function button(text: string, tone: "primary" | "neutral", onPress: () => void, emphasis?: "low"): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = buttonClass(tone, emphasis);
  b.textContent = text;
  b.addEventListener("click", (e) => {
    e.preventDefault();
    onPress();
  });
  return b;
}

/**
 * The head: label, and Accept / Reject, or "Out of date" and Dismiss. Its box is the block widget:
 * CodeMirror takes a block widget's height from its box and leaves a margin out, which put the
 * line numbers out of step with their lines, so the space above the head is the box's padding.
 */
class HeadWidget extends WidgetType {
  constructor(readonly id: string, readonly label: string, readonly stale: boolean, readonly settle: Settle) {
    super();
  }

  override eq(other: HeadWidget): boolean {
    return other.id === this.id && other.label === this.label && other.stale === this.stale;
  }

  toDOM(): HTMLElement {
    const box = document.createElement("div");
    box.className = "cm-proposal-headBox";
    const head = box.appendChild(document.createElement("div"));
    head.className = this.stale ? "cm-proposal-head cm-proposal-stale" : "cm-proposal-head";
    head.setAttribute("role", "group");
    head.setAttribute("aria-label", t("proposal.region", { label: this.label }));
    head.dataset.proposal = this.id;
    head.dataset.stale = String(this.stale);
    const label = head.appendChild(document.createElement("span"));
    label.className = "cm-proposal-label";
    label.textContent = this.label;
    if (this.stale) {
      const note = head.appendChild(document.createElement("span"));
      note.className = "cm-proposal-note";
      note.textContent = t("proposal.stale");
      head.appendChild(button(t("proposal.dismiss"), "neutral", () => { this.settle(this.id, "dismiss"); }));
    } else {
      head.appendChild(button(t("proposal.accept"), "primary", () => { this.settle(this.id, "accept"); }));
      head.appendChild(button(t("proposal.reject"), "neutral", () => { this.settle(this.id, "reject"); }));
    }
    return box;
  }

  override ignoreEvent(): boolean {
    return true;
  }
}

/** The lines a proposal's change becomes, under the lines it strikes; the space under them is its box's padding, as the head's. */
class AddedWidget extends WidgetType {
  constructor(readonly text: string) {
    super();
  }

  override eq(other: AddedWidget): boolean {
    return other.text === this.text;
  }

  toDOM(): HTMLElement {
    const box = document.createElement("div");
    box.className = "cm-proposal-addBox";
    const added = box.appendChild(document.createElement("div"));
    added.className = "cm-proposal-add";
    added.setAttribute("aria-label", t("proposal.added"));
    for (const line of this.text.split("\n")) {
      const row = added.appendChild(document.createElement("div"));
      row.className = "cm-proposal-addLine";
      row.appendChild(document.createElement("ins")).textContent = line === "" ? "​" : line;
    }
    return box;
  }

  override ignoreEvent(): boolean {
    return true;
  }
}

const struckLine = Decoration.line({ class: "cm-proposal-delLine" });
const struckText = Decoration.mark({ tagName: "del", class: "cm-proposal-del" });

/** One group of a proposal's changes: the old lines they touch, and what those lines become. */
interface Group {
  fromLine: number;
  toLine: number;
  /** Old offsets, ascending, and their insertions. */
  changes: { from: number; to: number; insert: string }[];
}

function groupsOf(p: Proposal, state: EditorState): Group[] {
  const groups: Group[] = [];
  p.changes?.iterChanges((fromA, toA, _fromB, _toB, inserted) => {
    const fromLine = state.doc.lineAt(fromA).number;
    const toLine = state.doc.lineAt(toA).number;
    const last = groups.at(-1);
    const change = { from: fromA, to: toA, insert: inserted.toString() };
    if (last && fromLine <= last.toLine) {
      last.toLine = Math.max(last.toLine, toLine);
      last.changes.push(change);
    } else groups.push({ fromLine, toLine, changes: [change] });
  });
  return groups;
}

/** Whether `g` only puts whole new lines in before a line (nothing is struck), and the text it puts in. */
function addedLines(g: Group, firstFrom: number): string | null {
  const only = g.changes.length === 1 ? g.changes[0] : undefined;
  if (only && only.from === only.to && only.from === firstFrom && only.insert.endsWith("\n")) return only.insert.slice(0, -1);
  return null;
}

/** The decorations of one group of changed lines: the old text struck, the new text under it. */
function groupDecorations(state: EditorState, g: Group, out: Range<Decoration>[]): void {
  const first = state.doc.line(g.fromLine);
  const last = state.doc.line(g.toLine);
  // Whole new lines put in before a line: nothing is struck.
  const added = addedLines(g, first.from);
  if (added !== null) {
    out.push(Decoration.widget({ widget: new AddedWidget(added), block: true, side: -1 }).range(first.from));
    return;
  }
  let text = "";
  let at = first.from;
  for (const c of g.changes) {
    text += state.doc.sliceString(at, c.from) + c.insert;
    at = c.to;
    if (c.to > c.from) out.push(struckText.range(c.from, c.to));
  }
  text += state.doc.sliceString(at, last.to);
  for (let n = g.fromLine; n <= g.toLine; n++) out.push(struckLine.range(state.doc.line(n).from));
  out.push(Decoration.widget({ widget: new AddedWidget(text), block: true, side: 1 }).range(last.to));
}

function decorate(state: EditorState, settle: Settle): DecorationSet {
  const out: Range<Decoration>[] = [];
  for (const p of proposalsOf(state)) {
    out.push(Decoration.widget({ widget: new HeadWidget(p.id, p.label, p.changes === null, settle), block: true, side: -2 }).range(p.at));
    for (const g of groupsOf(p, state)) groupDecorations(state, g, out);
  }
  return Decoration.set(out, true);
}

/**
 * Where the text shows in the scroller: after the gutters (`start`), `size` wide, and how wide the
 * scroller's own vertical scroll bar is beside it (`bar`, 0 without one); all in CSS pixels.
 */
export interface Band {
  start: number;
  size: number;
  bar: number;
}

/**
 * The band of a scroller `scrollerWidth` wide (its client width; `outerWidth` with its scroll bar)
 * whose gutters, all at the inline start, are `gutterWidths` wide.
 */
export function visibleBand(scrollerWidth: number, gutterWidths: readonly number[], outerWidth = scrollerWidth): Band {
  const start = gutterWidths.reduce((sum, w) => sum + w, 0);
  return { start, size: Math.max(0, scrollerWidth - start), bar: Math.max(0, outerWidth - scrollerWidth) };
}

/** The band's custom properties and the value of each; "" for one to take away. */
function bandProperties(band: Band): [name: string, value: string][] {
  return [
    ["--cm-proposal-start", `${String(band.start)}px`],
    ["--cm-proposal-inline", band.size > 0 ? `${String(band.size)}px` : ""],
    ["--cm-proposal-bar", `${String(band.bar)}px`],
  ];
}

/**
 * The band as the head's CSS reads it; a scroller not laid out yet (no size) leaves the head as
 * wide as the text. False when it is the band already written.
 */
function writeBand(scroller: HTMLElement, band: Band): boolean {
  let changed = false;
  for (const [name, value] of bandProperties(band)) {
    if (scroller.style.getPropertyValue(name) === value) continue;
    changed = true;
    if (value) scroller.style.setProperty(name, value);
    else scroller.style.removeProperty(name);
  }
  return changed;
}

/**
 * Tells CodeMirror the heads may have a new height: in a narrower band their buttons wrap under
 * the label. It reads a block widget's height again only once its content was redrawn, changed
 * height as a whole (never, in a file shorter than the editor) or was mutated; a custom property
 * of the scroller is none of these, so the line numbers kept the old height's place. Each head's
 * box notes the band it is laid out in: a mutation of the content, which the editor measures after.
 */
function noteBand(view: EditorView, band: Band): void {
  const note = `${String(band.start)} ${String(band.size)} ${String(band.bar)}`;
  for (const box of view.contentDOM.querySelectorAll<HTMLElement>(".cm-proposal-headBox")) {
    if (box.dataset.band !== note) box.dataset.band = note;
  }
}

/**
 * Keeps the heads in sight. A head is a block widget, so as wide as the longest line: without
 * line wrapping its Accept and Reject were out of the window. It sticks to the scroller's inline
 * start instead, after the gutters, as wide as the text's visible part (`look` reads the custom
 * properties), measured again when the editor, its gutters or the proposals change.
 */
const pinHeads = ViewPlugin.fromClass(class {
  private readonly request = {
    key: "proposal-band",
    read: (view: EditorView): Band => visibleBand(
      view.scrollDOM.clientWidth,
      Array.from(view.scrollDOM.querySelectorAll<HTMLElement>(".cm-gutters"), (g) => g.offsetWidth),
      view.scrollDOM.offsetWidth,
    ),
    write: (band: Band, view: EditorView): void => {
      writeBand(view.scrollDOM, band);
      noteBand(view, band);
    },
  };

  constructor(view: EditorView) {
    if (proposalsOf(view.state).length > 0) view.requestMeasure(this.request);
  }

  update(u: ViewUpdate): void {
    const list = proposalsOf(u.state);
    if (list.length > 0 && (u.geometryChanged || list !== proposalsOf(u.startState))) u.view.requestMeasure(this.request);
  }
});

/**
 * The editor's last 0.6rem, where the change map and the find bar's marks are drawn over the
 * scroll bar's track (look.ts: CMAP, FSCROLL). Without a scroll bar that is over the text's end.
 */
const TRACK_MARKS = "0.6rem";

const look = EditorView.theme({
  // The widgets' boxes: the space around a head and the added lines is padding (see HeadWidget).
  ".cm-proposal-headBox": { paddingBlockStart: "var(--space-1)" },
  ".cm-proposal-addBox": { paddingBlockEnd: "var(--space-1)" },
  ".cm-proposal-head": {
    display: "flex", flexWrap: "wrap", alignItems: "center", gap: "var(--space-1) var(--space-2)",
    padding: "0.25rem var(--space-2)", fontFamily: "var(--font-sans)", fontSize: "0.75rem",
    // Its buttons stay clear of the track's marks, less what the scroll bar already keeps free.
    paddingInlineEnd: `max(var(--space-2), calc(${TRACK_MARKS} + var(--space-1) - var(--cm-proposal-bar, 0px)))`,
    color: "var(--accent-text)", backgroundColor: "var(--accent-soft)", borderInlineStart: "3px solid var(--accent)",
    borderRadius: "var(--radius-sm) var(--radius-sm) 0 0",
    // Pinned to the text's visible part (pinHeads); its buttons wrap under the label when that is narrow.
    position: "sticky", insetInlineStart: "var(--cm-proposal-start, 0px)", boxSizing: "border-box",
    inlineSize: "var(--cm-proposal-inline, 100%)", maxInlineSize: "100%",
  },
  ".cm-proposal-label": { fontWeight: "600", marginInlineEnd: "auto", minInlineSize: "0", overflowWrap: "anywhere", whiteSpace: "normal" },
  ".cm-proposal-stale": { color: "var(--muted)", backgroundColor: "var(--surface-2)", borderInlineStartColor: "var(--border-strong)" },
  ".cm-proposal-stale .cm-proposal-label": { textDecoration: "line-through" },
  ".cm-proposal-note": { fontWeight: "600", color: "var(--pending-text)" },
  ".cm-proposal-delLine": { backgroundColor: "var(--bad-bg)", boxShadow: "inset 3px 0 0 var(--bad-text)" },
  ".cm-proposal-delLine, .cm-proposal-del": { textDecoration: "line-through", textDecorationColor: "var(--bad-text)" },
  ".cm-proposal-del": { color: "var(--bad-text)" },
  ".cm-proposal-add": { backgroundColor: "var(--accent-soft)", boxShadow: "inset 3px 0 0 var(--accent)" },
  ".cm-proposal-addLine": { paddingInline: "6px 2px", whiteSpace: "pre" },
  ".cm-proposal-addLine ins": { textDecoration: "none", color: "var(--text)" },
});

/** The proposals of a buffer, drawn, with their keys; `settle` acts on the person's choice. */
export function proposalView(settle: Settle): Extension {
  return [EditorView.decorations.compute([proposalField], (state) => decorate(state, settle)), pinHeads, look];
}

/** Mod+Enter accepts, Mod+Shift+Enter rejects (or dismisses) the proposal the cursor is on. */
export function proposalKeys(settle: Settle): KeyBinding[] {
  const on = (state: EditorState) => proposalAt(state, state.selection.main.head);
  return [
    {
      key: "Mod-Enter",
      run: (v) => {
        const p = on(v.state);
        if (!p?.changes) return false;
        settle(p.id, "accept");
        return true;
      },
    },
    {
      key: "Mod-Shift-Enter",
      run: (v) => {
        const p = on(v.state);
        if (!p) return false;
        settle(p.id, p.changes ? "reject" : "dismiss");
        return true;
      },
    },
  ];
}
