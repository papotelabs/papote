// What the person does in a log with keys, the pointer and the clipboard (wiki: Log widget,
// "Accessibility", "Find and filter", "Links", "Selection and copy"): the current line (↑ ↓, Page
// Up and Down, Home, End follows), Enter on its links (one opens, several offer a menu), Ctrl F
// and F3, Esc; a click on a link (never after a drag), the right-click menu, Ctrl A as a kept
// selection, copy built from the model, and the `selection` event. The drawing's state is given.

import type { LogMatchOptions } from "@papote/plugin";
import type { Accessor, Setter } from "solid-js";
import type { Throttled } from "../editor/throttle";
import type { MenuEntry, MenuFacts } from "../ui/lib/contextMenu";
import { copyText } from "../ui/lib/textMenu";
import type { HeldLine } from "./buffer";
import { allText, pointOf, shownText, textBetween, type LogPoint } from "./copy";
import { activateLink, drawnText, linkOfElement, linkText } from "./interact";
import type { LinkSpan } from "./links";
import { logMenuEntries } from "./logMenu";
import { lineLinks } from "./LogRows";
import type { LogModel } from "./model";
import type { LogEntry } from "./store";
import { t, tn } from "./strings";

/** Several links on the current line: the menu Enter opens to choose one. */
export interface LinkChoice {
  n: number;
  at: { x: number; y: number };
  links: { n: number; link: LinkSpan; text: string }[];
}

/** A pointer that moved this far since it went down selected text: no link opens. */
const DRAG_PX = 4;
/** The `selection` event once nothing is selected (wiki: Log widget, "Events"). */
const NO_SELECTION = { from: 0, to: 0, lines: 0 } as const;

export interface KeysContext {
  scroller: () => HTMLDivElement | undefined;
  entry: LogEntry;
  model: LogModel;
  rowH: () => number;
  locale: () => string;
  ansi: () => boolean;
  cwd: () => string;
  /** What a copied line starts with: its time and a space, when the time column is shown (timeColumn.ts). */
  timePrefix: (line: HeldLine) => string;
  emit: (name: string, payload: unknown) => void;
  say: (text: string) => void;
  rowCount: Accessor<number>;
  lineAtRow: (i: number) => number;
  rowOf: (n: number) => number;
  shown: (n: number) => boolean;
  firstRowOnScreen: () => number;
  lastRowOnScreen: () => number;
  cursor: Accessor<number | null>;
  setCursor: Setter<number | null>;
  modelSel: Accessor<{ from: number; to: number } | null>;
  setModelSel: Setter<{ from: number; to: number } | null>;
  setPins: Setter<number[]>;
  setFollow: (on: boolean, by: "person" | "view") => void;
  following: Accessor<boolean>;
  revealLine: (n: number, align: "start" | "center" | "nearest", byPerson: boolean) => void;
  setLinkChoice: Setter<LinkChoice | null>;
  sendSelection: Throttled<{ from: number; to: number; lines: number }>;
  findMoved: () => void;
  filterByPerson: () => void;
  /** Brings the filter's and find's indexes up to the buffer now (a key may come before the next frame). */
  sync: () => void;
  /** Scrolls line `n` to the middle at the next frame, once the rows are placed. */
  revealSoon: (n: number) => void;
}

export function createLogKeys(c: KeysContext) {
  const buffer = () => c.entry.buffer;
  let findField: HTMLInputElement | undefined;
  let down: { x: number; y: number } | null = null;
  /** The browser's selection had an end in this log's rows at the last `selectionchange`. */
  let selectedHere = false;

  const prefix = c.timePrefix;
  const shownOnly = () => (c.entry.filter.active ? c.shown : undefined);
  /** The browser's selection's two ends in the model, when both are in this log's rows. */
  const selectionEnds = (): [LogPoint, LogPoint] | null => {
    const sel = window.getSelection();
    const el = c.scroller();
    if (!sel || sel.isCollapsed || !el?.contains(sel.anchorNode) || !el.contains(sel.focusNode)) return null;
    const a = pointOf(sel.anchorNode, sel.anchorOffset);
    const f = pointOf(sel.focusNode, sel.focusOffset);
    return a && f ? [a, f] : null;
  };
  /** What a copy takes: the kept selection, else the browser's (null: none here). */
  const selected = (): { text: string; lines: number } | null => {
    const kept = c.modelSel();
    if (kept) return textBetween(buffer(), { line: kept.from, offset: 0 }, { line: kept.to, offset: Infinity }, c.ansi(), prefix, shownOnly());
    const ends = selectionEnds();
    return ends ? textBetween(buffer(), ends[0], ends[1], c.ansi(), prefix, shownOnly()) : null;
  };
  const copied = (result: { text: string; lines: number }) => {
    void copyText(result.text).then((ok) => { if (ok) c.say(tn("say.copied", result.lines, c.locale())); });
  };
  const copyAll = () => { copied(selected() ?? allText(buffer(), c.ansi(), prefix, shownOnly())); };

  const select = (from: number, to: number) => {
    const b = buffer();
    const lo = Math.max(b.first, Math.min(from, to));
    const hi = Math.min(b.total, Math.max(from, to));
    if (hi < lo) return;
    window.getSelection()?.removeAllRanges();
    c.setModelSel({ from: lo, to: hi });
    c.sendSelection({ from: lo, to: hi, lines: countShown(lo, hi) });
    c.revealLine(lo, "nearest", false);
  };
  const countShown = (from: number, to: number): number => {
    if (!c.entry.filter.active) return to - from + 1;
    return Math.max(0, c.entry.filter.indexOf(to + 1) - c.entry.filter.indexOf(from));
  };
  const selectAll = () => {
    const b = buffer();
    // Nothing shown (an empty log, or a filter that hides every line): nothing to select.
    const count = b.held === 0 ? 0 : countShown(b.first, b.total);
    if (count === 0) return;
    select(b.first, b.total);
    c.say(tn("say.selectedAll", count, c.locale()));
  };

  // The rows holding the browser selection's two ends stay drawn, so it keeps the selection.
  const onSelection = () => {
    const sel = window.getSelection();
    const el = c.scroller();
    if (!sel || sel.isCollapsed || !el?.contains(sel.anchorNode)) {
      c.setPins((p) => (p.length > 0 ? [] : p));
      // A selection in this log is gone (not replaced by a kept one, which sent its own range).
      if (selectedHere && !c.modelSel()) c.sendSelection(NO_SELECTION);
      selectedHere = false;
      return;
    }
    const ends = [pointOf(sel.anchorNode, sel.anchorOffset), pointOf(sel.focusNode, sel.focusOffset)];
    const lines = ends.flatMap((p) => (p ? [p.line] : []));
    c.setPins(lines);
    selectedHere = lines.length > 0;
    if (c.modelSel()) c.setModelSel(null);
    const [a, b] = [Math.min(...lines), Math.max(...lines)];
    if (lines.length === 2) c.sendSelection({ from: a, to: b, lines: countShown(a, b) });
  };

  const onCopy = (e: ClipboardEvent) => {
    const result = selected();
    if (!result || !e.clipboardData) return;
    e.clipboardData.setData("text/plain", result.text);
    e.preventDefault();
    c.say(tn("say.copied", result.lines, c.locale()));
  };

  const route = () => ({ buffer: buffer(), ansi: c.ansi(), cwd: c.cwd(), emit: c.emit, say: c.say });
  const activate = (n: number, link: LinkSpan) => { activateLink(route(), n, link); };

  /** Moves the current line by `delta` rows (from the screen's edge when there is none). */
  const moveCursor = (delta: number) => {
    const count = c.rowCount();
    if (count === 0) return;
    const now = c.cursor();
    const edge = delta > 0 ? c.firstRowOnScreen() - 1 : c.lastRowOnScreen() + 1;
    const from = now === null || !c.shown(now) ? edge : c.rowOf(now);
    const i = Math.max(0, Math.min(count - 1, from + delta));
    const n = c.lineAtRow(i);
    c.setCursor(n);
    c.revealLine(n, "nearest", true);
  };
  /** Enter: the current line's link opens; several, a menu of them. */
  const enter = () => {
    const n = c.cursor();
    const line = n === null ? undefined : buffer().line(n);
    if (n === null || !line) return;
    const links = lineLinks(line, c.ansi());
    const text = drawnText(buffer(), n, c.ansi());
    const only = links[0];
    if (!only) { c.say(t("say.noLink")); return; }
    if (links.length === 1) { activate(n, only); return; }
    const row = c.scroller()?.querySelector<HTMLElement>(`[data-line="${String(n)}"]`)?.getBoundingClientRect();
    c.setLinkChoice({ n, at: { x: (row?.left ?? 0) + 48, y: row?.bottom ?? 0 }, links: links.map((link) => ({ n, link, text: text.slice(link.from, link.to) })) });
  };

  const go = (forward: boolean) => {
    const f = c.entry.finder;
    c.sync();
    // From the current line, else the first on screen (the newest when the rows are not placed yet).
    const onScreen = c.lineAtRow(c.firstRowOnScreen());
    const from = c.cursor() ?? (onScreen > 0 ? onScreen : buffer().total);
    const m = f.go(forward, from);
    c.findMoved();
    if (!m) return;
    c.setCursor(m.line);
    c.setFollow(false, "person");
    c.revealSoon(m.line);
    // A match far along a long line: the row scrolls sideways to it once drawn.
    requestAnimationFrame(() => {
      const el = c.scroller();
      const hit = el?.querySelector<HTMLElement>('[data-log-hit="current"]');
      if (!el || !hit) return;
      const box = el.getBoundingClientRect();
      const r = hit.getBoundingClientRect();
      if (r.left < box.left + 120 || r.right > box.right - 20) el.scrollLeft += r.left - box.left - box.width / 2;
    });
  };
  const openFind = (query: string | undefined, options: Partial<LogMatchOptions> | undefined, byPerson: boolean) => {
    c.model.openFind(query, options);
    c.findMoved();
    if (byPerson) queueMicrotask(() => { findField?.focus(); findField?.select(); });
  };
  const closeFind = (byPerson: boolean) => {
    c.model.closeFind();
    c.entry.finder.unsetCurrent();
    c.findMoved();
    if (byPerson) c.scroller()?.focus();
  };

  /** Keys anywhere in the widget: Ctrl F, F3. */
  const onWidgetKey = (e: KeyboardEvent) => {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      openFind(undefined, undefined, true);
    } else if (e.key === "F3" && c.model.find().open && !e.defaultPrevented) {
      e.preventDefault();
      go(!e.shiftKey);
    }
  };
  /** Keys in the log itself. */
  const onKey = (e: KeyboardEvent) => {
    const el = c.scroller();
    if (!el) return;
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === "a") {
      e.preventDefault();
      selectAll();
      return;
    }
    if (e.key === "Escape") {
      if (c.modelSel()) { c.setModelSel(null); c.sendSelection(NO_SELECTION); }
      else if (c.model.find().open) closeFind(true);
      return;
    }
    if (mod || e.altKey) return;
    const page = Math.max(1, Math.floor(el.clientHeight / c.rowH()) - 1);
    switch (e.key) {
      case "ArrowDown": e.preventDefault(); moveCursor(1); return;
      case "ArrowUp": e.preventDefault(); moveCursor(-1); return;
      case "PageDown": e.preventDefault(); moveCursor(page); return;
      case "PageUp": e.preventDefault(); moveCursor(-page); return;
      case "Home": e.preventDefault(); c.setCursor(c.rowCount() > 0 ? c.lineAtRow(0) : null); el.scrollTo({ top: 0 }); return;
      case "End":
        e.preventDefault();
        c.setCursor(c.rowCount() > 0 ? c.lineAtRow(c.rowCount() - 1) : null);
        c.setFollow(true, "person");
        return;
      case "Enter": e.preventDefault(); enter(); return;
    }
  };

  const onPointerDown = (e: PointerEvent) => {
    down = { x: e.clientX, y: e.clientY };
    if (c.modelSel()) { c.setModelSel(null); c.sendSelection(NO_SELECTION); }
  };
  /** A click (or a middle click) on a link activates it, unless the pointer moved to select. */
  const onClick = (e: MouseEvent) => {
    if (e.button !== 0 && e.button !== 1) return;
    const target = e.target instanceof Element ? e.target : null;
    if (!target?.closest("[data-log-link]")) return;
    e.preventDefault();
    const moved = down !== null && Math.hypot(e.clientX - down.x, e.clientY - down.y) > DRAG_PX;
    const sel = window.getSelection();
    if (moved || (sel !== null && !sel.isCollapsed)) return;
    const found = linkOfElement(buffer(), target, c.ansi());
    if (found) activate(found.n, found.link);
  };

  /** The right-click menu: what is under the pointer decides Copy line and the link's entries. */
  const menu = (facts: MenuFacts): MenuEntry[] => {
    const row = facts.target.closest<HTMLElement>("[data-line]");
    const n = row ? Number(row.dataset.line) : c.cursor();
    const line = n === null ? undefined : buffer().line(n);
    const link = linkOfElement(buffer(), facts.target, c.ansi());
    return logMenuEntries(
      { selection: selected() !== null, shown: c.entry.filter.active ? c.rowCount() : null, held: buffer().held, line: line ? n : null, link: link !== null, locale: c.locale() },
      {
        copy: () => { const s = selected(); if (s) copied(s); },
        copyAll,
        selectAll,
        copyLine: () => { if (line) copied({ text: prefix(line) + shownText(line, c.ansi()), lines: 1 }); },
        openLink: () => { if (link) activate(link.n, link.link); },
        copyLink: () => { if (link) void copyText(linkText(link.link)); },
      },
    );
  };

  return {
    onWidgetKey,
    onKey,
    onCopy,
    onSelection,
    onPointerDown,
    onClick,
    menu,
    copyAll,
    select,
    activate,
    go,
    openFind,
    closeFind,
    setFindField: (el: HTMLInputElement) => { findField = el; },
    filterByPerson: c.filterByPerson,
  };
}
