// `ui-code-editor`, as a plugin view places it (wiki: Code editor widget, "The node"): the
// document comes from the shell's store by the view's `doc` id, loaded through the plugin's own
// `<source>.open` and `.read`; the view drives it with commands and hears its events. Draws the
// loading, failed and binary states; the text itself is EditorSurface's. A file over the editor's
// limit (or a node with `mode: "window"`) is shown a page at a time, read-only: a command for a
// line off the page loads the page around it first (window.ts).

import type { EditorView } from "@codemirror/view";
import { CODE_EDITOR_COMMANDS, type EditorOptions } from "@papote/plugin";
import { createEffect, createMemo, createRenderEffect, createSignal, Match, on, onCleanup, onMount, Show, Switch, untrack } from "solid-js";
import { InvestigateError } from "../ui/InvestigateButton";
import { textOf } from "../plugins/components";
import { currentLocale } from "../state/locale";
import { flag, type Part } from "../ui/plugins/remoteCtx";
import type { SetStoreFunction } from "solid-js/store";
import { createFindModel, openFindFrom, type FindModel } from "./find";
import type { EditorDocument } from "./document";
import { EditorSurface } from "./EditorSurface";
import { formatActionsOf } from "./codeFormat";
import { refactorActionsOf } from "./codeRefactor";
import { extensionClientOf, LIVE_DEBOUNCE_MS, LIVE_MAX_KB } from "./extensionClient";
import { focusForEditorView, num, reveal, revealArgs, selectArgs, selectForView } from "./reveal";
import { closeDocument, docKey, documentLeft, loadDocument, openDocument } from "./session";
import { applyEdit, clearProposal, rebaseDocument, resolveConflict, saveSynced, showProposalOf, undoMerge } from "./sync";
import { percent, t } from "./strings";
import { Button } from "../ui/lib";
import { cx } from "../ui/lib/native";
import { ED_PROGRESS, ED_PROGRESS_BAR, ED_STATE, EDITOR } from "./look";
import { isLive } from "./liveView";
import { withLines } from "./window";
import { editorPlaceOf } from "./selectionPresets";
import { keepFind, seedFind } from "./keptFind";
import { keptIdOf } from "./keptWidget";
import { neverKeep } from "./unsaved";

/** A handler prefix: the plugin's own handlers, `files.editor` or `editor`. */
const SOURCE = /^[A-Za-z][A-Za-z0-9_-]*(\.[A-Za-z][A-Za-z0-9_-]*)*$/;
/** Commands that need the drawn text, kept until it is (a `reveal` sent with the node). */
const MAX_WAITING = 16;

const findModels = new WeakMap<EditorDocument, [FindModel, SetStoreFunction<FindModel>]>();

/** The document's find bar; a new one starts as the bar kept for `kept` (keptFind.ts). */
function findModelOf(doc: EditorDocument, kept: string | null): [FindModel, SetStoreFunction<FindModel>] {
  let model = findModels.get(doc);
  if (!model) {
    model = createFindModel();
    if (kept !== null) seedFind(model[1], kept);
    findModels.set(doc, model);
  }
  return model;
}

/** The file lines a command needs on the page (window mode): `reveal`'s, `select`'s ends; null for others. */
function linesOf(name: string, args: Record<string, unknown>): [number, number] | null {
  if (name === "reveal") {
    const r = revealArgs(args);
    return r ? [r.line, r.to ?? r.line] : null;
  }
  if (name === "select") {
    const s = selectArgs(args);
    if (!s) return null;
    const head = s.head?.line ?? s.anchor.line;
    return [Math.min(s.anchor.line, head), Math.max(s.anchor.line, head)];
  }
  return null;
}

function optionsOf(value: unknown): EditorOptions {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? value : {};
}

/** A list of slot ids, as `extensions` and `extend.refresh`'s `slots` give it; others are left out. */
function idsOf(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((v): v is string => typeof v === "string" && v.length <= 256).slice(0, 32) : [];
}

const finite = (v: unknown, fallback: number): number => (typeof v === "number" && Number.isFinite(v) ? v : fallback);

/** The commands that act on the loaded document, not on the view. */
const DOCUMENT_COMMANDS: ReadonlySet<string> = new Set(["save.run", "rebase", "merge.undo", "conflict.keepMine", "conflict.takeTheirs", "doc.close", "extend.refresh"]);

function documentCommand(name: string, d: EditorDocument, args: Record<string, unknown>): void {
  switch (name) {
    case "save.run":
      void saveSynced(d);
      return;
    case "rebase":
      void rebaseDocument(d);
      return;
    case "merge.undo":
      undoMerge(d);
      return;
    case "conflict.keepMine":
      void resolveConflict(d, "mine");
      return;
    case "conflict.takeTheirs":
      void resolveConflict(d, "theirs");
      return;
    case "doc.close":
      closeDocument(d.key);
      return;
    case "extend.refresh":
      void extensionClientOf(d).refresh(Array.isArray(args.slots) ? idsOf(args.slots) : undefined);
      return;
  }
}

export const CodeEditor: Part = (props) => {
  const id = () => props.node.id;
  const docId = () => textOf(props.node.props.doc);
  const path = () => textOf(props.node.props.path);
  const source = () => textOf(props.node.props.source);
  const valid = () => docId() !== "" && path() !== "" && SOURCE.test(source());
  const call = (handler: string, args: Record<string, unknown>) => props.ctx.rt.callBackend(handler, args);
  const wantWindow = () => props.node.props.mode === "window";
  // Opening a document may start its load, which writes the store: a render effect, not a memo,
  // so no computation writes while it is read; it runs before the first draw reads `doc`.
  const [doc, setDoc] = createSignal<EditorDocument | null>(null);
  /** Where this document's bar is kept; null in a conversation's card, which keeps nothing (keptWidget.ts). */
  const keptId = () => keptIdOf(props.ctx, docId());
  createRenderEffect(() => {
    const d = valid() ? openDocument(docKey(props.ctx.workspace, props.ctx.plugin, docId()), path(), source(), call, wantWindow()) : null;
    // A card's document keeps no unsaved buffer either (unsaved.ts).
    if (d && keptId() === null) neverKeep(d);
    setDoc(d);
  });
  const [view, setView] = createSignal<EditorView | null>(null);
  const find = createMemo(() => { const d = doc(); return d ? findModelOf(d, untrack(keptId)) : null; });
  createEffect(() => {
    const model = find();
    const kept = keptId();
    if (model && kept !== null) keepFind(kept, model[0]);
  });

  const emit = (name: string, payload: unknown) => { props.ctx.rt.event(id(), name, payload); };
  /** The node's `menu` place (`files.editor-selection`), the same while its fields are. */
  const place = createMemo(() => editorPlaceOf(props.node.props.menu, props.ctx.workspace, props.ctx.plugin), null, {
    equals: (a, b) => a === b || (a !== null && b !== null && a.place === b.place && a.workspace === b.workspace && a.owner === b.owner),
  });

  // The extension points the node asks for (buffer mode; the client does nothing in a window).
  createEffect(() => {
    const d = doc();
    if (!d) return;
    const o = optionsOf(props.node.props.options);
    extensionClientOf(d).configure({
      slots: idsOf(props.node.props.extensions),
      debounceMs: finite(o.liveDebounceMs, LIVE_DEBOUNCE_MS),
      maxKB: finite(o.liveMaxKB, LIVE_MAX_KB),
      readOnly: flag(props.node.props.readOnly),
    });
  });

  // The document tells this node while it shows it; one already loaded says `ready` again, once:
  // keyed on the document alone, so neither its load nor a page swap says it twice (a load that
  // ends later says it from session.ts).
  createEffect(on(doc, (d) => {
    if (!d) return;
    d.emit = emit;
    d.announceReady();
    onCleanup(() => {
      if (d.emit === emit) d.emit = null;
      documentLeft(d.key);
    });
  }));

  const save = () => {
    const d = doc();
    if (!d) return;
    if (props.ctx.rt.tree.listens(id(), "save")) emit("save", { rev: d.rev });
    else void saveSynced(d);
  };

  // Commands that need the drawn text wait for it, then run in the order sent, after the `ring`
  // prop and the saved place: CodeMirror keeps one scroll target until it measures, so the last
  // that scrolls wins (`select { scroll: false }` and `focus` do not scroll).
  // In window mode a line off the page is loaded first, so the commands run one after the other
  // on a chain; a buffer runs them at once, as sent together.
  const waiting: { name: string; args: Record<string, unknown> }[] = [];
  let chain: Promise<void> = Promise.resolve();
  const onView = (name: string, args: Record<string, unknown>, v: EditorView) => {
    const d = doc();
    if (d?.info.mode !== "window") {
      run(name, args, v);
      return;
    }
    const lines = linesOf(name, args);
    chain = chain.then(async () => {
      // The page may come after the editor went: a command for a retired view is dropped.
      if (lines) await withLines(d, lines[0], lines[1], () => { if (isLive(v)) run(name, args, v); });
      else run(name, args, v);
    });
  };
  const run = (name: string, args: Record<string, unknown>, v: EditorView) => {
    switch (name) {
      case "reveal": {
        const r = revealArgs(args);
        if (r) reveal(v, r);
        return;
      }
      case "select": {
        const s = selectArgs(args);
        if (s) selectForView(v, s, props.ctx.root());
        return;
      }
      case "focus":
        focusForEditorView(v, props.ctx.root());
        return;
      case "format.run":
        formatActionsOf(v)?.run(v, args.selection === true);
        return;
      case "rename.run":
        refactorActionsOf(v)?.rename(v, v.state.selection.main.head);
        return;
      case "actions.run":
        refactorActionsOf(v)?.actions(v, args.only === "quickfix" || args.only === "refactor" ? args.only : undefined);
        return;
    }
    // Edits from outside: they need the loaded text, not the view.
    const d = doc();
    if (!d) return;
    if (name === "apply") {
      applyEdit(d, args);
      return;
    }
    const ok = name === "proposal.show" ? showProposalOf(d, args) : clearProposal(d, args);
    if (!ok) emit("error", { code: "bad-args", message: `${name}: its arguments are missing or malformed.` });
  };
  const command = (name: string, args: Record<string, unknown>): boolean => {
    if (!(CODE_EDITOR_COMMANDS as readonly string[]).includes(name)) return false;
    if (DOCUMENT_COMMANDS.has(name)) {
      const d = doc();
      if (d) documentCommand(name, d, args);
      return true;
    }
    const model = find();
    switch (name) {
      case "find.open":
        if (model) openFindFrom(model[1], args);
        return true;
      case "find.close":
        if (model) model[1]("open", false);
        return true;
    }
    const v = view();
    if (v) onView(name, args, v);
    else if (waiting.length < MAX_WAITING) waiting.push({ name, args });
    return true;
  };
  onMount(() => { onCleanup(props.ctx.rt.registerTarget(id(), command)); });

  const shown = (v: EditorView | null) => {
    setView(v);
    if (!v) return;
    const ring = props.node.props.ring;
    if (typeof ring === "object" && ring !== null) {
      const { from, to } = ring as { from?: unknown; to?: unknown };
      onView("reveal", { line: from, to: num(to) ?? from, ring: true }, v);
    }
    for (const c of waiting.splice(0)) onView(c.name, c.args, v);
  };

  const phase = () => doc()?.info.phase ?? null;
  return (
    <div
      class={EDITOR}
      data-node={id()}
      data-doc={docId()}
      data-key-scope="editor"
      data-phase={phase()?.kind ?? "invalid"}
      data-dirty={doc()?.info.dirty ? "true" : "false"}
      data-saving={doc()?.info.saving ? "true" : undefined}
    >
      <Switch>
        <Match when={!valid()}>
          <p class={ED_STATE} role="alert">{t("editor.failed", { path: path() || docId(), message: "doc, path and source are required." })}</p>
        </Match>
        <Match when={phase()?.kind === "loading"}>
          <output class={cx("block", ED_STATE)}>
            <span>
              {(() => {
                const p = phase();
                const progress = p?.kind === "loading" ? p.progress : null;
                return progress === null
                  ? t("editor.loading", { path: path() })
                  : t("editor.loadingPart", { path: path(), percent: percent(progress, currentLocale()) });
              })()}
            </span>
            <span class={ED_PROGRESS} aria-hidden="true"><i class={ED_PROGRESS_BAR} /></span>
          </output>
        </Match>
        <Match when={(() => { const p = phase(); return p?.kind === "failed" ? p : null; })()}>
          {(failed) => (
            <div class={ED_STATE} role="alert">
              <span>{t("editor.failed", { path: path(), message: failed().message })}</span>
              <Button onPress={() => { const d = doc(); if (d) void loadDocument(d); }}>{t("editor.retry")}</Button>
              <InvestigateError surface="editor" area="File editor" message={t("editor.failed", { path: path(), message: failed().message })} details={{ Path: path() }} />
            </div>
          )}
        </Match>
        <Match when={phase()?.kind === "binary"}>
          <p class={ED_STATE}>{t("editor.binary", { path: path() })}</p>
        </Match>
        {/* Keyed: another document gets a new surface, never the last one's view. */}
        <Match when={phase()?.kind === "ready" ? doc() : null} keyed>
          {(d) => (
            <Show when={find()}>
              {(model) => (
                <EditorSurface
                  doc={d}
                  path={path()}
                  language={props.node.props.language}
                  readOnly={flag(props.node.props.readOnly) || d.info.readOnly}
                  options={optionsOf(props.node.props.options)}
                  find={model()[0]}
                  setFind={model()[1]}
                  locale={currentLocale()}
                  emit={emit}
                  listens={(name) => props.ctx.rt.tree.listens(id(), name)}
                  onSave={save}
                  onView={shown}
                  place={place()}
                />
              )}
            </Show>
          )}
        </Match>
      </Switch>
    </div>
  );
};
