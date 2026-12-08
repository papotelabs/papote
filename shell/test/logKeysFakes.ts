// A log's keys and pointer (src/log/LogKeys.ts) over a real buffer, filter, finder and model, with
// the rows on screen drawn as LogWidget draws them (`data-line` rows, text in `.log-x`) in jsdom,
// and every effect on the widget recorded. Used by logKeys.test.ts and logKeysCopy.test.ts.

import type { LogTimestamps } from "@papote/plugin";
import { createRoot, createSignal } from "solid-js";
import { LogBuffer, type HeldLine } from "../src/log/buffer";
import { LogFilter, NO_FILTER } from "../src/log/filter";
import { LogFinder } from "../src/log/finder";
import { createLogKeys, type KeysContext, type LinkChoice } from "../src/log/LogKeys";
import { NO_OPTIONS } from "../src/log/match";
import { createLogModel } from "../src/log/model";
import type { LogEntry } from "../src/log/store";

export interface Harness {
  keys: ReturnType<typeof createLogKeys>;
  ctx: KeysContext;
  entry: LogEntry;
  scroller: HTMLDivElement;
  /** What `scrollTo` was called with. */
  scrolls: unknown[];
  /** Line numbers in the order of the calls. */
  revealed: { n: number; align: string; byPerson: boolean }[];
  followCalls: { on: boolean; by: string }[];
  sent: { from: number; to: number; lines: number }[];
  said: string[];
  emitted: { name: string; payload: unknown }[];
  pins: () => number[];
  linkChoice: () => LinkChoice | null;
  revealSoon: number[];
  /** Draws rows `from`..`to` (shown ones only) into the scroller. */
  draw: (from: number, to: number) => void;
  /** Applies a filter's text to the entry, as the toolbar does. */
  filterBy: (text: string) => void;
  dispose: () => void;
}

export interface HarnessInit {
  lines?: string[];
  ansi?: boolean;
  timestamps?: LogTimestamps;
  /** First and last row on screen. */
  screen?: [number, number];
  clientHeight?: number;
  rowH?: number;
  noScroller?: boolean;
  following?: boolean;
}

export function makeHarness(init: HarnessInit = {}): Harness {
  const buffer = new LogBuffer({ lines: 100_000, bytes: 1 << 24 }, () => 1_000);
  if (init.lines && init.lines.length > 0) buffer.appendLines(init.lines.map((text) => ({ text, ts: 1_000 })));
  const entry: LogEntry = { key: "w\np\nl", buffer, filter: new LogFilter(), finder: new LogFinder(), ui: null, ansi: init.ansi ?? true, emit: null, viewMax: null };

  const scroller = document.createElement("div");
  Object.defineProperty(scroller, "clientHeight", { configurable: true, value: init.clientHeight ?? 100 });
  const scrolls: unknown[] = [];
  Object.defineProperty(scroller, "scrollTo", { configurable: true, value: (to: unknown) => { scrolls.push(to); } });
  scroller.tabIndex = 0;
  document.body.append(scroller);

  const revealed: Harness["revealed"] = [];
  const followCalls: Harness["followCalls"] = [];
  const sent: Harness["sent"] = [];
  const said: string[] = [];
  const emitted: Harness["emitted"] = [];
  const revealSoon: number[] = [];

  return createRoot((dispose) => {
    const emit = (name: string, payload: unknown) => { emitted.push({ name, payload }); };
    const model = createLogModel({ entry, wrap: false, timestamps: init.timestamps ?? "off", lineNumbers: () => true, emit });
    const [cursor, setCursor] = createSignal<number | null>(null);
    const [modelSel, setModelSel] = createSignal<{ from: number; to: number } | null>(null);
    const [pins, setPins] = createSignal<number[]>([]);
    const [following, setFollowing] = createSignal(init.following ?? true);
    const [linkChoice, setLinkChoice] = createSignal<LinkChoice | null>(null);
    const filtered = () => entry.filter.active;
    const rowCount = () => (filtered() ? entry.filter.count : buffer.held);
    const lineAtRow = (i: number) => (filtered() ? (entry.filter.lineAt(i) ?? 0) : buffer.first + i);
    const rowOf = (n: number) => (filtered() ? entry.filter.indexOf(n) : n - buffer.first);
    const shown = (n: number) => !filtered() || entry.filter.has(n);
    const sendSelection = Object.assign((v: { from: number; to: number; lines: number }) => { sent.push(v); }, { cancel: () => undefined });
    const ctx: KeysContext = {
      scroller: () => (init.noScroller ? undefined : scroller),
      entry,
      model,
      rowH: () => init.rowH ?? 20,
      locale: () => "en",
      ansi: () => entry.ansi,
      cwd: () => "repo",
      timePrefix: (line: HeldLine) => (model.timestamps() === "off" || line.ts === undefined ? "" : "00:00:01 "),
      emit,
      say: (text) => { said.push(text); },
      rowCount,
      lineAtRow,
      rowOf,
      shown,
      firstRowOnScreen: () => init.screen?.[0] ?? 0,
      lastRowOnScreen: () => init.screen?.[1] ?? 0,
      cursor,
      setCursor,
      modelSel,
      setModelSel,
      setPins,
      setFollow: (on, by) => { followCalls.push({ on, by }); setFollowing(on); },
      following,
      revealLine: (n, align, byPerson) => { revealed.push({ n, align, byPerson }); },
      setLinkChoice,
      sendSelection,
      findMoved: () => undefined,
      filterByPerson: () => undefined,
      sync: () => { entry.filter.update(buffer); entry.finder.update(buffer, filtered() ? shown : undefined); },
      revealSoon: (n) => { revealSoon.push(n); },
    };
    const keys = createLogKeys(ctx);
    const draw = (from: number, to: number) => {
      scroller.replaceChildren();
      for (let n = from; n <= to; n += 1) {
        const line = buffer.line(n);
        if (!line || !shown(n)) continue;
        const row = document.createElement("div");
        row.dataset.line = String(n);
        const text = document.createElement("span");
        text.className = "log-x";
        text.textContent = line.text;
        row.append(text);
        scroller.append(row);
      }
    };
    const filterBy = (text: string) => {
      model.setFilter({ text, options: NO_OPTIONS, levels: NO_FILTER.levels });
      entry.filter.update(buffer);
    };
    return {
      keys, ctx, entry, scroller, scrolls, revealed, followCalls, sent, said, emitted, pins, linkChoice, revealSoon, draw, filterBy,
      dispose: () => { dispose(); scroller.remove(); window.getSelection()?.removeAllRanges(); },
    };
  });
}

/** A keydown as the browser sends it. */
export function key(k: string, mods: { ctrl?: boolean; meta?: boolean; alt?: boolean; shift?: boolean; repeat?: boolean } = {}): KeyboardEvent {
  return new KeyboardEvent("keydown", { key: k, ctrlKey: mods.ctrl ?? false, metaKey: mods.meta ?? false, altKey: mods.alt ?? false, shiftKey: mods.shift ?? false, repeat: mods.repeat ?? false, cancelable: true });
}

/** Selects the text of `scroller` from row `a` at offset `ao` to row `b` at `bo`. */
export function selectRows(scroller: HTMLElement, a: number, ao: number, b: number, bo: number): void {
  const textOf = (n: number) => {
    const node = scroller.querySelector(`[data-line="${String(n)}"] .log-x`)?.firstChild;
    if (!node) throw new Error(`row ${String(n)} is not drawn`);
    return node;
  };
  const sel = window.getSelection();
  if (!sel) throw new Error("no selection");
  sel.removeAllRanges();
  sel.setBaseAndExtent(textOf(a), ao, textOf(b), bo);
}

export const lines = (count: number, text: (i: number) => string = (i) => `line ${String(i)}`): string[] =>
  Array.from({ length: count }, (_, i) => text(i + 1));
