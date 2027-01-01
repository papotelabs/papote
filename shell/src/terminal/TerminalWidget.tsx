// The terminal the shell draws (wiki: Terminal widget): xterm.js in a box it fits to whole cells,
// fed by a `TerminalWire` (session.ts runs the stream). Keys go out as input bytes, but for the
// zoom keys and F6, which the widget keeps; its colours are the `--term-*` tokens, read again when
// the theme switches. xterm is loaded the first time a terminal is drawn (xtermLoad.ts).
// A node out of sight for 5 s detaches and disposes its xterm; back in sight it opens one again and
// is given a snapshot. Ctrl Shift F opens find (find.ts, TerminalFindBar.tsx), whose counts the
// widget's polite region says. Links are the shell's own provider (linkProvider.ts, links.ts).
// Copy and paste (Ctrl Shift C and V, copyOnSelect, bracketed paste, the multi-line question) are
// clipboardControl.ts's; the right-click menu (terminalMenu.ts) calls its `copy` and `pasteFromClipboard`.
// Built: steps 12, 13, find, links, copy and paste, the right-click menu (14); bell, title and the
// rest of the reserved keys step 15.

import type { TerminalMatchOptions } from "@papote/plugin";
import type { ITerminalOptions, Terminal } from "@xterm/xterm";
import { Match, Show, Switch, createEffect, createSignal, on, onCleanup, onMount, untrack } from "solid-js";
import { InvestigateError } from "../ui/InvestigateButton";
import { themeMode } from "../state/theme";
import { Button } from "../ui/lib/Button";
import { viewMayFocus } from "../ui/lib/focusGate";
import { leaveFocus } from "../ui/lib/focusLeave";
import { Spinner } from "../ui/lib/layout";
import { cellOf, fitCells } from "./fit";
import { Announcer } from "../plugins/announce";
import { createTerminalFind, FIND_LIMIT } from "./find";
import { macKeys } from "./links";
import { oscLinkHandler, terminalLinkProvider, type LinkRoute } from "./linkProvider";
import { openLogUrl } from "../log/open";
import { TerminalFindBar } from "./TerminalFindBar";
import { copiedText, createTerminalClipboard } from "./clipboardControl";
import { createTerminalMenu, cursorAt } from "./terminalMenu";
import { activateLink } from "./linkProvider";
import { copyText } from "../ui/lib/textMenu";
import { isMenuKey } from "../ui/lib/menuKey";
import { TerminalPasteDialog } from "./TerminalPasteDialog";
import { binaryBytes, isCopyKey, isFindKey, isLeaveKey, isPasteKey, textBytes, zoomKeyOf, zoomed, type ZoomKey } from "./input";
import { observeShown } from "../ui/plugins/viewShown";
import { TERM, TERM_LIVE, TERM_PASTE_NOTE, TERM_SCREEN, TERM_BAR, TERM_BAR_BOTTOM, TERM_BAR_TEXT, TERM_BAR_TOP, TERM_HOST, TERM_HOST_HIDDEN, TERM_HOST_VIEWER, TERM_NOTE } from "./look";
import { createTerminalSession, type Emit } from "./session";
import { keepFontSize, keepTerminalFind, keptFontSize, keptTerminalFind } from "./keptTerminal";
import { t } from "./strings";
import { findColours, onThemeSwitch, TERM_MIN_CONTRAST, terminalTheme, tokensOf } from "./theme";
import type { TerminalWire } from "./wire";

/** What a view's commands drive (RemoteTerminal.tsx). */
export interface TerminalApi {
  focus(): void;
  clear(): void;
  scroll(to: "top" | "bottom"): void;
  selectAll(): void;
  clearSelection(): void;
  zoom(zoom: ZoomKey): void;
  refit(): void;
  openFind(query?: string, options?: Partial<TerminalMatchOptions>): void;
  closeFind(): void;
  findGo(forward: boolean): void;
}

export interface TerminalWidgetProps {
  /** Read once: a widget attaches on one wire for its life. */
  wire: TerminalWire;
  session: string;
  label: string;
  readOnly: boolean;
  /** The prop's size, already in range; a zoom moves from it. */
  fontSize: number;
  /** Absent: the shell's code font (`--font-mono`). */
  fontFamily?: string;
  cursorStyle: "block" | "bar" | "underline";
  cursorBlink: boolean;
  scrollback: number;
  placeholder: string;
  autoFocus: boolean;
  /** A plugin view's terminal: its view's root, so `autoFocus` and the `focus` command follow focusGate.ts. */
  focusRoot?: () => Element | undefined;
  /** Detect links in the output. Default true. */
  links?: boolean;
  /** The workspace-relative folder relative paths resolve against; absent, a `link` event has no `resolved`. */
  cwd?: string;
  /** Copy a selection as soon as it is made. Default false. */
  copyOnSelect?: boolean;
  /** Ask before a paste holding a newline outside bracketed paste. Default true. */
  warnMultilinePaste?: boolean;
  /** The widget's DOM id. */
  id: string;
  locale?: string;
  emit: Emit;
  onApi?: (api: TerminalApi) => void;
  /** The frame element, once drawn (a view's anchor for its tooltips and menus). */
  frameRef?: (el: HTMLFieldSetElement) => void;
  /** Where the zoom and the find bar are kept (editor/keptWidget.ts); absent or null: nowhere. Read once. */
  keptId?: string | null;
}

const REDUCED = "(prefers-reduced-motion: reduce)";
/** The width of xterm's overview ruler, beside the scroll bar, where find marks its matches. */
const RULER_WIDTH = 8;
/** How long a node out of sight stays attached before it lets go of its stream and its xterm. */
export const HIDDEN_DETACH_MS = 5000;

/** Whether motion is reduced, followed live. */
function reducedMotion() {
  const media = typeof matchMedia === "function" ? matchMedia(REDUCED) : null;
  const [reduced, setReduced] = createSignal(media?.matches ?? false);
  const change = (e: MediaQueryListEvent) => setReduced(e.matches);
  media?.addEventListener("change", change);
  onCleanup(() => media?.removeEventListener("change", change));
  return reduced;
}

export function TerminalWidget(props: TerminalWidgetProps) {
  let frame: HTMLFieldSetElement | undefined;
  let host: HTMLDivElement | undefined;
  let term: Terminal | null = null;
  let disposed = false;
  const [opened, setOpened] = createSignal(false);
  // Read once, as the session: where the zoom and the find bar are kept (keptTerminal.ts).
  const keptId = untrack(() => props.keptId ?? null);
  const [fontSize, setFontSize] = createSignal(untrack(() => keptFontSize(keptId, props.fontSize)));
  // The view's size set again puts the zoom back, the kept one too.
  createEffect(on(() => props.fontSize, (size) => { setFontSize(size); keepFontSize(keptId, size, size); }, { defer: true }));
  const reduced = reducedMotion();
  const announcer = new Announcer({ now: () => Date.now(), later: (fn, ms) => { setTimeout(fn, ms); } });
  onCleanup(() => { announcer.stop(); });
  const find = createTerminalFind({
    emit: (name, payload) => { props.emit(name, payload); },
    say: (text) => { announcer.say(text, false); },
    locale: () => props.locale,
    initial: keptTerminalFind(keptId),
    onState: (state) => { keepTerminalFind(keptId, state); },
  });
  onCleanup(() => { find.dispose(); });
  let findField: HTMLInputElement | undefined;
  /** The person opened find: its field takes the focus, its query selected. */
  const openFind = () => {
    find.open(undefined, undefined, true);
    queueMicrotask(() => { findField?.focus(); findField?.select(); });
  };
  const closeFind = () => { find.close(); term?.focus(); };
  /** The view asks for the focus (`autoFocus`, the `focus` command): only as focusGate.ts allows. */
  const viewFocus = () => {
    if (!term || !frame) return;
    if (props.focusRoot && !viewMayFocus(frame, props.focusRoot())) return;
    term.focus();
  };
  const [linkTip, setLinkTip] = createSignal<string | null>(null);
  const links: LinkRoute = {
    enabled: () => props.links !== false,
    cwd: () => props.cwd,
    emit: (name, payload) => { props.emit(name, payload); },
    say: (text) => { announcer.say(text, false); },
    tooltip: setLinkTip,
    hovered: (link) => { menu.hover(link); },
    open: openLogUrl,
    mac: macKeys(),
    locale: () => props.locale,
  };
  const osc = oscLinkHandler(links);
  const canInput = () => !props.readOnly && session.state.holder && session.state.phase === "live";
  const clip = createTerminalClipboard({
    term: () => term,
    canInput,
    input: (bytes) => { session.input(bytes); },
    say: (text) => { announcer.say(text, false); },
    emit: (name, payload) => { props.emit(name, payload); },
    warnMultilinePaste: () => props.warnMultilinePaste !== false,
    copyOnSelect: () => props.copyOnSelect === true,
  });
  const menu = createTerminalMenu({
    mouseReporting: () => (term?.modes.mouseTrackingMode ?? "none") !== "none",
    facts: () => ({ selection: copiedText(term) !== "", canPaste: canInput() }),
    ops: {
      copy: () => { void clip.copy(); },
      paste: () => { void clip.pasteFromClipboard(); },
      selectAll: () => { term?.selectAll(); },
      clear: () => { term?.clear(); },
      find: openFind,
      openLink: (link) => { activateLink(links, link); },
      copyLink: (text) => { void copyText(text).then((ok) => { if (ok) announcer.say(t("term.copied"), false); }); },
    },
  });

  const session = createTerminalSession({
    // eslint-disable-next-line solid/reactivity -- read once (see `wire`)
    wire: props.wire,
    screen: {
      write: (data, parsed) => { if (term) term.write(data, parsed); else parsed(); },
      resize: (cols, rows) => { if (term && (term.cols !== cols || term.rows !== rows)) term.resize(cols, rows); },
    },
    emit: (name, payload) => { props.emit(name, payload); },
    frame: (fn) => {
      const handle = requestAnimationFrame(fn);
      return () => { cancelAnimationFrame(handle); };
    },
  });

  /** Measures the box against xterm's cell and hands the session the cells that fit. */
  const fit = () => {
    if (!term || !host) return;
    const style = getComputedStyle(host);
    const box = {
      width: host.clientWidth - Number.parseFloat(style.paddingInlineStart) - Number.parseFloat(style.paddingInlineEnd),
      height: host.clientHeight - Number.parseFloat(style.paddingBlockStart) - Number.parseFloat(style.paddingBlockEnd),
    };
    const cells = fitCells(box, cellOf(host.querySelector(".xterm-screen"), { cols: term.cols, rows: term.rows }) ?? { width: 0, height: 0 });
    if (cells) session.fit(cells);
  };
  /** A fit after xterm has drawn its new cell (a font change). */
  const refit = () => { requestAnimationFrame(fit); };

  const options = (): ITerminalOptions => ({
    fontSize: fontSize(),
    fontFamily: props.fontFamily ?? (frame ? tokensOf(frame)("font-mono").trim() : "monospace"),
    cursorStyle: props.cursorStyle,
    cursorBlink: props.cursorBlink && !reduced(),
    scrollback: props.scrollback,
    disableStdin: props.readOnly,
    minimumContrastRatio: TERM_MIN_CONTRAST,
    macOptionIsMeta: true,
    fontWeightBold: "bold",
    drawBoldTextInBrightColors: false,
    overviewRuler: { width: RULER_WIDTH },
    linkHandler: osc,
  });

  const zoom = (z: ZoomKey, byPerson: boolean) => {
    const next = zoomed(fontSize(), z, props.fontSize);
    if (next === fontSize()) return;
    setFontSize(next);
    keepFontSize(keptId, next, props.fontSize);
    if (byPerson) props.emit("options", { fontSize: next });
  };

  const open = (x: typeof import("./xtermLoad")) => {
    if (!host || !frame) return;
    const box = host;
    const tm = x.createTerminal({ ...options(), theme: terminalTheme(tokensOf(frame)) });
    tm.open(host);
    // The cell is read off xterm's screen, which may take its size after this open while the box
    // stays as it is: the observer fits again whenever the screen's size changes.
    screen = host.querySelector(".xterm-screen");
    if (screen) observer?.observe(screen);
    try {
      const gl = new x.WebglAddon();
      gl.onContextLoss(() => { gl.dispose(); });
      tm.loadAddon(gl);
    } catch {
      // No WebGL context: xterm's DOM renderer draws instead.
    }
    const search = new x.SearchAddon({ highlightLimit: FIND_LIMIT });
    tm.loadAddon(search);
    const el = frame;
    find.attach(x.addonSearcher(search, () => findColours(tokensOf(el))));
    tm.registerLinkProvider(terminalLinkProvider(() => tm.buffer.active, links));
    // eslint-disable-next-line solid/reactivity -- a key handler: it reads the zoom when a key comes
    tm.attachCustomKeyEventHandler((e) => {
      const z = zoomKeyOf(e);
      if (z) {
        e.preventDefault();
        zoom(z, true);
        return false;
      }
      if (isCopyKey(e)) {
        e.preventDefault();
        void clip.copy();
        return false;
      }
      // Not prevented: the browser's paste event follows, which clipboardControl.ts takes.
      if (isPasteKey(e)) return false;
      if (isFindKey(e)) {
        e.preventDefault();
        openFind();
        return false;
      }
      if (isMenuKey(e) && e.type === "keydown") {
        e.preventDefault();
        menu.openByKey(tm.textarea ?? box, cursorAt(box, tm));
        return false;
      }
      if (isLeaveKey(e)) {
        e.preventDefault();
        if (tm.textarea) leaveFocus(tm.textarea, e.shiftKey);
        return false;
      }
      return true;
    });
    tm.onData((d) => { session.input(textBytes(d)); });
    tm.onBinary((d) => { session.input(binaryBytes(d)); });
    tm.textarea?.setAttribute("aria-label", props.label);
    term = tm;
    fit();
    setOpened(true);
    if (props.autoFocus) viewFocus();
  };

  let loading = false;
  let shown = true;
  /** Why xterm could not be loaded; null once it loads, or while it is tried again. */
  const [loadError, setLoadError] = createSignal<string | null>(null);
  /** Watches the box and xterm's screen: either one resized, the widget opens xterm or fits again. */
  let observer: ResizeObserver | undefined;
  /** xterm's screen element, watched while xterm is open. */
  let screen: Element | null = null;
  /** Opens xterm once the box has a size (xterm measures its font when it opens) and the node is in sight. */
  const ensureOpen = () => {
    if (term) { fit(); return; }
    if (loading || !shown || !host || host.clientWidth === 0 || host.clientHeight === 0) return;
    loading = true;
    setLoadError(null);
    void import("./xtermLoad").then((x) => {
      loading = false;
      if (!disposed && shown && !term) open(x);
    }, (err: unknown) => {
      // A failed load (a chunk the server no longer has, a dropped connection) says so, with Try
      // again; the next resize or showing tries again too.
      loading = false;
      console.error("terminal: xterm could not be loaded", err);
      if (!disposed) setLoadError(err instanceof Error ? err.message : String(err));
    });
  };
  /** Out of sight long enough: the stream and the xterm go; memory follows what is on screen. */
  const letGo = () => {
    session.detach();
    find.detach();
    setLinkTip(null);
    setOpened(false);
    if (screen) observer?.unobserve(screen);
    screen = null;
    term?.dispose();
    term = null;
  };

  onMount(() => {
    const watch = new ResizeObserver(ensureOpen);
    observer = watch;
    if (host) watch.observe(host);
    const unbindClipboard = host ? clip.bind(host) : () => undefined;
    const unbindMenu = host ? menu.bind(host) : () => undefined;
    let hiddenTimer: ReturnType<typeof setTimeout> | null = null;
    const unshown = frame ? observeShown(frame, (now) => {
      shown = now;
      if (hiddenTimer !== null) clearTimeout(hiddenTimer);
      hiddenTimer = null;
      if (now) ensureOpen();
      else hiddenTimer = setTimeout(() => { hiddenTimer = null; if (!shown) letGo(); }, HIDDEN_DETACH_MS);
    }) : () => undefined;
    onCleanup(() => {
      watch.disconnect();
      observer = undefined;
      unbindClipboard();
      unbindMenu();
      unshown();
      if (hiddenTimer !== null) clearTimeout(hiddenTimer);
    });
  });

  createEffect(on([opened, () => props.session, () => props.readOnly], ([o, s, readOnly]) => {
    if (o) void session.attach(s, readOnly);
  }));
  // Options and colours follow the props, the zoom and the theme.
  createEffect(() => {
    if (!opened() || !term || !frame) return;
    const next = options();
    const changedFont = term.options.fontSize !== next.fontSize || term.options.fontFamily !== next.fontFamily;
    term.options = next;
    if (changedFont) refit();
  });
  // The xterm opened later reads the theme then (open); one open now reads it again on a switch.
  onThemeSwitch(themeMode, () => {
    if (!term || !frame) return;
    term.options.theme = terminalTheme(tokensOf(frame));
    find.redraw();
  });
  createEffect(() => { if (opened()) term?.textarea?.setAttribute("aria-label", props.label); });

  // eslint-disable-next-line solid/reactivity -- handed over once, as the log hands its api
  props.onApi?.({
    focus: viewFocus,
    clear: () => term?.clear(),
    scroll: (to) => { if (to === "top") term?.scrollToTop(); else term?.scrollToBottom(); },
    selectAll: () => term?.selectAll(),
    clearSelection: () => term?.clearSelection(),
    zoom: (z) => { zoom(z, false); },
    refit: fit,
    openFind: (query, options) => { find.open(query, options); },
    closeFind: () => { find.close(); },
    findGo: (forward) => { find.go(forward); },
  });

  onCleanup(() => {
    disposed = true;
    session.dispose();
    term?.dispose();
    term = null;
  });

  const phase = () => session.state.phase;
  const retry = () => { void session.attach(props.session, props.readOnly); };
  const viewerText = () => {
    if (props.readOnly) return t("term.viewer");
    return session.state.heldElsewhere ? t("term.heldElsewhere") : t("term.unheld");
  };
  return (
    <fieldset
      ref={(el) => { frame = el; props.frameRef?.(el); }}
      id={props.id}
      class={TERM}
      aria-label={props.label}
      title={linkTip() ?? undefined}
      data-terminal=""
      data-phase={phase()}
      data-holder={session.state.holder ? "" : undefined}
      data-held-elsewhere={session.state.heldElsewhere ? "" : undefined}
      data-size={`${session.state.cols}x${session.state.rows}`}
      onFocusIn={() => { props.emit("focus", { on: true }); }}
      onFocusOut={(e) => { if (!frame?.contains(e.relatedTarget as Node | null)) props.emit("focus", { on: false }); }}
    >
      <Show when={(phase() === "live" || phase() === "ended") && !session.state.holder}>
        <div class={`${TERM_BAR} ${TERM_BAR_TOP}`} data-terminal-viewer="">
          <output class={TERM_BAR_TEXT}>{viewerText()}</output>
          <Show when={!props.readOnly && phase() === "live"}>
            <Button emphasis="low" data-terminal-hold="" onPress={() => { session.hold(); }}>
              {t("term.hold")}
            </Button>
          </Show>
        </div>
      </Show>
      <div class={TERM_SCREEN}>
        <div
          ref={host}
          class={TERM_HOST}
          classList={{ [TERM_HOST_HIDDEN]: phase() === "attaching" || phase() === "replaying", [TERM_HOST_VIEWER]: !session.state.holder }}
        />
        <Show when={find.state().open && opened()}>
          <TerminalFindBar find={find} queryRef={(el) => { findField = el; }} onClose={closeFind} />
        </Show>
      </div>
      <Show when={clip.note()}>
        {(note) => <p class={TERM_PASTE_NOTE} data-terminal-note="paste">{note()}</p>}
      </Show>
      <TerminalPasteDialog question={clip.question()} locale={props.locale} onAnswer={clip.answer} />
      <output class={TERM_LIVE} aria-live="polite" aria-atomic="true" data-terminal-live="">{announcer.spoken().polite}</output>
      <Switch>
        <Match when={loadError()}>
          {(why) => (
            <div class={TERM_NOTE} data-terminal-note="load-failed" role="alert">
              <p>{t("term.loadFailed")}</p>
              <p>{why()}</p>
              <Button emphasis="low" icon="refresh-cw" onPress={ensureOpen}>{t("term.retry")}</Button>
              <InvestigateError surface="terminal" area="Terminal: load" message={`${t("term.loadFailed")}\n${why()}`} />
            </div>
          )}
        </Match>
        <Match when={phase() === "idle"}>
          <div class={TERM_NOTE} data-terminal-note="idle"><p>{props.placeholder || t("term.placeholder")}</p></div>
        </Match>
        <Match when={phase() === "attaching" || phase() === "replaying"}>
          <div class={TERM_NOTE} data-terminal-note="attaching"><Spinner label={t("term.attaching")} /></div>
        </Match>
        <Match when={phase() === "refused" || phase() === "detached"}>
          <div class={TERM_NOTE} data-terminal-note={phase()} role="alert">
            <p>{phase() === "refused" ? t("term.refused") : t("term.detached")}</p>
            <Show when={phase() === "refused" ? session.state.message : null}>{(m) => <p>{m()}</p>}</Show>
            <Button emphasis="low" icon="refresh-cw" onPress={retry}>{t("term.retry")}</Button>
            <Show when={phase() === "refused"}>
              <InvestigateError surface="terminal" area="Terminal" message={[t("term.refused"), session.state.message ?? ""].filter((s) => s !== "").join("\n")} />
            </Show>
          </div>
        </Match>
      </Switch>
      <Show when={phase() === "ended"}>
        <output class={`${TERM_BAR} ${TERM_BAR_BOTTOM}`} data-terminal-ended="">
          {session.state.exitCode === null ? t("term.ended") : t("term.endedCode", { code: session.state.exitCode }, props.locale)}
        </output>
      </Show>
    </fieldset>
  );
}
