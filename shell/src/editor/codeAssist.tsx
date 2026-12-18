// Completion and signature help as the drawn editor shows them (wiki: Code editor widget,
// "Extension points"): the `completion` slot through CodeMirror's autocompletion (Ctrl+Space, an
// identifier character after a short pause, a trigger character; the contributors' proposals,
// else the words of the buffer) and the `signature` slot's tooltip above the cursor (on `(` and `,`,
// Ctrl+Shift+Space). Neither in a read-only text. What is asked, and how it is read, is
// extensionItems.ts's and the clients'; a stale answer never reaches here (the client drops it).

import { acceptCompletion, autocompletion, completeAnyWord, pickedCompletion, snippet, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { EditorState, Prec, StateEffect, StateField, type Extension } from "@codemirror/state";
import { EditorView, ViewPlugin, keymap, showTooltip, type PluginValue, type Tooltip, type TooltipView, type ViewUpdate } from "@codemirror/view";
import type { CompletionKind } from "@papote/plugin";
import { For, Show } from "solid-js";
import { Markdown } from "../ui/lib/Markdown";
import type { PlaceClient } from "./extensionClient";
import { solidDom } from "./extensionView";
import { callOpen, isCompletionTrigger, placeOf, snippetTemplate, type CompletionOption, type SignatureHelp, type SignatureView } from "./assistItems";
import { isLive } from "./liveView";
import { t } from "./strings";

/* ---------- Completion ---------- */

/** CodeMirror's icon class of each kind (`cm-completionIcon-<type>`); the theme draws the rest. */
const KIND_TYPE: Record<CompletionKind, string> = {
  function: "function", method: "method", variable: "variable", field: "property", property: "property", class: "class", interface: "interface",
  enum: "enum", enumMember: "constant", constant: "constant", module: "namespace", keyword: "keyword", snippet: "snippet", type: "type", text: "text",
};

/** The kind of each proposal made, for the name a screen reader says. */
const kinds = new WeakMap<Completion, CompletionKind>();

const IDENTIFIER_CHAR = /^[\p{L}\p{N}_$]$/u;

/** The identifier characters before the cursor, on its line (null when none); no backtracking. */
export function wordBefore(context: Pick<CompletionContext, "state" | "pos">): { from: number; to: number; text: string } | null {
  const { pos } = context;
  const line = context.state.doc.lineAt(pos);
  const text = line.text.slice(0, pos - line.from);
  let start = text.length;
  while (start > 0) {
    const low = text.charCodeAt(start - 1);
    const pair = start > 1 && low >= 0xdc00 && low <= 0xdfff && (text.charCodeAt(start - 2) & 0xfc00) === 0xd800;
    const size = pair ? 2 : 1;
    if (!IDENTIFIER_CHAR.test(text.slice(start - size, start))) break;
    start -= size;
  }
  return start === text.length ? null : { from: line.from + start, to: pos, text: text.slice(start) };
}

/** What keeps a list valid while the word grows. */
const VALID = /^[\p{L}\p{N}_$]*$/u;

/** Where the list was asked: the word's start and the cursor then. */
export interface Asked {
  from: number;
  at: number;
}

/** Puts a proposal in: its snippet or text over its range (or the word). */
function accept(view: EditorView, completion: Completion, o: CompletionOption, from: number, to: number, asked: Asked): void {
  const at = placeOf(o, { from, to }, asked, view.state.doc.length);
  if (o.snippet) {
    snippet(snippetTemplate(o.insertText))(view, completion, at.from, at.to);
    return;
  }
  view.dispatch({
    changes: { from: at.from, to: at.to, insert: o.insertText },
    selection: { anchor: at.from + o.insertText.length },
    annotations: pickedCompletion.of(completion),
    userEvent: "input.complete",
  });
}

/** One proposal as CodeMirror's: `rank` is its place in the contributors' order. */
export function completionOf(o: CompletionOption, asked: Asked, rank: number): Completion {
  const documentation = o.documentation;
  const completion: Completion = {
    // What the typed prefix is matched against; the label is shown as itself.
    label: o.filterText,
    type: KIND_TYPE[o.kind],
    boost: Math.max(-99, 99 - rank),
    apply: o.snippet || o.from !== null ? (view, c, from, to) => { accept(view, c, o, from, to, asked); } : o.insertText,
    ...(o.filterText === o.label ? {} : { displayLabel: o.label }),
    ...(o.detail ? { detail: o.detail } : {}),
    ...(documentation
      ? {
          info: () => {
            const drawn = solidDom("cm-ext-doc", () => <Markdown text={documentation} headingOffset={3} class="cm-ext-md" />);
            drawn.dom.setAttribute("aria-label", t("completion.docs"));
            return drawn;
          },
        }
      : {}),
  };
  kinds.set(completion, o.kind);
  return completion;
}

/** The completion source: the contributors' list, else the words of the buffer. */
export function completionSource(client: PlaceClient): (context: CompletionContext) => Promise<CompletionResult | null> {
  return async (context) => {
    const { state, pos, explicit } = context;
    if (state.readOnly || !client.slotId("completion")) return null;
    const word = wordBefore(context);
    const before = pos > 0 ? state.sliceDoc(pos - 1, pos) : "";
    // A character typed that opens a list by itself; Ctrl+Space and a word being typed carry none.
    const trigger = !explicit && !word && isCompletionTrigger(before) ? before : undefined;
    if (!word && trigger === undefined && !explicit) return null;
    const from = word ? word.from : pos;
    const list = await client.completion(pos, trigger);
    // Typing went on, or the answer is stale: another ask is already on its way.
    if (context.aborted || !list) return null;
    if (list.answered) {
      if (!list.options.length) return null;
      const asked: Asked = { from, at: pos };
      const options = list.options.map((o, i) => completionOf(o, asked, i));
      return list.incomplete ? { from, options } : { from, options, validFor: VALID };
    }
    // No contributor answered: the words of the buffer, once one is begun (or asked for).
    return word || explicit ? completeAnyWord(context) : null;
  };
}

/** The kind's name for a screen reader, hidden to the eye (the icon says it). */
function kindName(completion: Completion): Node | null {
  const kind = kinds.get(completion);
  if (!kind) return null;
  const span = document.createElement("span");
  span.className = "cm-ext-sr";
  span.textContent = t(`completion.kind.${kind}`);
  return span;
}

/* ---------- Signature help ---------- */

interface SignatureState {
  /** The call's `(`. */
  open: number;
  /** The cursor: the tooltip sits above it. */
  pos: number;
  help: SignatureHelp;
  create: () => TooltipView;
}

const setSignature = StateEffect.define<SignatureState | null>();

/** The card: the signature with its active parameter in bold, then that parameter's documentation and the signature's. */
function SignatureCard(props: { signature: SignatureView; index: number; count: number }) {
  return (
    <section class="cm-ext-sec cm-sig">
      <div class="cm-ext-row">
        <code class="cm-sig-label">
          <For each={props.signature.parts}>{(p) => (p.active ? <b class="cm-sig-active">{p.text}</b> : <span>{p.text}</span>)}</For>
        </code>
        <Show when={props.count > 1}>
          <span class="cm-ext-from">{t("signature.count", { index: props.index + 1, count: props.count })}</span>
        </Show>
      </div>
      <Show when={props.signature.parameterDocumentation}>
        {(text) => <Markdown text={text()} headingOffset={3} class="cm-ext-md" />}
      </Show>
      <Show when={props.signature.documentation}>
        {(text) => <Markdown text={text()} headingOffset={3} class="cm-ext-md" />}
      </Show>
    </section>
  );
}

/** A signature state: the card is drawn once per answer, whatever the cursor does. */
function signatureState(open: number, pos: number, help: SignatureHelp): SignatureState {
  return {
    open,
    pos,
    help,
    create: () => {
      const signature = help.signatures[help.active] ?? help.signatures[0];
      const drawn = solidDom("cm-ext-card", () => (signature ? <SignatureCard signature={signature} index={help.active} count={help.signatures.length} /> : <></>));
      drawn.dom.setAttribute("role", "tooltip");
      drawn.dom.setAttribute("aria-label", t("signature.label"));
      return drawn;
    },
  };
}

const signatureField = StateField.define<SignatureState | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setSignature)) return e.value;
    if (!value || (!tr.docChanged && !tr.selection)) return value;
    // The call went (the cursor left it, a `)` closed it, its `(` was deleted): close.
    const open = tr.changes.mapPos(value.open, -1);
    const head = tr.state.selection.main.head;
    if (tr.state.doc.sliceString(open, open + 1) !== "(" || callOpen(tr.state.doc, head) !== open) return null;
    return { ...value, open, pos: head };
  },
  provide: (f) => showTooltip.from(f, (s): Tooltip | null => (s ? { pos: s.pos, above: true, strictSide: true, create: s.create } : null)),
});

/** Pause before the call is asked again after the cursor moved inside it. */
const REFRESH_MS = 120;

/** Asks the `signature` slot, and tells the view; one at a time (an older answer is dropped). */
class SignatureAsker implements PluginValue {
  private seq = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly view: EditorView, private readonly client: PlaceClient) {}

  /** Asks after `ms` (the typing that caused it must have reached the document first). */
  schedule(ms: number): void {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = setTimeout(() => { this.timer = null; this.ask(); }, ms);
  }

  /** Asks at the cursor: the answer opens, updates or closes the tooltip. */
  ask(): void {
    const view = this.view;
    if (view.state.readOnly || !this.client.slotId("signature")) return;
    const mine = ++this.seq;
    void this.client.signature(view.state.selection.main.head).then((answer) => {
      if (mine !== this.seq || !answer || !isLive(view)) return;
      const shown = view.state.field(signatureField);
      const head = view.state.selection.main.head;
      const open = callOpen(view.state.doc, head);
      if (!answer.help || open === null) {
        if (shown) view.dispatch({ effects: setSignature.of(null) });
        return;
      }
      view.dispatch({ effects: setSignature.of(signatureState(open, head, answer.help)) });
    });
  }

  update(u: ViewUpdate): void {
    if (u.state.readOnly) return;
    if (u.docChanged && u.transactions.some((tr) => tr.isUserEvent("input.type"))) {
      let typed = "";
      for (const tr of u.transactions) tr.changes.iterChanges((_a, _b, _c, _d, text) => { if (text.length === 1) typed = text.sliceString(0); });
      const head = u.state.selection.main.head;
      if (typed === "(" || (typed === "," && callOpen(u.state.doc, head) !== null)) {
        this.schedule(0);
        return;
      }
    }
    // Inside a call already shown: the active parameter follows the cursor.
    if ((u.docChanged || u.selectionSet) && u.state.field(signatureField) !== null) this.schedule(REFRESH_MS);
  }

  destroy(): void {
    this.seq++;
    if (this.timer !== null) clearTimeout(this.timer);
  }
}

/** The completion and signature help of one drawn editor, answered by `client`. */
export function codeAssist(client: PlaceClient): Extension {
  const asker = ViewPlugin.define((view) => new SignatureAsker(view, client));
  return [
    assistLook,
    EditorState.phrases.of({ Completions: t("completion.list") }),
    autocompletion({
      override: [completionSource(client)],
      activateOnTyping: true,
      activateOnTypingDelay: 150,
      addToOptions: [{ render: kindName, position: 15 }],
    }),
    // Enter is the list's own; Tab accepts too, and is the editor's again when no list is open.
    Prec.highest(keymap.of([{ key: "Tab", run: acceptCompletion }])),
    signatureField,
    asker,
    Prec.high(keymap.of([
      {
        key: "Escape",
        run: (view) => {
          if (view.state.field(signatureField) === null) return false;
          view.dispatch({ effects: setSignature.of(null) });
          return true;
        },
      },
      {
        key: "Ctrl-Shift-Space",
        preventDefault: true,
        run: (view) => {
          if (view.state.readOnly || !client.slotId("signature")) return false;
          view.plugin(asker)?.ask();
          return true;
        },
      },
    ])),
  ];
}

/** The look of the signature card (the list and its panel are the editor theme's, theme.ts). */
const assistLook = EditorView.theme({
  ".cm-sig": { gap: "0.3rem" },
  ".cm-sig-label": { fontFamily: "var(--font-mono)", whiteSpace: "pre-wrap", overflowWrap: "anywhere" },
  ".cm-sig-active": { fontWeight: "700", color: "var(--accent-text)" },
});
