// The extension points as the drawn editor shows them (wiki: Code editor widget, "Extension
// points"; mockup files/editor-extensions.html's `.gut`, `.hovercard`): one gutter column (a
// contributor's marker, else the line's worst diagnostic), the hover after 300 ms (the
// diagnostics under the pointer, then the `hover` slot's Markdown, by priority, each saying whose
// it is), and the definition on F12 or Ctrl+click (one: the `navigate` event; several: a list).
// The marks themselves are extensionField.ts's, in the document's state.

import { Prec, RangeSet, StateEffect, StateField, type EditorState, type Extension } from "@codemirror/state";
import { EditorView, GutterMarker, ViewPlugin, gutter, hoverTooltip, keymap, showTooltip, type Tooltip, type TooltipView } from "@codemirror/view";
import type { DiagnosticSeverity, Tone } from "@papote/plugin";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { Markdown } from "../ui/lib/Markdown";
import { GutterMarks, type DiagnosticLook, type LineMark } from "./gutterMarks";
import type { PlaceClient } from "./extensionClient";
import { changesOfState, contributionsOf, diagnosticsAt, diagnosticsByLine, extensionField, type LineChange, type LineDiagnostics } from "./extensionField";
import type { Definition, DiagnosticMark, HoverSection, PlaceSlot } from "./extensionItems";
import type { LanguageActions } from "./editorMenus";
import { isLive } from "./liveView";
import { lineColOf } from "./reveal";
import { t, type StringKey } from "./strings";

const SEVERITY_ICON: Record<DiagnosticSeverity, string> = { error: "circle-alert", warning: "triangle-alert", info: "info", hint: "circle-help" };
const SEVERITY_TONE: Record<DiagnosticSeverity, Tone> = { error: "danger", warning: "warning", info: "primary", hint: "neutral" };
const SEVERITY_WORD = { error: "ext.error", warning: "ext.warning", info: "ext.info", hint: "ext.hint" } as const satisfies Record<DiagnosticSeverity, StringKey>;

/** "error[E0599]", or "error" without a code. */
function severityLabel(severity: DiagnosticSeverity, code: string | null): string {
  const word = t(SEVERITY_WORD[severity]);
  return code ? t("ext.coded", { severity: word, code }) : word;
}

/** A Solid tree drawn into a fresh element; `destroy` disposes of it. */
export function solidDom(cls: string, draw: () => JSX.Element): { dom: HTMLElement; destroy: () => void } {
  const dom = document.createElement("div");
  dom.className = cls;
  return { dom, destroy: render(draw, dom) };
}

/** One line's gutter marker: an icon per contributor's mark (each with its own action), else the worst diagnostic. */
class ExtMarker extends GutterMarker {
  constructor(readonly marks: readonly LineMark[], readonly diag: LineDiagnostics | null, readonly line: number, private readonly emit: (name: string, payload: unknown) => void) {
    super();
  }
  override eq(o: ExtMarker): boolean {
    return o.line === this.line && sameMarks(o.marks, this.marks) && sameDiagnostic(o.diag, this.diag);
  }
  /** What a marker of diagnostics alone says: how many there are, or the one's message. */
  private diagTitle(): string {
    if (this.diag && this.diag.count > 1) return t("ext.diagnostics", { count: this.diag.count });
    return this.diag?.message ?? "";
  }
  override toDOM(): Node {
    const el = document.createElement("span");
    el.className = "cm-ext-marks";
    const severity = this.diag?.severity ?? "info";
    const diagnostic: DiagnosticLook | null = this.diag ? { severity, title: this.diagTitle(), icon: SEVERITY_ICON[severity], tone: SEVERITY_TONE[severity] } : null;
    const marks = this.marks;
    markerIcons.set(el, render(() => (
      <GutterMarks
        marks={marks}
        diagnostic={diagnostic}
        line={this.line}
        titleOf={(m) => t("ext.markerTitle", { plugin: m.plugin, title: m.title })}
        emit={this.emit}
      />
    ), el));
    return el;
  }
  override destroy(dom: Node): void {
    if (dom instanceof HTMLElement) markerIcons.get(dom)?.();
  }
}
const markerIcons = new WeakMap<HTMLElement, () => void>();

/** Whether two lines' marks draw the same: field by field, the action by reference (mapping keeps it). */
function sameMarks(a: readonly LineMark[], b: readonly LineMark[]): boolean {
  return a.length === b.length && a.every((m, i) => {
    const n = b[i];
    return m.plugin === n?.plugin && m.icon === n.icon && m.tone === n.tone && m.title === n.title && m.action === n.action;
  });
}

function sameDiagnostic(a: LineDiagnostics | null, b: LineDiagnostics | null): boolean {
  return a === b || (a !== null && b !== null && a.severity === b.severity && a.message === b.message && a.count === b.count);
}

/**
 * The last gutter built, per drawn editor and gutter: CodeMirror asks for the markers on every
 * update (a selection, a scroll), and they are built again only when the marks, the text or (for
 * the change bars) the part drawn changed.
 */
function cachedMarkers<T extends GutterMarker>(cache: WeakMap<EditorView, { key: readonly unknown[]; set: RangeSet<T> }>, view: EditorView, key: readonly unknown[], build: () => RangeSet<T>): RangeSet<T> {
  const last = cache.get(view);
  if (last?.key.length === key.length && last.key.every((k, i) => k === key[i])) return last.set;
  const set = build();
  cache.set(view, { key, set });
  return set;
}

const extGutters = new WeakMap<EditorView, { key: readonly unknown[]; set: RangeSet<ExtMarker> }>();
const changeGutters = new WeakMap<EditorView, { key: readonly unknown[]; set: RangeSet<ChangeMarker> }>();

function gutterMarkers(state: EditorState, emit: (name: string, payload: unknown) => void) {
  const lines = new Map<number, LineMark[]>();
  for (const m of contributionsOf(state)) {
    for (const g of m.gutter) {
      const at = state.doc.lineAt(g.pos).from;
      lines.set(at, [...(lines.get(at) ?? []), { ...g, plugin: m.by.plugin }]);
    }
  }
  const diags = diagnosticsByLine(state);
  const at = [...new Set([...lines.keys(), ...diags.keys()])].sort((a, b) => a - b);
  return RangeSet.of(at.map((pos) => new ExtMarker(lines.get(pos) ?? [], diags.get(pos) ?? null, state.doc.lineAt(pos).number, emit).range(pos)));
}

/**
 * What sizes the gutter column before any mark is drawn: the room of one mark when `reserved`
 * (marks may come: blame, diagnostics), so their arrival does not push the text aside; else none.
 */
class SpacerMarker extends GutterMarker {
  constructor(readonly reserved: boolean) {
    super();
  }
  override eq(o: SpacerMarker): boolean {
    return o.reserved === this.reserved;
  }
  override toDOM(): Node {
    const el = document.createElement("span");
    el.className = "cm-ext-marks";
    if (this.reserved) el.appendChild(document.createElement("span")).className = "cm-ext-room";
    return el;
  }
}

/**
 * The gutter column of one drawn editor: `emit` carries a `handler` action to its view; `mayMark`
 * says whether the node asks a slot that draws here (read again on each update: the node's slots
 * can change).
 */
const extGutterOf = (emit: (name: string, payload: unknown) => void, mayMark: () => boolean) => gutter({
  class: "cm-ext-gutter",
  markers: (view) => cachedMarkers(extGutters, view, [view.state.field(extensionField, false), view.state.doc], () => gutterMarkers(view.state, emit)),
  initialSpacer: () => new SpacerMarker(mayMark()),
  updateSpacer: (spacer) => (spacer instanceof SpacerMarker && spacer.reserved === mayMark() ? spacer : new SpacerMarker(mayMark())),
});

/** One line's change bar: a thin bar, and a wedge at the line's bottom or top where lines were removed. */
class ChangeMarker extends GutterMarker {
  constructor(readonly change: LineChange) {
    super();
  }
  override eq(o: ChangeMarker): boolean {
    return o.change.bar === this.change.bar && o.change.removedBelow === this.change.removedBelow && o.change.removedAbove === this.change.removedAbove && o.change.title === this.change.title;
  }
  override toDOM(): Node {
    const { bar, removedBelow, removedAbove, title } = this.change;
    const el = document.createElement("span");
    el.className = ["cm-change", bar && `cm-change-${bar}`, removedBelow && "cm-change-rm-below", removedAbove && "cm-change-rm-above"].filter(Boolean).join(" ");
    if (title) el.title = title;
    return el;
  }
}

/** The change bars of the lines drawn (`within`, the viewport): a whole-file bar is not walked per update. */
function changeMarkers(state: EditorState, within: { from: number; to: number }) {
  const lines = changesOfState(state, within);
  return RangeSet.of([...lines].sort((a, b) => a[0] - b[0]).map(([pos, change]) => new ChangeMarker(change).range(pos)));
}

/** The change bars' gutter, beside the line numbers. */
const changeGutter = gutter({
  class: "cm-change-gutter",
  markers: (view) => {
    const { from, to } = view.viewport;
    return cachedMarkers(changeGutters, view, [view.state.field(extensionField, false), view.state.doc, from, to], () => changeMarkers(view.state, { from, to }));
  },
});

/** The hover card: the diagnostics under the pointer, then the `hover` slot's sections. */
function HoverCard(props: { diagnostics: (DiagnosticMark & { plugin: string })[]; sections: HoverSection[] }) {
  return (
    <>
      <For each={props.diagnostics}>
        {(d) => (
          <section class={`cm-ext-sec cm-ext-sec-${d.severity}`}>
            <div class="cm-ext-row">
              <b>{severityLabel(d.severity, d.code)}</b>
              <span class="cm-ext-from">{d.source ? `${d.source} · ${d.plugin}` : d.plugin}</span>
            </div>
            <span class="cm-ext-message">{d.message}</span>
          </section>
        )}
      </For>
      <For each={props.sections}>
        {(s) => (
          <section class="cm-ext-sec">
            {/* The contributing plugin wrote it, and the card knows no workspace to read its grant in: no code copy button. */}
            <Markdown text={s.markdown} headingOffset={3} class="cm-ext-md" />
            <span class="cm-ext-from cm-ext-from-end">{s.plugin}</span>
          </section>
        )}
      </For>
    </>
  );
}

/** The list of several definitions: ↑ ↓ move, Enter or a click goes, Esc closes. */
function DefinitionList(props: { defs: Definition[]; kind: PlaceSlot; choose: (d: Definition) => void; close: () => void }) {
  const keys = (e: KeyboardEvent & { currentTarget: HTMLElement }) => {
    const items = Array.from(e.currentTarget.querySelectorAll("button"));
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      items[(at + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    } else if (e.key === "Escape") {
      e.preventDefault();
      props.close();
    }
  };
  return (
    <fieldset class="m-0 min-inline-0 border-0 p-0" aria-label={t(LIST_HEADING[props.kind], { count: props.defs.length })} onKeyDown={keys}>
      <p class="cm-ext-defs-head">{t(LIST_HEADING[props.kind], { count: props.defs.length })}</p>
      <ul class="cm-ext-defs">
        <For each={props.defs}>
          {(d) => (
            <li>
              <button type="button" class="cm-ext-def" onClick={() => { props.choose(d); }}>
                <span>{d.title ?? d.path}</span>
                <span class="cm-ext-from">{t("ext.defPlace", { path: d.path, line: d.line })}</span>
              </button>
            </li>
          )}
        </For>
      </ul>
    </fieldset>
  );
}

interface DefState {
  pos: number;
  defs: Definition[];
  kind: PlaceSlot;
}

const LIST_HEADING = { definition: "ext.definitions", typeDefinition: "ext.typeDefinitions", implementation: "ext.implementations" } as const satisfies Record<PlaceSlot, StringKey>;

const languageActions = new WeakMap<EditorView, LanguageActions>();

/** The language actions of a drawn editor (what F12 and the menu run), or null when it has no extension points. */
export function languageActionsOf(view: EditorView): LanguageActions | null {
  return languageActions.get(view) ?? null;
}

/**
 * The extension points of one drawn editor: `client` asks, `emit` tells the view (`navigate`).
 * Buffer mode only.
 */
export function extensionView(client: PlaceClient, emit: (name: string, payload: unknown) => void): Extension {
  const showDefs = StateEffect.define<DefState | null>();
  const go = (d: Definition) => { emit("navigate", d.col === null ? { path: d.path, line: d.line } : { path: d.path, line: d.line, col: d.col }); };

  const defTooltip = (v: DefState): Tooltip => ({
    pos: v.pos,
    create: (view): TooltipView => {
      const close = () => { view.dispatch({ effects: showDefs.of(null) }); view.focus(); };
      const drawn = solidDom("cm-ext-card", () => <DefinitionList defs={v.defs} kind={v.kind} choose={(d) => { close(); go(d); }} close={close} />);
      return { ...drawn, mount: () => { drawn.dom.querySelector("button")?.focus(); } };
    },
  });
  const defField = StateField.define<DefState | null>({
    create: () => null,
    update(value, tr) {
      for (const e of tr.effects) if (e.is(showDefs)) return e.value;
      return value && (tr.docChanged || tr.selection) ? null : value;
    },
    provide: (f) => showTooltip.from(f, (v) => (v ? defTooltip(v) : null)),
  });

  /** One place: `navigate`; several: the list; none: nothing. False when the node does not offer the slot. */
  const findDefinition = (view: EditorView, pos: number, name: PlaceSlot = "definition"): boolean => {
    if (!client.slotId(name)) return false;
    void client.places(name, pos).then((defs) => {
      // The editor went (a tab switch) while the backend looked: its answer is for no one now.
      if (!isLive(view)) return;
      if (defs.length === 1 && defs[0]) go(defs[0]);
      else if (defs.length > 1) view.dispatch({ effects: showDefs.of({ pos, defs, kind: name }) });
    });
    return true;
  };

  /** Asks `references` at `pos` and tells the view, even when there are none. */
  const findReferences = (view: EditorView, pos: number): boolean => {
    if (!client.slotId("references")) return false;
    void client.references(pos).then((items) => {
      if (items === null || !isLive(view)) return;
      const state = view.state;
      const at = lineColOf(state, Math.min(pos, state.doc.length));
      const word = state.wordAt(pos);
      emit("references", {
        path: client.path,
        line: at.line,
        col: at.col,
        word: word ? state.sliceDoc(word.from, word.to) : "",
        items: items.map((r) => ({ path: r.path, line: r.line, ...(r.col === null ? {} : { col: r.col }), ...(r.text === null ? {} : { text: r.text }), plugin: r.plugin })),
      });
    });
    return true;
  };

  const actions: LanguageActions = {
    offers: (name) => client.slotId(name) !== null,
    definition: (view, pos) => findDefinition(view, pos, "definition"),
    typeDefinition: (view, pos) => findDefinition(view, pos, "typeDefinition"),
    implementation: (view, pos) => findDefinition(view, pos, "implementation"),
    references: findReferences,
  };
  const register = ViewPlugin.define((view) => {
    languageActions.set(view, actions);
    return { destroy: () => { languageActions.delete(view); } };
  });

  const hover = hoverTooltip(async (view, pos) => {
    const diagnostics = diagnosticsAt(view.state, pos);
    const sections = client.slotId("hover") ? await client.hover(pos) : [];
    if (!diagnostics.length && !sections.length) return null;
    const ranged = sections.find((s) => s.from !== null && s.to !== null);
    return {
      pos: ranged?.from ?? diagnostics[0]?.from ?? pos,
      end: ranged?.to ?? diagnostics[0]?.to ?? pos,
      above: true,
      create: (): TooltipView => {
        const drawn = solidDom("cm-ext-card", () => <HoverCard diagnostics={diagnostics} sections={sections} />);
        drawn.dom.setAttribute("role", "tooltip");
        return drawn;
      },
    };
  }, { hoverTime: 300 });

  return [
    // Before the line numbers, as the mockup has it; its room is kept when the gutter or diagnostics slot may fill it.
    Prec.high(extGutterOf(emit, () => client.slotId("gutter") !== null || client.slotId("diagnostics") !== null)),
    Prec.high(changeGutter), // Then the change bars, next to the line numbers.
    hover,
    defField,
    register,
    keymap.of([
      { key: "F12", preventDefault: true, run: (v) => actions.definition(v, v.state.selection.main.head) },
      { key: "Mod-F12", preventDefault: true, run: (v) => actions.implementation(v, v.state.selection.main.head) },
      { key: "Shift-F12", preventDefault: true, run: (v) => actions.references(v, v.state.selection.main.head) },
    ]),
    EditorView.domEventHandlers({
      mousedown(e, view) {
        if (e.button !== 0 || !(e.ctrlKey || e.metaKey) || !client.slotId("definition")) return false;
        const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
        if (pos === null) return false;
        e.preventDefault();
        return actions.definition(view, pos);
      },
    }),
  ];
}

/** The look of the marks, the gutter, the lens and the cards (mockup files/editor-extensions.html). */
export const extensionLook = EditorView.theme({
  ".cm-ext-diag": { textDecoration: "underline wavy", textUnderlineOffset: "3px", textDecorationSkipInk: "none" },
  ".cm-ext-diag.cm-ext-error": { textDecorationColor: "var(--bad-text)" },
  ".cm-ext-diag.cm-ext-warning": { textDecorationColor: "var(--pending-text)" },
  ".cm-ext-diag.cm-ext-info": { textDecorationColor: "var(--accent-text)" },
  ".cm-ext-diag.cm-ext-hint": { textDecorationStyle: "dotted", textDecorationColor: "var(--muted)" },
  // Stacked marks of two plugins on one word: the inner one's line sits lower.
  ".cm-ext-diag .cm-ext-diag": { textUnderlineOffset: "5px" },
  ".cm-ext-note": {
    marginInlineStart: "var(--space-3)", padding: "0 0.45rem", borderRadius: "4px", fontFamily: "var(--font-sans)",
    fontSize: "0.72rem", lineHeight: "1.6", whiteSpace: "nowrap", color: "var(--bad-text)", backgroundColor: "var(--bad-bg)",
  },
  ".cm-ext-note.cm-ext-warning": { color: "var(--pending-text)", backgroundColor: "var(--pending-bg)" },
  ".cm-ext-note.cm-ext-info, .cm-ext-note.cm-ext-hint": { color: "var(--muted)", backgroundColor: "var(--surface-2)" },
  ".cm-ext-lens": {
    display: "flex", flexWrap: "wrap", gap: "0 var(--space-3)", paddingInlineStart: "2px", fontFamily: "var(--font-sans)",
    fontSize: "0.72rem", lineHeight: "1.5", color: "var(--muted)",
  },
  ".cm-ext-lens-item": { border: "0", background: "none", padding: "0", font: "inherit", color: "var(--muted)" },
  "button.cm-ext-lens-item": { cursor: "pointer" },
  "button.cm-ext-lens-item:hover, button.cm-ext-lens-item:focus-visible": { color: "var(--accent-text)", textDecoration: "underline" },
  ".cm-ext-who": { color: "var(--plug)", fontWeight: "600" },
  ".cm-ext-gutter .cm-gutterElement": { display: "flex", alignItems: "center", justifyContent: "center", paddingInline: "2px" },
  ".cm-change-gutter": { inlineSize: "5px" },
  ".cm-change-gutter .cm-gutterElement": { position: "relative", padding: "0" },
  ".cm-change": { position: "absolute", insetBlock: "0", insetInlineStart: "1px", inlineSize: "3px", display: "block" },
  ".cm-change-added": { backgroundColor: "var(--ok-text)" },
  ".cm-change-modified": { backgroundColor: "var(--accent)" },
  ".cm-change-rm-below::after, .cm-change-rm-above::before": {
    content: '""', position: "absolute", insetInlineStart: "0", inlineSize: "0", blockSize: "0",
    borderBlock: "3px solid transparent", borderInlineStart: "5px solid var(--bad-text)",
  },
  ".cm-change-rm-below::after": { insetBlockEnd: "-3px" },
  ".cm-change-rm-above::before": { insetBlockStart: "-3px" },
  ".cm-ext-marks": { display: "inline-flex", alignItems: "center", gap: "1px" },
  // A mark, and the room kept for one before any is drawn (SpacerMarker): the same box.
  ".cm-ext-mark, .cm-ext-room": {
    display: "inline-grid", placeItems: "center", inlineSize: "0.95rem", blockSize: "0.95rem", border: "0", borderRadius: "3px",
    padding: "0", background: "none", color: "var(--muted)",
  },
  "button.cm-ext-mark": { cursor: "pointer" },
  "button.cm-ext-mark:hover": { backgroundColor: "var(--surface-2)" },
  ".cm-ext-mark svg": { inlineSize: "0.8rem", blockSize: "0.8rem" },
  ".cm-ext-tone-danger": { color: "var(--bad-text)" },
  ".cm-ext-tone-warning": { color: "var(--pending-text)" },
  ".cm-ext-tone-success": { color: "var(--ok-text)" },
  ".cm-ext-tone-primary": { color: "var(--accent-text)" },
  ".cm-tooltip:has(> .cm-ext-card)": { border: "0", background: "none" },
  ".cm-ext-card": {
    inlineSize: "min(30rem, 80vw)", maxBlockSize: "20rem", overflow: "auto", backgroundColor: "var(--surface)", color: "var(--text)",
    border: "1px solid var(--border-strong)", borderRadius: "var(--radius-md)", boxShadow: "var(--pop-shadow)",
    fontFamily: "var(--font-sans)", fontSize: "0.75rem", lineHeight: "1.5",
  },
  ".cm-ext-sec": { display: "flex", flexDirection: "column", gap: "0.2rem", padding: "var(--space-2) var(--space-3)" },
  ".cm-ext-sec + .cm-ext-sec": { borderBlockStart: "1px solid var(--border)" },
  ".cm-ext-sec-error": { backgroundColor: "var(--bad-bg)" },
  ".cm-ext-sec-error b": { color: "var(--bad-text)" },
  ".cm-ext-sec-warning b": { color: "var(--pending-text)" },
  ".cm-ext-row": { display: "flex", gap: "var(--space-2)", alignItems: "baseline" },
  ".cm-ext-from": { marginInlineStart: "auto", fontSize: "0.68rem", fontWeight: "600", color: "var(--muted)", whiteSpace: "nowrap" },
  ".cm-ext-from-end": { alignSelf: "flex-end" },
  ".cm-ext-message": { whiteSpace: "pre-wrap", overflowWrap: "anywhere" },
  ".cm-ext-md": { overflow: "visible" },
  ".cm-ext-defs-head": { margin: "0", padding: "var(--space-2) var(--space-3) 0", fontWeight: "600", color: "var(--muted)" },
  ".cm-ext-defs": { listStyle: "none", margin: "0", padding: "var(--space-1)" },
  ".cm-ext-def": {
    display: "flex", inlineSize: "100%", gap: "var(--space-2)", border: "0", borderRadius: "var(--radius-sm)", background: "none",
    padding: "0.3rem var(--space-2)", font: "inherit", color: "var(--text)", textAlign: "start", cursor: "pointer",
  },
  ".cm-ext-def:hover, .cm-ext-def:focus-visible": { backgroundColor: "var(--accent-soft)" },
  ".cm-ext-def:focus-visible": { outline: "2px solid var(--accent)", outlineOffset: "-2px" },
});
