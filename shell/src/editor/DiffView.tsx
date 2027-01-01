// `ui-diff`, as a plugin view places it (wiki: Diff widget): two sides,
// each a document of the editor's store (by the `doc` an editor of the same view opened) or a text
// read through the plugin's `<source>.open` and `.read`; the diff is computed here, in the shell.
// Draws the loading and failed states, the sides' labels, and a bar saying where the person is
// among the changes, with Previous and Next (F7, Shift F7) and, in `resolve`, **Use a** and
// **Use b** for the change at hand; the text itself is diffEditors.ts's. A view may draw the labels
// and the bar itself (`controls: false`, the event `current`), turn wrapping off (`wrap: false`)
// and have the diff fill its parent with no box (`fill`).

import type { Text } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { DIFF_COMMANDS, DIFF_WHITESPACE, type DiffWhitespace } from "@papote/plugin";
import { batch, createEffect, createMemo, createSignal, For, Index, Match, on, onCleanup, onMount, Show, Switch, untrack } from "solid-js";
import { InvestigateError } from "../ui/InvestigateButton";
import { textOf } from "../plugins/components";
import { observeSizeClass } from "../ui/plugins/viewSize";
import type { Part } from "../ui/plugins/remoteCtx";
import { Button, IconButton } from "../ui/lib";
import { cx } from "../ui/lib/native";
import type { EditorDocument } from "./document";
import { callPlugin } from "../state/plugins";
import { FILES_PLUGIN } from "../state/workspaceImages";
import type { IdeLayer } from "./codeSurface";
import type { AskedLines } from "./askAbout";
import { askAboutLines } from "./askAboutStart";
import { createDiffEditors, type DiffEditors, type DiffSideName } from "./diffEditors";
import { extensionClientOf } from "./extensionClient";
import { SideClient, type FilesCall } from "./sideClient";
import { DIFF, DIFF_BAR, DIFF_BODY, DIFF_COUNT, DIFF_FILL, DIFF_HEAD, DIFF_HEADS, DIFF_HEADS_INLINE, DIFF_HOST, DIFF_LEGEND_A, DIFF_LEGEND_B, DIFF_MAP, DIFF_MARK_ADDED, DIFF_MARK_MODIFIED, DIFF_MARK_REMOVED, DIFF_STATE } from "./diffLook";
import { sameMarks, type DiffMark } from "./diffMap";
import { markStyle } from "./ChangeStrip";
import { checkSides, DiffError, overEditor, overLimit, readSide, sideOf, tooLarge, type SideSpec } from "./diffSides";
import { languageOf, loadLanguage } from "./languages";
import { focusForEditorView } from "./reveal";
import { docKey, errorOf, findDocument } from "./session";
import { t } from "./strings";
import { keepSettledA, settledSideA } from "./diffSettled";
import { keptIdOf, shortHash } from "./keptWidget";
import { keptRead, keptStore } from "../state/kept";

/** Commands sent before the editors are drawn, kept until they are. */
const MAX_WAITING = 16;

/** The change the person stood on ("Change 2 of 3"), per diff (its path and sides): drawn there again. */
const keptCurrent = keptStore("diff.current", -1, keptRead.number(-1, 1_000_000), { scope: "workspace", max: 100 });

/** One side, once known: its text now, and the document it follows (a `doc` side). */
type SideState =
  | { kind: "loading" }
  | { kind: "failed"; code: string; message: string }
  | { kind: "ready"; doc: EditorDocument | null; text?: Text };

type Phase = { kind: "loading" } | { kind: "failed"; code: string; message: string } | { kind: "ready" };

const MARK = { added: DIFF_MARK_ADDED, removed: DIFF_MARK_REMOVED, modified: DIFF_MARK_MODIFIED };

const failed = (e: unknown): SideState => ({ kind: "failed", ...errorOf(e) });

/** The hunk a step from nowhere lands on: the first going forward, the last going back. */
const edgeHunk = (by: 1 | -1, count: number): number => (by > 0 ? 0 : count - 1);

/** A `doc` side's state, read from the document's reactive info. */
function docSide(doc: EditorDocument | undefined, label: string): SideState {
  if (!doc) return { kind: "failed", code: "no-doc", message: `${label || "A side"}: no such document is open.` };
  const phase = doc.info.phase;
  if (phase.kind === "loading") return { kind: "loading" };
  if (phase.kind === "failed") return { kind: "failed", code: phase.code, message: phase.message };
  if (phase.kind === "binary") return { kind: "failed", code: "binary", message: `${label || "A side"} is not text.` };
  if (doc.info.mode === "window") return { kind: "failed", code: "too-large", message: overEditor(label).message };
  // A cut text is less than the file's: not compared, and never resolved into (diffSides.ts).
  if (doc.info.readOnlyReason !== null) return { kind: "failed", code: doc.info.readOnlyReason, message: `${label || "A side"} has a line too long for the editor to hold whole.` };
  return { kind: "ready", doc };
}

export const DiffView: Part = (props) => {
  const id = () => props.node.id;
  const path = () => textOf(props.node.props.path);
  const resolve = () => props.node.props.mode === "resolve";
  const emit = (name: string, payload: unknown) => { props.ctx.rt.event(id(), name, payload); };
  const call = (handler: string, args: Record<string, unknown>) => props.ctx.rt.callBackend(handler, args);
  /** Files' backend, whoever placed the diff: the relay of the `files.editor.*` slots is Files'. */
  const filesCall: FilesCall = (handler, args) => callPlugin(props.ctx.workspace, FILES_PLUGIN, handler, args);

  // The sides, parsed again only when their JSON changes (a view that sets the same prop again).
  const sidesJson = createMemo(() => JSON.stringify([props.node.props.a ?? null, props.node.props.b ?? null]));
  const sides = createMemo(() => {
    const [a, b] = JSON.parse(sidesJson()) as [unknown, unknown];
    return { a: sideOf(a), b: sideOf(b) };
  });
  const label = (side: DiffSideName) => sides()[side]?.label || t(side === "a" ? "diff.sideA" : "diff.sideB");

  // A `source` side is read once per spec (and per Retry); a `doc` side follows the document.
  const [retries, setRetries] = createSignal(0);
  const [read, setRead] = createSignal<{ a?: SideState; b?: SideState }>({});
  createEffect(on([sides, retries], ([s]) => {
    setRead({});
    let live = true;
    onCleanup(() => { live = false; });
    for (const name of ["a", "b"] as const) {
      const spec = s[name];
      if (spec?.kind !== "source") continue;
      readSide(call, spec).then(
        (text) => { if (live) setRead((r) => ({ ...r, [name]: { kind: "ready", doc: null, text } })); },
        (e: unknown) => { if (live) setRead((r) => ({ ...r, [name]: failed(e) })); },
      );
    }
  }));

  const sideState = (name: DiffSideName, spec: SideSpec): SideState => {
    if (spec.kind === "source") return read()[name] ?? { kind: "loading" };
    retries(); // Retry looks the document up again.
    return docSide(findDocument(docKey(props.ctx.workspace, props.ctx.plugin, spec.doc)), spec.label);
  };

  const phase = createMemo<Phase>(
    () => {
      const s = sides();
      const bad = checkSides(s.a, s.b, resolve());
      if (bad || !s.a || !s.b) return { kind: "failed", code: bad?.code ?? "bad-side", message: bad?.message ?? "" };
      const a = sideState("a", s.a);
      const b = sideState("b", s.b);
      for (const side of [a, b]) if (side.kind === "failed") return side;
      if (a.kind === "loading" || b.kind === "loading") return { kind: "loading" };
      return { kind: "ready" };
    },
    { kind: "loading" },
    { equals: (x, y) => x.kind === y.kind && (x.kind !== "failed" || (y.kind === "failed" && x.code === y.code && x.message === y.message)) },
  );

  // Every failure is told once, as the event `error`.
  createEffect(on(phase, (p) => { if (p.kind === "failed") emit("error", { code: p.code, message: p.message }); }));

  // The layout: the view's, or split from the `regular` width of the diff's own box.
  const [box, setBox] = createSignal<HTMLElement>();
  const [roomy, setRoomy] = createSignal(true);
  createEffect(() => {
    const el = box();
    if (el) onCleanup(observeSizeClass(el, (size) => { setRoomy(size !== "compact"); }));
  });
  const layout = () => {
    const asked = props.node.props.layout;
    if (asked === "split" || asked === "inline") return asked;
    return roomy() ? "split" : "inline";
  };

  /**
   * "Ask about these lines" on b's selection, offered when b is the working tree (a Git side read
   * at `worktree` or `index`): `owners` names who wrote the file's lines as they are on disk. A
   * commit's lines are not those. The folder is the side's own (a worktree's slug).
   */
  const askFor = (): ((lines: AskedLines) => void) | null => {
    const b = sides().b;
    if (b?.kind !== "source") return null;
    const { ref, folder } = b.args;
    if (ref !== "worktree" && ref !== "index") return null;
    return (lines) => { void askAboutLines(lines, props.ctx.workspace, typeof folder === "string" ? folder : null); };
  };

  // The editors, built when both sides are ready and again when the layout or the sides change.
  const [host, setHost] = createSignal<HTMLElement>();
  const [editors, setEditors] = createSignal<DiffEditors | null>(null);
  const [count, setCount] = createSignal(0);
  const [current, setCurrent] = createSignal(-1);
  const [marks, setMarks] = createSignal<readonly DiffMark[]>([]);
  const [generation, setGeneration] = createSignal(0);
  const [drawFailure, setDrawFailure] = createSignal<DiffError | null>(null);
  let sentCount = -1;
  /** This diff's kept id (its path and sides), null when nothing is kept (keptWidget.ts). */
  const keptId = () => keptIdOf(props.ctx, `diff-${shortHash(`${path()}\n${sidesJson()}`)}`);
  /** In `resolve`: keeps side a's copy, with the hunks settled by Use b (diffSettled.ts). */
  let keepA: (() => void) | null = null;

  const refresh = () => {
    const ed = editors();
    if (!ed) return;
    keepA?.();
    const n = ed.chunks().length;
    const at = ed.cursorHunk();
    const next = ed.marks();
    batch(() => {
      setCount(n);
      if (!sameMarks(marks(), next)) setMarks(next);
      if (at >= 0) setCurrent(at);
      else if (current() >= n) setCurrent(n - 1);
    });
    if (n !== sentCount) {
      sentCount = n;
      emit("hunks", { count: n });
    }
  };
  // Many transactions of one edit (the merge view adds its own) make one refresh.
  let refreshQueued = false;
  const flushRefresh = () => {
    refreshQueued = false;
    untrack(refresh);
  };
  const queueRefresh = () => {
    if (refreshQueued) return;
    refreshQueued = true;
    queueMicrotask(flushRefresh);
  };

  const whitespace = (): DiffWhitespace => {
    const w = props.node.props.whitespace;
    return (DIFF_WHITESPACE as readonly unknown[]).includes(w) ? (w as DiffWhitespace) : "all";
  };
  /** Long lines wrap unless the view says `wrap: false`. */
  const wrap = () => props.node.props.wrap !== false;
  /** The component's own rows (labels or legend, the change bar): hidden by `controls: false`, never in `resolve`, whose bar holds Use a and Use b. */
  const ownRows = () => resolve() || props.node.props.controls !== false;
  const fill = () => props.node.props.fill === true;

  // Where the person is among the changes, told as the event `current` whenever it or the count
  // changes: what a view that draws the controls itself shows.
  let sentCurrent = "";
  createEffect(() => {
    if (!editors()) {
      sentCurrent = "";
      return;
    }
    const at = { index: current(), count: count() };
    const key = `${at.index}/${at.count}`;
    if (key === sentCurrent) return;
    sentCurrent = key;
    emit("current", at);
  });
  // The change stood on is kept; a diff built again starts from -1, which is not written.
  createEffect(() => {
    const at = current();
    const kept = untrack(keptId);
    if (editors() && at >= 0 && kept !== null) keptCurrent.set(kept, at);
  });

  createEffect(on([phase, layout, host, generation, () => props.node.props.language, path, whitespace, wrap], ([p, lay, el]) => {
    setDrawFailure(null);
    if (p.kind !== "ready" || !el) return;
    const s = untrack(sides);
    const r = untrack(read);
    if (!s.a || !s.b) return;
    const docOf = (spec: SideSpec, state: SideState | undefined): EditorDocument | null => {
      if (spec.kind === "doc") return findDocument(docKey(props.ctx.workspace, props.ctx.plugin, spec.doc)) ?? null;
      return state?.kind === "ready" ? state.doc : null;
    };
    const aDoc = docOf(s.a, r.a);
    const bDoc = docOf(s.b, r.b);
    // A document's text as it is now; a source's as read.
    const sideText = (d: EditorDocument | null, state: SideState | undefined) => d?.state?.doc ?? (state?.kind === "ready" ? state.text : undefined);
    const aText = sideText(aDoc, r.a);
    const bText = sideText(bDoc, r.b);
    if (!aText || !bText) return;
    if (overLimit(aText, bText)) {
      const e = tooLarge(aText.length + bText.length);
      setDrawFailure(e);
      emit("error", { code: e.code, message: e.message });
      return;
    }
    // Side b is where the working-tree file is shown: a followed document answers through its own
    // client; a text read by the plugin (Git's working copy), through a client of its own, which asks
    // Files' backend (the side's `file` and `extensions`). A side showing another revision has none.
    let sideClient: SideClient | null = null;
    let ide: IdeLayer | null = null;
    if (bDoc) {
      ide = { client: extensionClientOf(bDoc), emit };
    } else if (s.b.kind === "source" && typeof s.b.file === "string" && s.b.extensions?.length) {
      sideClient = new SideClient({ path: s.b.file, slots: s.b.extensions, call: filesCall, onError: (e) => { emit("error", e); } });
      ide = { client: sideClient, emit };
    }
    let live = true;
    let built: DiffEditors | null = null;
    onCleanup(() => {
      live = false;
      keepA = null;
      built?.destroy();
      sideClient?.destroy();
      setEditors(null);
      setMarks([]);
      sentCount = -1;
    });
    const isResolve = untrack(resolve);
    // In `resolve`, side a is drawn with the hunks already settled by Use b (diffSettled.ts).
    const aKey = JSON.stringify(s.a);
    const aDrawn = isResolve && bDoc ? settledSideA(bDoc, aKey, aText) : aText;
    void loadLanguage(languageOf(props.node.props.language, path()), path()).then((language) => {
      if (!live) return;
      built = createDiffEditors({
        ide: ide ? { b: ide } : {},
        onView: (side, view) => { if (side === "b") sideClient?.attach(view); },
        host: el,
        layout: lay,
        a: aDrawn,
        b: bText,
        aDoc,
        bDoc,
        resolve: isResolve,
        whitespace: untrack(whitespace),
        wrap: untrack(wrap),
        language,
        keys: hunkKeys,
        labels: { a: label("a"), b: label("b") },
        onChange: queueRefresh,
        onDesync: redraw,
        onUse: useAt,
        path: path(),
        ask: untrack(askFor),
      });
      const drawn = built;
      if (isResolve && bDoc) keepA = () => { keepSettledA(bDoc, aKey, aText, drawn.aText()); };
      // The change the person stood on, when the diff still has it and no step waits: the cursor
      // goes back to it, the focus stays where it is.
      const kept = untrack(keptId);
      const at = kept === null || waiting.length > 0 ? -1 : keptCurrent.get(kept);
      const restore = at >= 0 && at < drawn.chunks().length;
      if (restore) drawn.show(at, () => undefined);
      // One step: `current` is told once, with this diff's count, not the last one's.
      batch(() => {
        setEditors(drawn);
        setCurrent(-1);
        refresh();
        if (restore && current() < 0) setCurrent(at);
      });
      for (const c of waiting.splice(0)) command(c.name, c.args);
    });
  }));

  /**
   * Moves to the next or previous hunk. The person's key or button focuses its side; a view's
   * `next-hunk`/`previous-hunk` (`fromView`) only as the focus rule allows (focusGate.ts), and never
   * when the view draws the controls itself (`controls: false`): its own button, or its showing
   * a file's first change, leaves the focus where it is, so the view's single-key commands still work.
   */
  const step = (by: 1 | -1, fromView = false) => {
    const ed = editors();
    const n = count();
    if (!ed || n === 0) return;
    const at = current();
    const next = at < 0 ? edgeHunk(by, n) : (at + by + n) % n;
    setCurrent(next);
    ed.show(next, focusOf(fromView));
  };
  const focusOf = (fromView: boolean): ((side: EditorView) => void) => {
    if (!fromView) return (side) => { side.focus(); };
    return ownRows() ? focusFromView : () => undefined;
  };
  /** A click on a mark of the change map: that hunk becomes the current one and is shown. */
  const go = (index: number) => {
    const ed = editors();
    if (!ed) return;
    setCurrent(index);
    ed.show(index, (side) => { side.focus(); });
  };
  /** A view's command focuses a side only as the focus rule allows (the view's root, read when it runs). */
  const focusFromView = (side: EditorView) => { focusForEditorView(side, props.ctx.root()); };
  const hunkKeys = [
    { key: "F7", run: () => { step(1); return true; } },
    { key: "Shift-F7", run: () => { step(-1); return true; } },
  ];
  /** The layout was desynchronised from the documents: built again after the transaction. */
  const redraw = () => { queueMicrotask(() => { setGeneration((g) => g + 1); }); };
  /** Use a / Use b on hunk `at`: the bar's buttons (the current one) and the right-click menu. */
  const useAt = (at: number, side: DiffSideName) => {
    const ed = editors();
    if (!ed || at < 0 || !resolve()) return;
    if (ed.use(at, side)) emit("hunk", { index: at, action: side === "a" ? "use-a" : "use-b" });
  };
  const use = (side: DiffSideName) => { useAt(current(), side); };

  const waiting: { name: string; args: Record<string, unknown> }[] = [];
  const command = (name: string, args: Record<string, unknown>): boolean => {
    if (!(DIFF_COMMANDS as readonly string[]).includes(name)) return false;
    const ed = editors();
    if (!ed) {
      if (waiting.length < MAX_WAITING) waiting.push({ name, args });
      return true;
    }
    if (name === "next-hunk") step(1, true);
    else if (name === "previous-hunk") step(-1, true);
    else if (args.side !== "a" && args.side !== "b") emit("error", { code: "bad-args", message: "use-all: side must be \"a\" or \"b\"." });
    else if (!resolve()) emit("error", { code: "bad-mode", message: "use-all needs mode \"resolve\"." });
    else ed.useAll(args.side);
    return true;
  };
  onMount(() => { onCleanup(props.ctx.rt.registerTarget(id(), command)); });

  const countText = () => {
    const n = count();
    if (n === 0) return t("diff.none");
    if (current() >= 0) return t("diff.current", { current: current() + 1, count: n });
    return n === 1 ? t("diff.hunk") : t("diff.hunks", { count: n });
  };
  const failure = () => {
    const p = phase();
    const drawn = drawFailure();
    if (drawn) return { code: drawn.code, message: drawn.message };
    return p.kind === "failed" ? p : null;
  };

  return (
    <section
      ref={setBox}
      class={fill() ? DIFF_FILL : DIFF}
      aria-label={t("diff.region", { path: path(), a: label("a"), b: label("b") })}
      data-node={id()}
      data-key-scope="editor"
      data-layout={layout()}
      data-wrap={wrap() ? "" : undefined}
      data-fill={fill() ? "" : undefined}
      data-mode={resolve() ? "resolve" : "view"}
      // keys/typing.ts's TYPING_REGION: side a, read-only beside the side typed in, takes no single-key command.
      data-key-typing={resolve() ? "" : undefined}
      data-phase={failure() ? "failed" : phase().kind}
      data-hunks={editors() ? count() : undefined}
    >
      <Switch>
        <Match when={failure()}>
          {(f) => (
            <div class={DIFF_STATE} role="alert">
              <span>{f().code === "too-large" ? t("diff.tooLarge", { path: path(), reason: f().message }) : t("diff.failed", { path: path(), message: f().message })}</span>
              <Show when={f().code !== "too-large" && f().code !== "bad-side"}>
                <Button onPress={() => setRetries((n) => n + 1)}>{t("editor.retry")}</Button>
                <InvestigateError surface="editor" area="Diff view" message={t("diff.failed", { path: path(), message: f().message })} details={{ Path: path(), Code: f().code }} />
              </Show>
            </div>
          )}
        </Match>
        <Match when={phase().kind === "loading"}>
          <output class={cx("block", DIFF_STATE)}>{t("diff.loading", { path: path() })}</output>
        </Match>
        <Match when={phase().kind === "ready"}>
          <Show when={ownRows()}>
            <Show
              when={layout() === "split"}
              fallback={
                <div class={DIFF_HEADS_INLINE}>
                  <span class={DIFF_LEGEND_A}>{t("diff.legendA", { label: label("a") })}</span>
                  <span class={DIFF_LEGEND_B}>{t("diff.legendB", { label: label("b") })}</span>
                </div>
              }
            >
              <div class={DIFF_HEADS}>
                <For each={["a", "b"] as const}>{(side) => <span class={DIFF_HEAD} data-diff-side={side}>{label(side)}</span>}</For>
              </div>
            </Show>
            <div class={DIFF_BAR} data-resolve={resolve() ? "" : undefined} role="toolbar" aria-label={t("diff.changes")}>
              <span class={DIFF_COUNT} role="status" aria-live="polite">{countText()}</span>
              <IconButton icon="arrow-up" size="small" label={t("diff.previous")} disabled={count() === 0} onPress={() => { step(-1); }} data-diff-action="previous" />
              <IconButton icon="arrow-down" size="small" label={t("diff.next")} disabled={count() === 0} onPress={() => { step(1); }} data-diff-action="next" />
              <Show when={resolve()}>
                <Button size="small" disabled={current() < 0} onPress={() => { use("a"); }} data-diff-action="use-a">{t("diff.use", { label: label("a") })}</Button>
                <Button size="small" disabled={current() < 0} onPress={() => { use("b"); }} data-diff-action="use-b">{t("diff.use", { label: label("b") })}</Button>
              </Show>
            </div>
          </Show>
          <div class={DIFF_BODY}>
            <div ref={setHost} class={DIFF_HOST} />
            <Show when={marks().length > 0}>
              <div class={DIFF_MAP} aria-hidden="true" data-diff-map>
                <Index each={marks()}>
                  {(m) => <button type="button" tabindex="-1" class={MARK[m().kind]} style={markStyle(m())} data-change={m().kind} onClick={() => { go(m().index); }} />}
                </Index>
              </div>
            </Show>
          </div>
        </Match>
      </Switch>
    </section>
  );
};
