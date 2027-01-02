// The library's layout and text parts: `ui-stack`, `ui-row`, `ui-divider`, `ui-text`,
// `ui-heading`, `ui-code`, `ui-badge` and `ui-spinner`. Spacing is a step of the token scale
// (`gap` and `pad` 0 to 6), colours a tone: no CSS crosses from the caller.

import { Show, splitProps, type JSX } from "solid-js";
import { Dynamic } from "solid-js/web";
import type { Align, Emphasis, Gap, Justify, Size, Tone } from "@papote/plugin";
import { gapStepOf } from "../../plugins/components";
import { Icon } from "./Icon";
import { chipCaretLook, chipLabelLook, chipLook, chipMaxWidthStyle, chipMinWidthStyle, type ChipJoin } from "./chipLook";
import { GROW } from "./FieldNote";
import { GAP, TONE_FILL, TONE_TEXT, inset, type Inset } from "./look";
import { lib } from "./libStrings";
import { classes, cx, toneAttr, type Native } from "./native";

/** Cross-axis alignment; absent, a stack stretches and a row centres. */
const ALIGN: Record<Align, string> = { start: "items-start", center: "items-center", end: "items-end" };
/** Main-axis placement of a row's items; absent, they start at the start. */
const JUSTIFY: Record<Justify, string> = { start: "justify-start", between: "justify-between", end: "justify-end" };
const TEXT_SIZE: Record<Size | "medium", string> = { small: "text-xs", medium: "text-sm", large: "text-md" };
/** Weight by emphasis; `low` is a colour instead, the muted one, unless a tone gives one. */
const TEXT_WEIGHT: Record<Emphasis | "normal", string> = { low: "", normal: "", high: "font-semibold" };
const textColour = (tone: Tone, emphasis: Emphasis | undefined): string =>
  tone === "neutral" && emphasis === "low" ? "text-muted" : TONE_TEXT[tone];

/** Headings by level: 1 and 2 have their own size, the rest the body's. */
const HEADING_SIZE: Record<HeadingLevel, string> = { 1: "text-xl", 2: "text-lg", 3: "text-md", 4: "text-md", 5: "text-md", 6: "text-md" };

interface Box extends Native<HTMLDivElement>, Inset {
  gap?: Gap;
  align?: Align;
  children?: JSX.Element;
}

/**
 * The inline padding a box that scrolls under this stack runs through to reach its pane's edge
 * (`--pad-inline`, registered as not inherited in tailwind.css; viewLook.ts's SCROLL_AT_EDGE reads
 * it): the stack's own inline padding, or, with none, its parent's passed on. A stack that aligns
 * its items does not stretch them, so it passes none, as any other box (a row, a panel) does.
 */
const EDGE_PAD: Record<Gap, string> = {
  0: "[--pad-inline:inherit]",
  1: "[--pad-inline:var(--space-1)]",
  2: "[--pad-inline:var(--space-2)]",
  3: "[--pad-inline:var(--space-3)]",
  4: "[--pad-inline:var(--space-4)]",
  5: "[--pad-inline:var(--space-5)]",
  6: "[--pad-inline:var(--space-6)]",
};

/** A stack's `--pad-inline` class; none when it aligns its items. */
export function edgePad(own: Inset & { align?: Align }): string | undefined {
  if (own.align !== undefined) return undefined;
  return EDGE_PAD[own.padInline ?? own.pad ?? 0];
}

/**
 * What keeps its content's width in a stack that aligns nothing: a link (a link chip too) and a
 * pill (`ui-badge`, which a `ui-status` is drawn as). A stack stretches its items, so a link took
 * clicks, and drew its focus ring, far past its text, and a badge was a bar across the column.
 * `self-start` is the start edge in either direction; none is wider than the stack, so a link with
 * `truncate` still ends where the stack does. Everything else in the stack stretches as before.
 */
const HUG = "[&>.ui-link]:self-start [&>.ui-link]:max-inline-full [&>.link-chip]:self-start [&>.ui-badge]:self-start [&>.ui-badge]:max-inline-full";

/** A stack's classes for the items that hug their content; none when it aligns its items itself. */
export function hugLook(align: Align | undefined): string | undefined {
  return align === undefined ? HUG : undefined;
}

export function Stack(props: Box) {
  const [own, rest] = splitProps(props, ["gap", "align", "pad", "padInline", "padBlock", "children", "class"]);
  return (
    <div {...rest} class={classes(cx("ui-stack flex flex-col", GAP[gapStepOf(own.gap)], own.align && ALIGN[own.align], hugLook(own.align), inset(own), edgePad(own)), own.class)} data-align={own.align}>
      {own.children}
    </div>
  );
}

/**
 * A row's own row or stack that holds something cut with an ellipsis (a `truncate` text or link,
 * a chip's label) may shrink below that text's width, so the text is what gives way: else the
 * box keeps its content's width and pushes what follows (a Remove button) out of the row.
 */
export const ROW_SHRINK = "[&>.ui-row:has(.truncate)]:min-inline-0 [&>.ui-stack:has(.truncate)]:min-inline-0";

/**
 * `grow`: takes the free room of the row it is in, and in a row that wraps asks for a growing
 * field's 14rem (`GROW`), so what it holds goes to the next line as one block.
 */
export function Row(props: Box & { justify?: Justify; wrap?: boolean; grow?: boolean }) {
  const [own, rest] = splitProps(props, ["gap", "align", "justify", "wrap", "grow", "pad", "padInline", "padBlock", "children", "class"]);
  return (
    <div
      {...rest}
      class={classes(
        cx("ui-row flex flex-row", ROW_SHRINK, GAP[gapStepOf(own.gap)], ALIGN[own.align ?? "center"], own.justify && JUSTIFY[own.justify], own.wrap === true && "flex-wrap", own.grow === true && GROW, inset(own)),
        own.class,
      )}
      data-align={own.align}
      data-justify={own.justify}
      data-wrap={own.wrap === true ? "" : undefined}
    >
      {own.children}
    </div>
  );
}

export function Divider() {
  return <hr class="ui-divider m-0 inline-full border-0 border-bs border-border" />;
}

interface Look {
  tone?: Tone;
  size?: Size;
  emphasis?: Emphasis;
  /** One line, cut with an ellipsis where the box ends; the full text stays in the DOM. */
  truncate?: boolean;
  children?: JSX.Element;
}

export function Text(props: Look) {
  return (
    <p
      class={cx("ui-text m-0", props.truncate === true ? "min-inline-0 truncate" : "[overflow-wrap:anywhere]", TEXT_SIZE[props.size ?? "medium"], TEXT_WEIGHT[props.emphasis ?? "normal"], textColour(toneAttr(props.tone), props.emphasis))}
      data-tone={toneAttr(props.tone)}
      data-size={props.size}
      data-emphasis={props.emphasis}
    >
      {props.children}
    </p>
  );
}

export type HeadingLevel = 1 | 2 | 3 | 4 | 5 | 6;

export function Heading(props: Look & { level?: HeadingLevel }) {
  return (
    <Dynamic
      component={`h${props.level ?? 2}`}
      class={cx("ui-heading m-0", HEADING_SIZE[props.level ?? 2], TONE_TEXT[toneAttr(props.tone)])}
      data-tone={toneAttr(props.tone)}
    >
      {props.children}
    </Dynamic>
  );
}

export function Code(props: { children?: JSX.Element }) {
  return <code class="ui-code rounded-[4px] bg-surface-2 px-[0.3rem] py-0 font-mono text-[0.85em]">{props.children}</code>;
}

/**
 * `class` places it in its parent (a grid cell, a margin), as Native's does; `title`, a tooltip.
 * A `<strong>`, not a `<span>`: a badge's word is a state ("Not added") that is read, and the
 * browser's accessibility tree drops the text of a bare span standing alone in a row. The icon is
 * decorative (`aria-hidden`), and so is `mark`, a dot in the badge's tone before the rest.
 */
export function Badge(props: { icon?: string; tone?: Tone; mark?: boolean; class?: string; title?: string; children?: JSX.Element }) {
  return (
    <strong class={classes(cx(BADGE, TONE_FILL[toneAttr(props.tone)]), props.class)} data-tone={toneAttr(props.tone)} data-mark={props.mark === true ? "" : undefined} title={props.title}>
      <Show when={props.mark === true}><i class={BADGE_MARK} aria-hidden="true" /></Show>
      <Icon name={props.icon ?? null} />
      {props.children}
    </strong>
  );
}

export function Spinner(props: { label?: string }) {
  return (
    <output class="ui-spinner inline-flex items-center gap-[0.4rem] text-xs text-muted">
      <span
        class="ui-spinner-dot inline-[0.8rem] block-[0.8rem] animate-spin rounded-[50%] border-2 border-border-strong border-bs-accent motion-reduce:animate-none"
        aria-hidden="true"
      />
      <Show when={props.label} fallback={<span class="sr-only">{lib("spinner.loading")}</span>}>{(l) => <>{l()}</>}</Show>
    </output>
  );
}

/** A badge's dot: the text's colour (the tone's), so it reads as the state's light. */
const BADGE_MARK = "ui-badge-mark inline-block flex-none inline-[0.45rem] block-[0.45rem] rounded-full bg-current";
const BADGE = "ui-badge inline-flex items-center gap-1 rounded-pill px-[0.45rem] py-[0.05rem] text-xs font-semibold whitespace-nowrap [&_.ui-icon]:inline-[0.9rem] [&_.ui-icon]:block-[0.9rem]";

export interface ChipProps extends Native<HTMLElement> {
  icon?: string;
  /** `warning`, `danger`, `success`: filled in the tone (chipLook.ts); `primary`: the accent's border. */
  tone?: Tone;
  /** A toggle when set: pressed when true. */
  selected?: boolean;
  disabled?: boolean;
  /** Ends it with ▾: it opens a menu or a popover anchored on it (a picker). */
  caret?: boolean;
  /** `large`: the body text's size (a page head, the top bar). */
  size?: Size;
  /** Its name, after the icon and before the children: the part cut with an ellipsis. */
  label?: string;
  /** The label in the code font (a branch, a hash). */
  mono?: boolean;
  /** A dashed border: a state apart (a detached HEAD). */
  dashed?: boolean;
  /** One half of a joined pair of chips: `start` the first, `end` the second. */
  join?: ChipJoin;
  /** Its widest, in rem (bounded by the caller: plugins/components.ts's chipMaxWidthOf). */
  maxWidth?: number;
  /** Its narrowest, in rem (chipMinWidthOf bounds it): the content at the start, the caret at the end edge. */
  minWidth?: number;
  /** Makes it a button. */
  onPress?: (() => void);
  children?: JSX.Element;
}

/**
 * `ui-chip`: a pill of text, or a button (a toggle when `selected` is set) when it can be pressed.
 * With `caret` it is a picker's trigger: its children may be any nodes (an icon, a name).
 */
export function Chip(props: ChipProps) {
  const [own, rest] = splitProps(props, ["icon", "tone", "selected", "disabled", "caret", "size", "label", "mono", "dashed", "join", "maxWidth", "minWidth", "onPress", "children", "class"]);
  const tone = () => toneAttr(own.tone);
  const selected = () => own.selected === true;
  const inner = () => (
    <>
      <Icon name={own.icon ?? null} />
      <Show when={own.label}>
        {(l) => <span class={chipLabelLook({ tone: tone(), selected: selected(), mono: own.mono === true, dashed: own.dashed === true })}>{l()}</span>}
      </Show>
      {own.children}
      <Show when={own.caret}><span class={chipCaretLook(tone(), selected())} aria-hidden="true">▾</span></Show>
    </>
  );
  const look = (pressable: boolean) => chipLook({ tone: tone(), selected: selected(), size: own.size ?? "small", pressable, dashed: own.dashed === true, join: own.join });
  const style = (): JSX.CSSProperties | undefined => {
    const max = chipMaxWidthStyle(own.maxWidth);
    const min = chipMinWidthStyle(own.minWidth, own.maxWidth);
    if (max === undefined && min === undefined) return undefined;
    return { "max-inline-size": max, "min-inline-size": min };
  };
  const data = () => ({ "data-tone": tone(), "data-size": own.size, "data-dashed": own.dashed === true ? "" : undefined, "data-mono": own.mono === true ? "" : undefined, "data-join": own.join });
  return (
    <Show when={own.onPress} fallback={<span {...rest} {...data()} class={classes(look(false), own.class)} style={style()}>{inner()}</span>}>
      {(press) => (
        <button
          {...(rest as Native<HTMLButtonElement>)}
          {...data()}
          type="button"
          class={classes(look(true), own.class)}
          style={style()}
          aria-pressed={own.selected}
          disabled={own.disabled ?? false}
          onClick={() => { press()(); }}
        >
          {inner()}
        </button>
      )}
    </Show>
  );
}
