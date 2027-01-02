// The log widget's drawing (wiki: Log widget): the toolbar, the find bar, the scroller
// (`role="log"`, not a live region) with its virtual rows, the marker of dropped lines, find's
// marks on the scroll bar, and Jump to latest. It reads one buffer of the log store and draws once
// per animation frame whatever arrives: the filter's and find's indexes are brought up to date,
// the rows placed (wrap on: estimated heights corrected by measuring the rows drawn), and the
// place kept (following: the end; scrolled back: the first line on screen, even when the cap
// drops lines above). Keys, links and copy are in LogKeys.ts and interact.ts. Shell-side only:
// RemoteLog.tsx bridges a view's node to it.

import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, untrack } from "solid-js";
import { SCROLL_FOCUS } from "../ui/lib/scrollFocus";
import { throttle } from "../editor/throttle";
import { Announcer } from "../plugins/announce";
import { themeMode } from "../state/theme";
import { Button } from "../ui/lib/Button";
import { contextMenu } from "../ui/lib/contextMenu";
import { ROW_HEIGHT } from "../ui/lib/virtual";
import type { LogBuffer } from "./buffer";
import { parseColor, type Rgb } from "./contrast";
import { filterRanges } from "./filter";
import { atEnd } from "./follow";
import { nearestTop, RowLayout } from "./layout";
import { createWrapEstimate, findMarks, measureDrawnRows } from "./rowsMeasure";
import type { LogWidgetProps } from "./widgetTypes";
import { LinkChoiceMenu } from "./LinkChoiceMenu";
import { createLogKeys, type LinkChoice } from "./LogKeys";
import { LogFindBar } from "./LogFindBar";
import { DroppedMarker, LogRow, type RowsContext } from "./LogRows";
import { LogToolbar } from "./LogToolbar";
import { LOG, LOG_BODY, LOG_EMPTY, LOG_EMPTY_TITLE, LOG_JUMP, LOG_MARK_CUR, LOG_MARK_HIT, LOG_MARKS, LOG_PROBE, LOG_ROWS, LOG_SCROLL } from "./look";
import { createLogModel } from "./model";
import { t, tn } from "./strings";
import { createSummary } from "./summary";
import { createTimeColumn } from "./timeColumn";
import type { Mark, Range } from "./decorate";

/** Pixels above the first row and below the last (room for Jump to latest). */
const PAD_TOP = 4;
const PAD_BOTTOM = 40;
/** Screens drawn beyond the one in view, on each side. */
const EXTRA_SCREENS = 1;

export type { LogApi, LogWidgetProps } from "./widgetTypes";

export function LogWidget(props: LogWidgetProps) {
  // One log per widget: RemoteLog draws another widget when its node names another log.
  const entry = untrack(() => props.entry);
  const buffer = () => entry.buffer;
  const rowH = () => ROW_HEIGHT[props.density];
  const emit = untrack(() => props.emit);
  let scroller: HTMLDivElement | undefined;
  let rowsBox: HTMLDivElement | undefined;
  let probe: HTMLSpanElement | undefined;
  const model = createLogModel({ entry, wrap: untrack(() => props.wrap), timestamps: untrack(() => props.timestamps), lineNumbers: () => props.lineNumbers, emit });

  // What the frame draws: copies of the buffer's and the indexes' numbers, set once per frame.
  const [first, setFirst] = createSignal(buffer().first);
  const [held, setHeld] = createSignal(buffer().held);
  const [dropped, setDropped] = createSignal(buffer().dropped);
  /** Bumped each frame: rows read their record again (an open line may have grown). */
  const [tick, setTick] = createSignal(0, { equals: false });
  /** Bumped when the rows' places changed. */
  const [placed, setPlaced] = createSignal(0, { equals: false });
  /** Bumped when find's matches or the filter's shown lines changed. */
  const [found, setFound] = createSignal(0, { equals: false });
  const [rowCount, setRowCount] = createSignal(0);
  const [view, setView] = createSignal({ top: 0, height: 0 });
  const [following, setFollowing] = createSignal(untrack(() => props.follow));
  /** The newest line's number when following stopped: Jump to latest counts from it. */
  const [stoppedAt, setStoppedAt] = createSignal(buffer().total);
  const [pins, setPins] = createSignal<number[]>([]);
  /** The selection the widget keeps (Ctrl A, `select`): line numbers, the filter's shown ones. */
  const [modelSel, setModelSel] = createSignal<{ from: number; to: number } | null>(null);
  const [cursor, setCursor] = createSignal<number | null>(null);
  const [focused, setFocused] = createSignal(false);
  const [ground, setGround] = createSignal<Rgb | null>(null);
  const [linkChoice, setLinkChoice] = createSignal<LinkChoice | null>(null);
  const announcer = new Announcer({ now: () => Date.now(), later: (fn, ms) => { setTimeout(fn, ms); } });
  onCleanup(() => { announcer.stop(); });
  const say = (text: string) => { announcer.say(text, false); };
  const summary = createSummary({ on: () => props.announce === "summary" && focused(), buffer, locale: () => props.locale, say });

  const filtered = () => { found(); return entry.filter.active; };
  const total = () => first() + held() - 1;
  const base = () => PAD_TOP + (dropped() > 0 ? rowH() : 0);
  const layout = new RowLayout();
  const height = () => { placed(); return base() + layout.height + PAD_BOTTOM; };
  const newCount = () => Math.max(0, total() - stoppedAt());
  /** The `i`th row's line, and line `n`'s row (or the next shown one's). Read at draw time. */
  const lineAtRow = (i: number): number => (entry.filter.active ? (entry.filter.lineAt(i) ?? 0) : first() + i);
  const rowOf = (n: number): number => (entry.filter.active ? entry.filter.indexOf(n) : n - first());
  const shown = (n: number): boolean => !entry.filter.active || entry.filter.has(n);
  const topOf = (n: number) => { placed(); return base() + layout.top(rowOf(n)); };

  // Wrap: a row's height estimated from its cells over the columns the text has.
  const wrapped = createWrapEstimate(buffer, rowH);
  const configure = () => {
    layout.configure({ count: rowCount(), lineAt: lineAtRow, estimate: wrapped.estimate }, rowH(), model.wrap());
    setPlaced(0);
  };

  /** The line numbers drawn: the rows in view, a screen on each side, and the selection's ends. */
  const drawn = createMemo(() => {
    placed();
    const v = view();
    const count = rowCount();
    if (count === 0) return [];
    const screen = Math.max(1, Math.ceil(v.height / rowH()));
    const from = Math.max(0, layout.indexAt(v.top - base()) - screen * EXTRA_SCREENS);
    const to = Math.min(count, layout.indexAt(v.top + v.height - base()) + 1 + screen * EXTRA_SCREENS);
    const out: number[] = [];
    for (let i = from; i < to; i += 1) out.push(lineAtRow(i));
    const lo = out[0] ?? 0;
    const hi = out.at(-1) ?? 0;
    for (const p of pins()) if (p >= first() && p <= total() && (p < lo || p > hi) && shown(p)) out.push(p);
    return out;
  });

  // Where a scroll comes from: the widget's own moves are expected, the person's are not.
  let expected: number | null = null;
  const scrollTo = (top: number) => {
    if (!scroller) return;
    const max = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
    const next = Math.max(0, Math.min(max, Math.round(top)));
    if (Math.abs(scroller.scrollTop - next) < 1) return;
    expected = next;
    scroller.scrollTop = next;
  };
  const toEnd = () => { if (scroller) scrollTo(scroller.scrollHeight); };

  const setFollow = (on: boolean, by: "person" | "view") => {
    if (following() === on) return;
    setFollowing(on);
    if (on) toEnd();
    else setStoppedAt(total());
    emit("follow", { on });
    if (by === "person") say(on ? t("say.following") : t("say.stopped"));
  };

  // Events leave at their pace (scroll 100 ms, dropped once a second), the latest value each time.
  const sendScroll = throttle((range: { first: number; last: number }) => { emit("scroll", range); }, 100, true);
  const sendDropped = throttle(() => { untrack(() => {
    const b = buffer();
    const count = b.takeDropped();
    if (count > 0) emit("dropped", { count, first: b.first });
  }); }, 1000, true);
  const sendSelection = throttle((sel: { from: number; to: number; lines: number }) => { emit("selection", sel); }, 100, true);
  onCleanup(() => { sendScroll.cancel(); sendDropped.cancel(); sendSelection.cancel(); });

  let lastRange = { first: 0, last: 0 };
  const measure = () => {
    if (!scroller) return;
    setView({ top: scroller.scrollTop, height: scroller.clientHeight });
    if (rowCount() === 0) return;
    const firstOn = layout.indexAt(scroller.scrollTop - base());
    const lastOn = layout.indexAt(scroller.scrollTop + scroller.clientHeight - base() - 1);
    const range = { first: lineAtRow(firstOn), last: lineAtRow(Math.max(firstOn, lastOn)) };
    if (range.first === lastRange.first && range.last === lastRange.last) return;
    lastRange = range;
    sendScroll(range);
  };

  /** The first row on screen and how far into it the view starts. */
  const anchorNow = (): { line: number; offset: number } | null => {
    if (!scroller || following() || layout.count === 0) return null;
    const i = layout.indexAt(scroller.scrollTop - base());
    return { line: lineAtRow(i), offset: scroller.scrollTop - (base() + layout.top(i)) };
  };

  // One frame: the indexes brought up, the buffer's numbers copied, the rows placed, the place kept.
  let frame = 0;
  /** Whether "the lines you were reading were dropped" was said since the person last moved. */
  let lostSaid = false;
  let filterByPerson = false;
  let pendingReveal: number | null = null; // A find jump waiting for the rows to be placed.
  /** The buffer's epoch at the last frame: it rises at each `clear`. */
  let epoch = untrack(buffer).epoch;
  const keep = (anchor: { line: number; offset: number } | null, cleared: boolean) => {
    if (!scroller) return;
    if (following()) toEnd();
    else if (anchor && !cleared) {
      if (anchor.line < buffer().first) {
        scrollTo(0);
        // Said once: at the top of a flood the oldest line goes every frame.
        if (!lostSaid) say(t("say.lost"));
        lostSaid = true;
      } else scrollTo(base() + layout.top(rowOf(anchor.line)) + anchor.offset);
    }
  };
  const draw = () => {
    frame = 0;
    const b = buffer();
    const anchor = anchorNow();
    const cleared = b.epoch !== epoch;
    epoch = b.epoch;
    const filterMoved = entry.filter.update(b);
    const findMoved = entry.finder.update(b, entry.filter.active ? shown : undefined);
    publish(b, filterMoved || findMoved, cleared);
    configure();
    place(anchor, cleared);
    measure();
    summary.tick();
  };
  /** The buffer's numbers copied to the signals, what the frame announces said. */
  const publish = (b: LogBuffer, moved: boolean, cleared: boolean) => {
    setFirst(b.first);
    setHeld(b.held);
    setDropped(b.dropped);
    setRowCount(entry.filter.active ? entry.filter.count : b.held);
    setTick(0);
    if (moved) setFound(0);
    if (cleared) { setStoppedAt(b.total); setModelSel(null); setCursor(null); }
    if (b.dropped > 0) sendDropped(undefined);
    if (model.filterCounted(rowCount(), b.held) && filterByPerson) say(tn("log.shown", b.held, props.locale, { shown: rowCount() }));
    model.findCounted(entry.finder.invalid ? undefined : entry.finder.total);
    if (model.wrap() && scroller && probe) wrapped.measureColumns(scroller, probe);
  };
  /** The rows placed: the place kept (or a find jump made), the wrapped heights measured, the end followed. */
  const place = (anchor: { line: number; offset: number } | null, cleared: boolean) => {
    if (pendingReveal === null) keep(anchor, cleared);
    else {
      revealLine(pendingReveal, "center", false);
      pendingReveal = null;
    }
    // Wrapped rows just drawn are measured; a height that differed from its estimate moves those after it.
    if (model.wrap() && rowsBox && measureDrawnRows(layout, rowsBox)) {
      configure();
      keep(anchor, cleared);
      schedule();
    }
    // A log whose newest line is in view (it fits, or was cleared) follows, whatever stopped it.
    if (scroller && !following() && atEnd({ top: scroller.scrollTop, client: scroller.clientHeight, scrollHeight: scroller.scrollHeight }, rowH())) {
      setFollow(true, "view");
    }
  };
  const schedule = () => { if (frame === 0) frame = requestAnimationFrame(draw); };
  onCleanup(() => { if (frame !== 0) cancelAnimationFrame(frame); });

  createEffect(() => {
    const stop = buffer().listen(schedule);
    schedule();
    onCleanup(stop);
  });
  createEffect(on(() => props.follow, (v) => { setFollow(v, "view"); }, { defer: true }));
  createEffect(on(() => props.wrap, (v) => { model.setWrap(v, "view"); }, { defer: true }));
  createEffect(on(() => props.timestamps, (v) => { model.setTimestamps(v, "view"); }, { defer: true }));
  createEffect(on(() => [props.density, model.wrap(), model.filter(), model.find()], () => { layout.forgetMeasured(); schedule(); }, { defer: true }));
  // The text find and the filter match is the text as shown: another `ansi` indexes them again.
  createEffect(() => {
    const ansi = props.ansi;
    if (entry.ansi === ansi) return;
    entry.ansi = ansi;
    entry.finder.restart();
    entry.filter.set(entry.filter.filter);
    schedule();
  });

  // The ground's colour, read again when the theme changes.
  createEffect(on(themeMode, () => {
    queueMicrotask(() => {
      if (scroller) setGround(parseColor(getComputedStyle(scroller).getPropertyValue("--log-ground")));
    });
  }));

  const onScroll = () => {
    if (!scroller) return;
    const own = expected !== null && Math.abs(scroller.scrollTop - expected) < 2;
    expected = null;
    measure();
    if (model.wrap()) schedule();
    if (own) return;
    lostSaid = false;
    const end = atEnd({ top: scroller.scrollTop, client: scroller.clientHeight, scrollHeight: scroller.scrollHeight }, rowH());
    if (end !== following()) setFollow(end, "person");
  };

  const time = createTimeColumn({ buffer, tick, first, total, timestamps: model.timestamps, locale: () => props.locale });

  /** Scrolls row of line `n` into view (`nearest` moves only when it is out of view). */
  const revealLine = (n: number, align: "start" | "center" | "nearest", byPerson: boolean) => {
    if (!scroller || rowCount() === 0) return;
    const i = Math.max(0, Math.min(rowCount() - 1, rowOf(n)));
    const top = base() + layout.top(i);
    const h = layout.heightOf(i);
    const viewH = scroller.clientHeight;
    let to: number | null = top - (align === "center" ? (viewH - h) / 2 : 0);
    if (align === "nearest") to = nearestTop(top, h, scroller.scrollTop, viewH);
    if (to === null) return;
    if (byPerson) scroller.scrollTo({ top: to });
    else scrollTo(to);
  };

  const keys = createLogKeys({
    scroller: () => scroller,
    entry,
    model,
    rowH,
    locale: () => props.locale,
    ansi: () => props.ansi,
    cwd: () => props.cwd,
    timePrefix: time.prefix,
    emit,
    say,
    rowCount,
    lineAtRow,
    rowOf,
    shown,
    firstRowOnScreen: () => (scroller ? layout.indexAt(scroller.scrollTop - base()) : 0),
    lastRowOnScreen: () => (scroller ? layout.indexAt(scroller.scrollTop + scroller.clientHeight - base() - 1) : 0),
    cursor,
    setCursor,
    modelSel,
    setModelSel,
    setPins,
    setFollow,
    following,
    revealLine,
    setLinkChoice,
    sendSelection,
    findMoved: () => { setFound(0); },
    sync: () => { const b = buffer(); const moved = entry.filter.update(b); if (entry.finder.update(b, entry.filter.active ? shown : undefined) || moved) setFound(0); },
    revealSoon: (n) => { pendingReveal = n; schedule(); },
    filterByPerson: () => { filterByPerson = true; },
  });

  onMount(() => {
    // A new size (the window, a pane, the density) changes what is drawn and, wrapped, the heights.
    const resized = new ResizeObserver(() => {
      if (following()) toEnd();
      layout.forgetMeasured();
      schedule();
      measure();
    });
    if (scroller) resized.observe(scroller);
    onCleanup(() => { resized.disconnect(); });
    document.addEventListener("selectionchange", keys.onSelection);
    onCleanup(() => { document.removeEventListener("selectionchange", keys.onSelection); });
    if (scroller) contextMenu(scroller, keys.menu);
  });

  const marks = createMemo(() => {
    found();
    placed();
    if (!model.find().open) return { marks: [], current: null };
    return findMarks(entry.finder, (n) => base() + layout.top(rowOf(n)), Math.max(1, height()));
  });

  const ctx: RowsContext = {
    density: () => props.density,
    ansi: () => props.ansi,
    lineNumbers: () => props.lineNumbers,
    timestamps: model.timestamps,
    numberWidth: () => Math.max(4, String(Math.max(1, total())).length),
    ground,
    modelSelected: (n) => { const s = modelSel(); return s !== null && n >= s.from && n <= s.to; },
    wrap: model.wrap,
    cursor: () => (focused() || model.find().open ? cursor() : null),
    marksOf: (n, text) => {
      found();
      const f = entry.finder;
      const cur = f.current;
      const out: (Range & { mark: Mark })[] = model.find().open ? f.inLine(n).map((m) => ({ from: m.from, to: m.to, mark: m === cur ? "current" : "find" })) : [];
      for (const r of filterRanges(model.filter(), text)) out.push({ ...r, mark: "filter" });
      return out;
    },
    hiddenBefore: (n) => {
      if (!filtered()) return 0;
      const i = rowOf(n);
      const prev = i > 0 ? lineAtRow(i - 1) : first() - 1;
      return Math.max(0, n - prev - 1);
    },
    timeOf: time.timeOf,
    timeWidth: time.width,
    locale: () => props.locale,
  };

  onMount(() => {
    props.onApi?.({
      reveal(line, align) {
        const n = Math.max(first(), Math.min(total(), Math.round(line)));
        if (n === total()) { setFollow(true, "view"); return; }
        setFollow(false, "view");
        revealLine(n, align, false);
      },
      follow(on) { setFollow(on, "view"); },
      openFind(query, options) { keys.openFind(query, options, false); },
      closeFind() { keys.closeFind(false); },
      setFilter(next) { model.setFilter(next); schedule(); },
      select(from, to) { keys.select(from, to); },
    });
    const b = buffer();
    emit("ready", { first: b.first, total: b.total, held: b.held });
  });

  const shownCount = () => (filtered() ? rowCount() : null);
  const scrollLabel = () => (shownCount() === null ? props.label : t("log.labelFiltered", { label: props.label, shown: tn("log.shown", held(), props.locale, { shown: rowCount() }) }));
  return (
    <div class={LOG} id={props.id} role="presentation" data-log-following={following() ? "true" : "false"} data-log-wrap={model.wrap() ? "true" : "false"} onKeyDown={keys.onWidgetKey}>
      <Show when={props.controls.length > 0}>
        <LogToolbar
          controls={props.controls}
          locale={props.locale}
          filter={model.filter()}
          filterInvalid={(found(), entry.filter.invalid)}
          shown={shownCount()}
          held={held()}
          levelCount={(l) => { tick(); return buffer().levelCount(l); }}
          findOpen={model.find().open}
          timestamps={model.timestamps()}
          wrap={model.wrap()}
          following={following()}
          onFilter={(next) => { filterByPerson = true; model.setFilter(next); schedule(); }}
          onFind={() => { if (model.find().open) keys.closeFind(true); else keys.openFind(undefined, undefined, true); }}
          onTimestamps={(v) => { model.setTimestamps(v, "person"); }}
          onWrap={(on) => { model.setWrap(on, "person"); }}
          onFollow={(on) => { setFollow(on, "person"); }}
          onCopy={keys.copyAll}
        />
      </Show>
      <Show when={model.find().open}>
        <LogFindBar
          state={model.find()}
          invalid={(found(), entry.finder.invalid)}
          total={(found(), entry.finder.total)}
          overflow={(found(), entry.finder.overflow)}
          current={(found(), entry.finder.currentIndex)}
          locale={props.locale}
          queryRef={keys.setFindField}
          onQuery={(q) => { model.setFindQuery(q); schedule(); }}
          onOption={(k) => { model.toggleFindOption(k); schedule(); }}
          onGo={keys.go}
          onClose={() => { keys.closeFind(true); }}
        />
      </Show>
      <div class={LOG_BODY}>
        <div
          ref={scroller}
          class={LOG_SCROLL}
          role="log"
          aria-live="off"
          aria-label={scrollLabel()}
          {...SCROLL_FOCUS}
          data-no-selection-copy
          onScroll={onScroll}
          onKeyDown={keys.onKey}
          onCopy={keys.onCopy}
          onFocus={() => { setFocused(true); summary.start(); }}
          onBlur={() => { setFocused(false); }}
          onPointerDown={keys.onPointerDown}
          onClick={keys.onClick}
          onAuxClick={keys.onClick}
        >
          <div ref={rowsBox} class={LOG_ROWS} style={{ "block-size": `${height()}px` }}>
            <span ref={probe} class={LOG_PROBE} aria-hidden="true">0000000000</span>
            <Show when={dropped() > 0}>
              <DroppedMarker count={dropped()} ctx={ctx} top={PAD_TOP} />
            </Show>
            <For each={drawn()}>
              {(n) => {
                const line = createMemo(() => { tick(); return buffer().line(n); });
                return <Show when={line()}>{(l) => <LogRow n={n} line={l()} top={topOf(n)} ctx={ctx} />}</Show>;
              }}
            </For>
          </div>
        </div>
        <Show when={marks().marks.length > 0}>
          <div class={LOG_MARKS} aria-hidden="true" data-log-marks>
            <For each={marks().marks}>{(at) => <i class={LOG_MARK_HIT} style={{ "inset-block-start": `${at * 100}%` }} />}</For>
            <Show when={marks().current} keyed>{(at) => <i class={LOG_MARK_CUR} style={{ "inset-block-start": `${at * 100}%` }} />}</Show>
          </div>
        </Show>
        <Show when={rowCount() === 0}>
          <div class={LOG_EMPTY} data-log-empty>
            <span class={LOG_EMPTY_TITLE}>{held() === 0 ? t("log.empty") : t("log.noMatch")}</span>
            <Show when={held() === 0 && props.placeholder !== ""}><span>{props.placeholder}</span></Show>
          </div>
        </Show>
        <Show when={!following() && held() > 0}>
          <Button
            tone="primary"
            size="small"
            class={LOG_JUMP}
            aria-label={newCount() > 0 ? tn("log.jumpLabel", newCount(), props.locale) : t("log.jump")}
            title={t("log.jump")}
            onPress={() => { setFollow(true, "person"); scroller?.focus(); }}
            data-log-jump
          >
            {newCount() > 0 ? tn("log.jumpCount", newCount(), props.locale) : t("log.jumpShort")}
          </Button>
        </Show>
      </div>
      <LinkChoiceMenu choice={linkChoice()} near={scroller} onChoose={keys.activate} onClose={() => { setLinkChoice(null); scroller?.focus(); }} />
      <p class="sr-only" role="status" aria-live="polite" aria-atomic="true" data-log-live>{announcer.spoken().polite}</p>
    </div>
  );
}

