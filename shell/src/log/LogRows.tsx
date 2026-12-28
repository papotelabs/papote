// The rows of a log (wiki: Log widget, "Very long output and virtualisation"): one placed row per
// drawn line, its escapes parsed when it is drawn (the 2,000 rows last parsed are kept), its
// gutter (number, level mark, time) at the start edge. Colours asked by value are made readable
// on the ground (contrast.ts). Its text is cut again where links, find matches and the filter's
// matches start and end (decorate.ts); links are `<a role="link">` without `href` (so the log's own
// right-click menu, not the page's link menu, answers), out of the tab order, activated through
// the widget's one click handler (`data-log-link`). A row is a plain block, never focusable: the log
// is one tab stop. Wrap on, a row grows to its text and the widget measures it.

import { createMemo, For, Show, type Accessor, type JSX } from "solid-js";
import { parseLine, type AnsiColor, type Segment, type Sgr } from "./ansi";
import { decorate, linksOf, type Mark, type Range, type Run } from "./decorate";
import type { LinkSpan } from "./links";
import type { HeldLine } from "./buffer";
import { cssRgb, readableOn, type Rgb } from "./contrast";
import {
  ANSI_BG, ANSI_BOLD, ANSI_DIM, ANSI_FG, ANSI_ITALIC, ANSI_REVERSE_BG, ANSI_REVERSE_FG, ANSI_STRIKE, ANSI_UNDERLINE,
  LOG_CUT, LOG_DIVIDER, LOG_DROPPED, LOG_GUT, LOG_HIDDEN, LOG_MARK, LOG_MARK_EDGE, LOG_MARK_TONE, LOG_NUM, LOG_ROW, LOG_ROW_ALL,
  LOG_ROW_TONE, LOG_RULE_HEIGHT, LOG_TEXT, LOG_TEXT_SYSTEM, LOG_TIME,
  LOG_GUT_WRAP, LOG_HIT, LOG_LINK_PATH, LOG_LINK_URL, LOG_ROW_CUR, LOG_ROW_GAP, LOG_ROW_WRAP, LOG_TEXT_WRAP,
} from "./look";
import { t, tn } from "./strings";
import { cx } from "../ui/lib/native";

export type Density = "compact" | "regular";
export type Timestamps = "off" | "time" | "elapsed";

/** What every row of one widget shares. */
export interface RowsContext {
  density: Accessor<Density>;
  ansi: Accessor<boolean>;
  lineNumbers: Accessor<boolean>;
  timestamps: Accessor<Timestamps>;
  /** The width of the number column, in characters (the newest line's digits). */
  numberWidth: Accessor<number>;
  /** The log's ground, for colours asked by value; null before it is read. */
  ground: Accessor<Rgb | null>;
  /** Whether line `n` is in the selection the widget keeps (Ctrl A, `select`). */
  modelSelected: (n: number) => boolean;
  wrap: Accessor<boolean>;
  /** The line the keyboard (or find) is on, shown while the log has the focus or find is open. */
  cursor: Accessor<number | null>;
  /** The highlights of line `n` in its shown text: find's matches (one current), the filter's text. */
  marksOf: (n: number, text: string) => (Range & { mark: Mark })[];
  /** Lines the filter hides just before line `n` (0 without a filter). */
  hiddenBefore: (n: number) => number;
  /** A line's time column text, its `title` the full date and time. */
  timeOf: (line: HeldLine) => { text: string; title: string } | null;
  /** The time cell's inline size when it needs more than its class gives (a 12-hour clock). */
  timeWidth: Accessor<string | undefined>;
  locale: Accessor<string>;
}

/** Parsed lines, by record: a changed line is a new record, so an entry never goes stale. */
const parsed = new Map<HeldLine, Segment[]>();
const PARSED_MAX = 2000;

export function segmentsOf(line: HeldLine, ansi: boolean): Segment[] {
  if (!ansi) return parseLine(line.text, line.entry, false);
  const hit = parsed.get(line);
  if (hit) {
    parsed.delete(line);
    parsed.set(line, hit);
    return hit;
  }
  const segs = parseLine(line.text, line.entry, true);
  parsed.set(line, segs);
  if (parsed.size > PARSED_MAX) {
    const oldest = parsed.keys().next().value;
    if (oldest !== undefined) parsed.delete(oldest);
  }
  return segs;
}

function colorStyle(c: AnsiColor | undefined, ground: Rgb | null): string | undefined {
  if (c === undefined || typeof c === "number") return undefined;
  return cssRgb(ground ? readableOn(c, ground) : c);
}

/** The class of a palette colour; a reversed segment without that colour takes `reverseClass`. */
function paletteClass(c: AnsiColor | undefined, reverse: true | undefined, table: readonly string[], reverseClass: string): string | undefined {
  if (typeof c === "number") return table[c];
  return reverse && c === undefined ? reverseClass : undefined;
}

/** A segment's classes and its style (true colours only: the palette is classes). */
function drawOf(style: Sgr, ground: Rgb | null): { class: string; style: JSX.CSSProperties | undefined } {
  const fg = style.reverse ? style.bg : style.fg;
  const bg = style.reverse ? style.fg : style.bg;
  const css: JSX.CSSProperties = {};
  const color = colorStyle(fg, ground);
  const back = typeof bg === "object" ? cssRgb(bg) : undefined;
  if (color) css.color = color;
  if (back) css["background-color"] = back;
  return {
    class: cx(
      paletteClass(fg, style.reverse, ANSI_FG, ANSI_REVERSE_FG),
      paletteClass(bg, style.reverse, ANSI_BG, ANSI_REVERSE_BG),
      style.bold && ANSI_BOLD,
      style.dim && ANSI_DIM,
      style.italic && ANSI_ITALIC,
      style.underline && ANSI_UNDERLINE,
      style.strike && ANSI_STRIKE,
    ),
    style: color || back ? css : undefined,
  };
}

/** The links a held line shows, as drawn (its OSC 8 links and those found in its text). */
export function lineLinks(line: HeldLine, ansi: boolean): LinkSpan[] {
  return line.divider ? [] : linksOf(segmentsOf(line, ansi));
}

/** A link's `title`: where it goes. */
function linkTitle(link: LinkSpan, locale: string): string {
  if (link.kind === "url") return t("link.url", { href: link.href });
  return link.line === undefined ? t("link.path", { path: link.path }) : t("link.pathLine", { path: link.path, line: link.line }, locale);
}

const LEVEL_MARK = { error: "✕", warn: "▲", none: "" } as const;

/** One held line, placed at `top`. */
export function LogRow(props: { n: number; line: HeldLine; top: number; ctx: RowsContext }) {
  const level = () => (props.line.level === "error" || props.line.level === "warn" ? props.line.level : "none");
  const segments = createMemo(() => segmentsOf(props.line, props.ctx.ansi()));
  const links = createMemo(() => linksOf(segments()));
  const runs = createMemo(() => {
    const segs = segments();
    const marks = props.ctx.marksOf(props.n, segs.map((x) => x.text).join(""));
    return decorate(segs, links(), marks);
  });
  const hidden = () => props.ctx.hiddenBefore(props.n);
  const wrap = () => props.ctx.wrap();
  const time = () => (props.ctx.timestamps() === "off" ? null : props.ctx.timeOf(props.line));
  return (
    <Show
      when={!props.line.divider}
      fallback={
        <div
          class={cx(LOG_DIVIDER[props.line.divider ?? "neutral"], LOG_RULE_HEIGHT[props.ctx.density()])}
          style={{ "inset-block-start": `${props.top}px` }}
          role="separator"
          data-line={props.n}
        >
          <span class="log-x">{props.line.text}</span>
        </div>
      }
    >
      <div
        class={cx(
          wrap() ? LOG_ROW_WRAP[props.ctx.density()] : LOG_ROW[props.ctx.density()],
          LOG_ROW_TONE[level()],
          props.ctx.modelSelected(props.n) && LOG_ROW_ALL,
          props.ctx.cursor() === props.n && LOG_ROW_CUR,
          hidden() > 0 && LOG_ROW_GAP,
        )}
        style={{ "inset-block-start": `${props.top}px` }}
        title={hidden() > 0 ? tn("log.hidden", hidden(), props.ctx.locale()) : undefined}
        data-line={props.n}
        data-level={props.line.level}
        data-current={props.ctx.cursor() === props.n ? "" : undefined}
      >
        <Gutter n={props.n} level={level()} time={time()} ctx={props.ctx} />
        <span class={cx(props.line.stream === "system" ? LOG_TEXT_SYSTEM : LOG_TEXT, wrap() && LOG_TEXT_WRAP)}>
          <Show when={hidden() > 0}>
            <span class={LOG_HIDDEN} data-skip>{tn("log.hidden", hidden(), props.ctx.locale())}. </span>
          </Show>
          <Show when={level() !== "none"}>
            <span class={LOG_HIDDEN} data-skip>{level() === "error" ? t("log.prefix.error") : t("log.prefix.warn")}</span>
          </Show>
          <For each={runs()}>{(run, i) => <RunView run={run} index={i()} links={links()} ctx={props.ctx} />}</For>
          <Show when={props.line.cut > 0}>
            <span class={LOG_CUT} data-skip>{t("log.cut", { count: props.line.cut }, props.ctx.locale())}</span>
          </Show>
        </span>
      </div>
    </Show>
  );
}

/** The gutter of a row: number, level mark, time. Hidden from assistive technology (the row's text carries the level). */
function Gutter(props: { n: number; level: "error" | "warn" | "none"; time: { text: string; title: string } | null; ctx: RowsContext }) {
  return (
    <span class={props.ctx.wrap() ? LOG_GUT_WRAP : LOG_GUT} aria-hidden="true">
      <Show when={props.ctx.lineNumbers()}>
        <span class={LOG_NUM} style={{ "inline-size": `max(3.8rem, calc(${props.ctx.numberWidth()}ch + 1.1rem))` }}>{props.n}</span>
      </Show>
      <span class={cx(LOG_MARK, LOG_MARK_TONE[props.level], !props.ctx.lineNumbers() && LOG_MARK_EDGE)}>{LEVEL_MARK[props.level]}</span>
      <Show when={props.ctx.timestamps() !== "off"}>
        <span class={LOG_TIME} style={{ "inline-size": props.ctx.timeWidth() }} title={props.time?.title}>{props.time?.text ?? ""}</span>
      </Show>
    </span>
  );
}

/** A run of pieces: bare, or inside its link (an `<a role="link">` the widget's one click handler activates). */
function RunView(props: { run: Run; index: number; links: readonly LinkSpan[]; ctx: RowsContext }) {
  return (
    <Show when={props.run.link} fallback={<Pieces pieces={props.run.pieces} ground={props.ctx.ground} />}>
      {(link) => (
        // Without an href on purpose: the log's own menu answers a right-click, and the log is one tab stop (LogKeys).
        <a
          class={link().kind === "url" ? LOG_LINK_URL : LOG_LINK_PATH}
          role="link"
          tabindex="-1"
          draggable={false}
          title={linkTitle(link(), props.ctx.locale())}
          data-log-link={props.links.indexOf(link())}
          data-run={props.index}
        >
          <Pieces pieces={props.run.pieces} ground={props.ctx.ground} />
        </a>
      )}
    </Show>
  );
}

/** Pieces of text in their styles, a highlight on those find or the filter matched. */
function Pieces(props: { pieces: readonly { text: string; style: Sgr; mark: Mark | null }[]; ground: Accessor<Rgb | null> }) {
  return (
    <For each={props.pieces}>
      {(p) => {
        const d = createMemo(() => drawOf(p.style, props.ground()));
        return (
          <span class={cx(d().class, p.mark !== null && LOG_HIT[p.mark])} style={d().style} data-log-hit={p.mark ?? undefined}>
            {p.text}
          </span>
        );
      }}
    </For>
  );
}

/** The marker of the lines the cap dropped, at the top: not a line (no number, never copied). */
export function DroppedMarker(props: { count: number; ctx: RowsContext; top: number }) {
  return (
    <div class={cx(LOG_DROPPED, LOG_RULE_HEIGHT[props.ctx.density()])} style={{ "inset-block-start": `${props.top}px` }} data-log-dropped>
      {tn("log.dropped", props.count, props.ctx.locale())}
    </div>
  );
}
