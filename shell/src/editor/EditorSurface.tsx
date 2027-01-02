// The CodeMirror view of a loaded document: made when the widget shows it, destroyed when it
// goes (the document keeps the state, undo history and scroll). Its keys belong to the `editor`
// focus scope (`data-key-scope` on the widget): Mod+S, Mod+F, Mod+H, F3 are taken here, so the
// window's keymap never sees them; Mod+K and Mod+, stay the shell's (reserved, in capture).
// In window mode (a huge file) the view holds a page: line numbers are the file's, scrolling
// near the page's edge loads the next (window.ts), the file has its own scroll bar
// (WindowScroll.tsx) and the find bar searches the disk (windowFind.ts).

import { defaultKeymap, historyKeymap, indentWithTab } from "@codemirror/commands";
import { indentOnInput, indentUnit } from "@codemirror/language";
import { search } from "@codemirror/search";
import { Compartment, EditorState, type Extension, type TransactionSpec } from "@codemirror/state";
import {
  drawSelection,
  dropCursor,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  type KeyBinding,
  type ViewUpdate,
} from "@codemirror/view";
import type { EditorOptions } from "@papote/plugin";
import { createEffect, createSignal, createUniqueId, on, onCleanup, onMount, Show, untrack } from "solid-js";
import type { SetStoreFunction } from "solid-js/store";
import { widgetCompartment, type EditorDocument } from "./document";
import { createBufferFind } from "./bufferFind";
import { changeMapMoved, changeMapOf, sameMap, type MapMark } from "./changeMap";
import { ChangeStrip } from "./ChangeStrip";
import { editorMenu } from "./editMenu";
import { contextMenu, SEPARATOR, type MenuEntry } from "../ui/lib/contextMenu";
import { inlayHintsOn } from "./codeHints";
import { codeSurface, navigationEntries } from "./codeSurface";
import { askAboutLines } from "./askAboutStart";
import type { AskedLines } from "./askAbout";
import { askEntries, findEntries, menuPos, proposalEntries, proposalOf } from "./editorMenus";
import { extensionClientOf } from "./extensionClient";
import { contributionsOf } from "./extensionField";
import { findMarks, seedOf, type FindEngine, type FindModel } from "./find";
import { FindBar } from "./FindBar";
import { languageOf, loadLanguage } from "./languages";
import { isLive, retireView } from "./liveView";
import { CM_HOST, ED_BODY } from "./look";
import { fileLine } from "./page";
import { lineColOf, onScreen, placeOf, reveal, ringField, scrollToStart, startScroll, type OnScreen } from "./reveal";
import { t } from "./strings";
import { throttle } from "./throttle";
import { followScroll, withLines } from "./window";
import { createWindowFind } from "./windowFind";
import { proposalKeys, proposalView, type Settle } from "./proposalView";
import { settleProposal } from "./sync";
import { WindowScroll } from "./WindowScroll";
import { selectionFacts } from "./selectionFacts";
import { presetEntries, type EditorPlace } from "./selectionPresets";
import { usePlacePresets } from "./placePresets";
import { SelectionWand } from "./SelectionWand";
import { placeHistory } from "./placeHistory";
import { runPreset } from "../state/preparedStart";
import { navigate, settingsHref, workspaceParam } from "../state/router";

/** How long the find bar waits after typing in the text before it counts again. */
const RECOUNT_MS = 150;

export interface SurfaceProps {
  doc: EditorDocument;
  path: string;
  language: unknown;
  readOnly: boolean;
  options: EditorOptions;
  find: FindModel;
  setFind: SetStoreFunction<FindModel>;
  locale: string;
  /** Sends an event to the view (only those it listens to go). */
  emit: (name: string, payload: unknown) => void;
  /** Whether the view listens to event `name` (the keys and buttons of `history` are the editor's only then). */
  listens?: (name: string) => boolean;
  /** Ctrl S: the widget's save (the view's `save` event, or a save at once). */
  onSave: () => void;
  /** The view, once made; null when it goes. */
  onView: (view: EditorView | null) => void;
  /** The node's `menu` place: its presets on a selection (right-click and the floating wand). */
  place: EditorPlace | null;
}

/** Window mode hides CodeMirror's vertical scroll bar, which would measure the page only. */
const windowLook = EditorView.theme({ ".cm-scroller::-webkit-scrollbar": { width: "0" } });

/** Line numbers as the file counts them (a page's are offset, page.ts). */
const fileLineNumbers = () => lineNumbers({ formatNumber: (n, state) => String(fileLine(state, n)) });

/** The options as extensions; each left out keeps the default. `long`: a page with a very long line, never wrapped. */
function optionsOf(o: EditorOptions, long = false): Extension {
  const tab = typeof o.tabSize === "number" && o.tabSize >= 1 && o.tabSize <= 16 ? Math.floor(o.tabSize) : 4;
  return [
    EditorState.tabSize.of(tab),
    indentUnit.of(o.indentWithTabs === true ? "\t" : " ".repeat(tab)),
    o.wrap === true && !long ? EditorView.lineWrapping : [],
    o.lineNumbers === false ? [] : [fileLineNumbers(), highlightActiveLineGutter()],
    o.highlightActiveLine === false ? [] : highlightActiveLine(),
    inlayHintsOn.of(o.inlayHints !== false),
  ];
}

export function EditorSurface(props: SurfaceProps) {
  let host!: HTMLDivElement;
  /** The id of the editor window mode's scroll bar moves. */
  const hostId = createUniqueId();
  let queryField: HTMLInputElement | undefined;
  const [view, setView] = createSignal<EditorView | null>(null);
  const [docTick, setDocTick] = createSignal(0);
  const [selTick, setSelTick] = createSignal(0);
  /** The selection, the viewport, the geometry or the scroll moved: the floating wand follows. */
  const [layoutTick, setLayoutTick] = createSignal(0);
  const presetsAt = usePlacePresets(() => props.place);
  /** Window mode: the file lines on screen, for the file's scroll bar. */
  const [screen, setScreen] = createSignal<OnScreen>({ first: 1, last: 1, top: 0 });
  const windowed = () => props.doc.info.mode === "window";
  /** Buffer mode: where the change marks are in the whole file, for the strip along the scroll bar. */
  const [changeMap, setChangeMap] = createSignal<MapMark[]>([], { equals: sameMap });
  const mapChanges = (state: EditorState) => { if (!windowed()) setChangeMap(changeMapOf(contributionsOf(state), state.doc)); };
  /** The find bar's engine while it is open: F3 asks it. */
  let engine: FindEngine | null = null;
  const language = new Compartment();
  const options = new Compartment();
  const readOnly = new Compartment();
  const label = new Compartment();

  // Called from CodeMirror's listeners, not a tracking scope: they read the props when they run.
  /* eslint-disable solid/reactivity -- event callbacks, as an onClick is */
  const emit = (name: string, payload: unknown) => { props.emit(name, payload); };
  const sendChange = throttle((change: { rev: number; lines: number }) => { emit("change", change); }, 250, false);
  const sendSelection = throttle((state: EditorState) => {
    const main = state.selection.main;
    const anchor = lineColOf(state, main.anchor);
    const head = lineColOf(state, main.head);
    emit("selection", { anchor, head, lines: Math.abs(head.line - anchor.line) + 1, chars: main.to - main.from });
  }, 100, true);
  const sendScroll = throttle((v: EditorView) => { emit("scroll", onScreen(v)); }, 100, true);
  const recount = throttle(() => setDocTick((n) => n + 1), RECOUNT_MS, false);
  const sendFind = throttle((payload: unknown) => { emit("find", payload); }, 250, false);
  /* eslint-enable solid/reactivity */

  const openFind = (replace: boolean) => {
    const v = view();
    if (!v) return;
    const seed = seedOf(v.state);
    if (seed !== "") props.setFind("query", seed);
    props.setFind({ open: true, showReplace: replace || props.find.showReplace });
    queueMicrotask(() => { queryField?.focus({ preventScroll: true }); queryField?.select(); });
  };
  const closeFind = () => {
    props.setFind("open", false);
    sendFind({ query: props.find.query, options: { ...props.find.options }, open: false });
    view()?.focus();
  };
  const findKey = (forward: boolean) => () => {
    if (!props.find.open || props.find.query === "" || !engine) openFind(false);
    else engine.go(forward);
    return true;
  };

  const settle: Settle = (id, action) => { settleProposal(props.doc, id, action); };
  const keys: KeyBinding[] = [
    // The mode of a drawn document does not change: a document read again draws a new surface.
    ...untrack(() => (windowed() ? [] : proposalKeys(settle))),
    { key: "Mod-s", preventDefault: true, run: () => { props.onSave(); return true; } },
    { key: "Mod-f", preventDefault: true, run: () => { openFind(false); return true; } },
    { key: "Mod-h", preventDefault: true, run: () => { openFind(true); return true; } },
    { key: "F3", preventDefault: true, run: findKey(true), shift: findKey(false) },
    {
      key: "Escape",
      run: () => {
        if (!props.find.open) return false;
        closeFind();
        return true;
      },
    },
  ];

  const onUpdate = (u: ViewUpdate) => {
    if (u.docChanged) {
      sendChange({ rev: props.doc.rev, lines: u.state.doc.lines });
      if (props.find.open) recount(undefined);
    }
    if (u.selectionSet) {
      sendSelection(u.state);
      setSelTick((n) => n + 1);
    }
    if (u.viewportChanged || u.geometryChanged) sendScroll(u.view);
    if (changeMapMoved(u)) mapChanges(u.state);
    if (props.place !== null && (u.selectionSet || u.viewportChanged || u.geometryChanged || u.docChanged)) setLayoutTick((n) => n + 1);
  };

  /**
   * The place's presets after the editor's own items, with a non-empty selection only; the facts,
   * the selected text included, read now from the buffer.
   */
  const placeEntries = (v: EditorView): MenuEntry[] => {
    const place = props.place;
    const workspace = place?.workspace ?? null;
    if (place === null || workspace === null) return [];
    const file = props.path;
    const facts = selectionFacts(v.state, file);
    if (facts === null) return [];
    return presetEntries(
      presetsAt(facts),
      // `papote.file` is the editor's own file (its `file:` link's path); `papote.selection` its selected text.
      (item) => { void runPreset({ workspace, place: place.place, context: facts, file }, item); },
      () => { navigate(settingsHref("workspace/prepared-conversations", workspace)); },
    );
  };

  /** "Ask about these lines": in the node's workspace, else the one on screen; the main checkout's folder. */
  const askLines = (lines: AskedLines) => {
    const workspace = props.place?.workspace ?? workspaceParam();
    if (workspace !== null) void askAboutLines(lines, workspace, null);
  };

  onMount(() => {
    const state = props.doc.state;
    if (!state) return;
    const saved = props.doc.scroll;
    const v = new EditorView({
      state,
      parent: host,
      dispatchTransactions: (trs, target) => {
        // A retired view, or one whose state is no longer the document's (another node drew it
        // since): what it sends is built on an old state and would undo the edits made since.
        if (!isLive(target) || trs[0]?.startState !== props.doc.state) return;
        target.update(trs);
        for (const tr of trs) props.doc.track(tr);
      },
    });
    v.dispatch({
      effects: widgetCompartment.reconfigure([
        keymap.of([...keys, indentWithTab, ...defaultKeymap, ...historyKeymap]),
        highlightSpecialChars(),
        drawSelection(),
        dropCursor(),
        indentOnInput(),
        search(),
        findMarks,
        ringField,
        startScroll,
        placeHistory((name) => props.listens?.(name) === true, emit),
        // The shared code surface: theme, brackets, language, and (buffer mode) the IDE layer.
        codeSurface({ language: language.of([]), ide: windowed() ? null : { client: extensionClientOf(props.doc), emit, panels: true } }),
        options.of(optionsOf(props.options, props.doc.info.page?.long === true)),
        windowed() ? windowLook : proposalView(settle),
        readOnly.of(EditorState.readOnly.of(props.readOnly)),
        label.of(EditorView.contentAttributes.of({ "aria-label": t("editor.label", { path: props.path }) })),
        EditorView.updateListener.of(onUpdate),
      ]),
    });
    // The place it was left at, taken in the first measure; a command sent before (a `reveal`
    // waiting for the text) comes after, and its scroll wins. Asked once the widget's own
    // extensions are in, not as the view's `scrollTo`: they bring the editor's phrases, and
    // CodeMirror draws a view whose phrases change from scratch, forgetting a scroll asked before.
    if (saved) v.dispatch({ effects: scrollToStart(saved.pos, saved.top, saved.left) });
    const dispatcher = (spec: TransactionSpec) => { v.dispatch(spec); };
    props.doc.dispatcher = dispatcher;
    // The proposal under the pointer | Undo, Redo | Cut, Copy, Paste | Select all, through
    // CodeMirror (editMenu.ts) | Find, Replace. The editor has no Go to line yet.
    contextMenu(v.contentDOM, (facts): MenuEntry[] => {
      const at = menuPos(v, facts);
      const p = windowed() ? null : proposalOf(v.state, facts, at);
      return [
        ...(windowed() ? [] : navigationEntries(v, facts)),
        ...(p ? proposalEntries(p, settle, props.readOnly) : []),
        SEPARATOR,
        ...editorMenu(v),
        SEPARATOR,
        ...findEntries(!props.readOnly && !windowed(), openFind),
        ...askEntries(v, props.path, askLines),
        ...placeEntries(v),
      ];
    });
    // Window mode: once a frame, where the screen is (the file's scroll bar) and whether the
    // page must move.
    let frame: number | null = null;
    const onFrame = () => {
      frame = null;
      if (!windowed() || !v.scrollDOM.isConnected) return;
      setScreen(onScreen(v));
      void followScroll(props.doc, v);
    };
    const onScroll = () => {
      sendScroll(v);
      if (props.place !== null) setLayoutTick((n) => n + 1);
      if (windowed() && frame === null) frame = requestAnimationFrame(onFrame);
    };
    v.scrollDOM.addEventListener("scroll", onScroll, { passive: true });
    mapChanges(v.state); // The marks the document already holds (it outlives its node).
    setView(v);
    props.onView(v);
    if (windowed()) frame = requestAnimationFrame(onFrame);
    onCleanup(() => {
      if (frame !== null) cancelAnimationFrame(frame);
      if (v.scrollDOM.isConnected) props.doc.scroll = placeOf(v);
      if (props.doc.dispatcher === dispatcher) props.doc.dispatcher = null;
      v.scrollDOM.removeEventListener("scroll", onScroll);
      for (const t of [sendChange, sendSelection, sendScroll, recount, sendFind]) t.cancel();
      props.onView(null);
      setView(null);
      retireView(v);
    });
  });

  // Props the view may change at any time.
  createEffect(on(() => [{ ...props.options }, props.doc.info.page?.long === true] as const, ([o, long]) => {
    view()?.dispatch({ effects: options.reconfigure(optionsOf(o, long)) });
  }, { defer: true }));
  // A page swapped in moves the screen's lines.
  createEffect(on(() => props.doc.info.page, () => { const v = view(); if (v && windowed()) setScreen(onScreen(v)); }, { defer: true }));
  createEffect(on(() => props.readOnly, (ro) => { view()?.dispatch({ effects: readOnly.reconfigure(EditorState.readOnly.of(ro)) }); }, { defer: true }));
  createEffect(on(() => props.path, (path) => {
    view()?.dispatch({ effects: label.reconfigure(EditorView.contentAttributes.of({ "aria-label": t("editor.label", { path }) })) });
  }, { defer: true }));
  createEffect(() => {
    const v = view();
    if (!v) return;
    // A page with a very long line (a minified file) gets no syntax colours.
    const id = props.doc.info.page?.long === true ? "text" : languageOf(props.language, props.path);
    let current = true;
    onCleanup(() => { current = false; });
    loadLanguage(id, props.path).then(
      (ext) => { if (current) v.dispatch({ effects: language.reconfigure(ext) }); },
      () => undefined, // A pack that fails to load leaves plain text.
    );
  });

  /** Window mode's scroll bar: the line becomes the first on screen, the page loaded around it. */
  const goTo = (line: number) => {
    const v = view();
    if (!v) return;
    void withLines(props.doc, line, line, () => {
      if (isLive(v)) reveal(v,{ line, to: undefined, col: undefined, ring: false, align: "start", top: 0, cursor: false });
    });
  };

  /** The find bar with the engine of the mode: the buffer, or the file on disk; made under the bar's owner. */
  const findBar = (v: EditorView) => {
    const onFind = (payload: unknown) => { sendFind(payload); };
    const found = windowed()
      ? createWindowFind({ doc: props.doc, view: v, model: props.find, selTick, onFind })
      : createBufferFind({ view: v, model: props.find, readOnly: () => props.readOnly, docTick, selTick, onFind });
    engine = found;
    onCleanup(() => { if (engine === found) engine = null; });
    return (
      <FindBar
        engine={found}
        model={props.find}
        setModel={props.setFind}
        path={props.path}
        locale={props.locale}
        queryRef={(el) => { queryField = el; }}
        onClose={closeFind}
      />
    );
  };

  return (
    <>
      <Show when={windowed()} fallback={<div class={CM_HOST} ref={host} />}>
        <div class={ED_BODY}>
          <div class={CM_HOST} ref={host} id={hostId} />
          <WindowScroll
            controls={hostId}
            path={props.path}
            locale={props.locale}
            lines={props.doc.info.page?.lines ?? 1}
            first={screen().first}
            last={screen().last}
            goTo={goTo}
          />
        </div>
      </Show>
      {/* Before the find bar: its marks leave the track's start half to this strip (look.ts's FSCROLL). */}
      <ChangeStrip marks={changeMap()} />
      <Show when={props.find.open ? view() : null} keyed>
        {(v) => findBar(v)}
      </Show>
      <Show when={view()} keyed>
        {(v) => (
          <Show when={props.place}>
            {(place) => <SelectionWand view={v} place={place()} path={props.path} tick={layoutTick} />}
          </Show>
        )}
      </Show>
    </>
  );
}
