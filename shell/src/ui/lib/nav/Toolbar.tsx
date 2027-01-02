// `ui-toolbar`: a row of actions. An entry is `always` in the bar, `auto` (in the bar while it
// fits, else in the overflow menu, the last first) or `menu` (always in the overflow menu). A hidden
// copy of the row measures every entry, so the fit does not depend on what is drawn. An entry with
// `pressed` is a toggle. One tab stop: the arrows, Home and End move along the entries drawn and
// the overflow button (WAI-ARIA toolbar pattern). Looks and arithmetic: navModel.ts.

import { For, Show, createEffect, createMemo, createSignal, on, splitProps, type JSX } from "solid-js";
import type { ToolbarItem } from "@papote/plugin";
import { Button, IconButton } from "../Button";
import { Menu, MenuDivider, MenuItem } from "../Menu";
import { classes, cx, type Native } from "../native";
import { moveIndex } from "../roving";
import { createFitMeasure, PROBE } from "./fitMeasure";
import { labelShown, toolbarFit, toolbarSize, type ToolbarSize } from "./navModel";
import { navWords } from "./navStrings";

/** The space between two entries, in px (`gap-1`). */
const GAP_PX = 4;

/** The tab stop when it is the overflow button: no entry's key can be it. */
const MORE = Symbol("more");
type Stop = string | typeof MORE;

/** Whether the arrows stop on a control: not disabled, natively or held (heldDisabled.ts). */
const stops = (el: HTMLElement) => !(el as HTMLButtonElement).disabled && el.getAttribute("aria-disabled") !== "true";

export interface ToolbarProps extends Native<HTMLElement> {
  label: string;
  items: readonly ToolbarItem[];
  /** The overflow button's accessible name and tooltip. */
  overflowLabel?: string;
  onPress?: (key: string) => void;
  /**
   * Sized by its entries (a page toolbar's actions): it starts at the least it can do with, grows
   * before its neighbours up to the room every entry wants, and never shrinks below the least, so a
   * row that wraps keeps it whole. Without it the bar takes the room its row gives it.
   */
  sized?: boolean;
  /** Told the bar's widths once measured, and whenever they change. */
  onSize?: (size: ToolbarSize) => void;
  /**
   * The text of an entry with an icon may be hidden by its container's look (a tabs-led page
   * header, narrow): it is wrapped (`.ui-toolbar-label`), kept as the accessible name, and the
   * button is given a tooltip.
   */
  foldLabels?: boolean;
}

/** A `sized` bar: least as its basis and floor, the room every entry wants as its ceiling (`--bar-*`, set once measured). */
const SIZED = "flex-[1000_1_var(--bar-least,auto)] min-inline-[var(--bar-least,0px)] max-inline-[var(--bar-full,none)]";

export function Toolbar(props: ToolbarProps) {
  const [own, rest] = splitProps(props, ["label", "items", "overflowLabel", "onPress", "class", "sized", "onSize", "foldLabels"]);
  /** Whether `item`'s text may be hidden, its icon left. */
  const folds = (item: ToolbarItem) => own.foldLabels === true && item.icon !== undefined;
  const fit = createFitMeasure();
  /** The bar's widths, once the probe has measured every entry. */
  const size = createMemo((): ToolbarSize | undefined => {
    const w = fit.widths();
    if (w.length !== own.items.length + 1) return undefined;
    return toolbarSize(own.items.map((i, k) => ({ show: i.show ?? "always", width: w[k] ?? 0 })), w[own.items.length] ?? 0, GAP_PX);
  }, undefined, { equals: (a, b) => a?.full === b?.full && a?.least === b?.least });
  createEffect(() => { const s = size(); if (s !== undefined) own.onSize?.(s); });
  const sizedStyle = (): JSX.CSSProperties | undefined => {
    const s = size();
    return own.sized === true && s !== undefined ? { "--bar-least": `${s.least}px`, "--bar-full": `${s.full}px` } : undefined;
  };
  const [open, setOpen] = createSignal(false);
  const [more, setMore] = createSignal<HTMLElement>();
  // New entries are measured again; a label that changes width is caught by the probe's observer.
  createEffect(on(() => own.items, () => { queueMicrotask(fit.measure); }, { defer: true }));
  const moreName = () => own.overflowLabel ?? navWords.t("more");
  /** Which entries are in the bar: all of them until the probe has measured. */
  const inBar = (): boolean[] => {
    const w = fit.widths();
    if (w.length !== own.items.length + 1) return own.items.map((i) => i.show !== "menu");
    return toolbarFit(own.items.map((i, k) => ({ show: i.show ?? "always", width: w[k] ?? 0 })), fit.available(), w[own.items.length] ?? 0, GAP_PX);
  };
  const barItems = () => { const f = inBar(); return own.items.filter((_, k) => f[k]); };
  const menuItems = () => { const f = inBar(); return own.items.filter((_, k) => !f[k]); };
  // The entry that holds the tab stop: the one last focused while it is drawn, else the first that can take it.
  const [focused, setFocused] = createSignal<Stop>();
  const stopKey = (): Stop => {
    const bar = barItems().filter((i) => i.disabled !== true);
    const last = focused();
    if (last !== undefined && (last === MORE ? menuItems().length > 0 : bar.some((i) => i.key === last))) return last;
    return bar[0]?.key ?? MORE;
  };
  const tabOf = (key: Stop) => (stopKey() === key ? 0 : -1);
  let root: HTMLElement | undefined;
  /** The controls the arrows move along, in order: the entries drawn, then the overflow button. */
  const controls = () => (root ? [...root.querySelectorAll<HTMLElement>(":scope > [data-live] [data-key], :scope > [data-more] button")] : []);
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.altKey || e.ctrlKey || e.metaKey || !root) return;
    const list = controls();
    const from = list.indexOf(document.activeElement as HTMLElement);
    if (from < 0) return;
    const rtl = getComputedStyle(root).direction === "rtl";
    const to = moveIndex(list.length, from, e.key, "horizontal", (i) => { const el = list[i]; return el !== undefined && stops(el); }, rtl);
    if (to === null) return;
    e.preventDefault();
    list[to]?.focus();
  };
  const control = (item: ToolbarItem, live: boolean) => (
    <Show
      when={labelShown(item)}
      fallback={
        <IconButton
          icon={item.icon ?? ""}
          label={item.label}
          tone={item.tone}
          disabled={item.disabled}
          aria-pressed={item.pressed}
          data-key={item.key}
          tabIndex={live ? tabOf(item.key) : -1}
          onFocus={() => { if (live) setFocused(item.key); }}
          onPress={() => { own.onPress?.(item.key); }}
        />
      }
    >
      <Button
        tone={item.tone}
        icon={item.icon}
        emphasis={item.tone === undefined || item.tone === "neutral" ? "low" : undefined}
        disabled={item.disabled}
        aria-pressed={item.pressed}
        data-key={item.key}
        title={folds(item) ? item.label : undefined}
        tabIndex={live ? tabOf(item.key) : -1}
        onFocus={() => { if (live) setFocused(item.key); }}
        onPress={() => { own.onPress?.(item.key); }}
      >
        <Show when={folds(item)} fallback={item.label}><span class="ui-toolbar-label">{item.label}</span></Show>
      </Button>
    </Show>
  );
  const entry = (item: ToolbarItem, index: number, live: boolean) => (
    <span class="flex flex-none items-center gap-1" data-live={live ? "" : undefined}>
      <Show when={item.separator === true && index > 0}><span class="ui-toolbar-sep inline-px block-[1.2rem] flex-none bg-border" aria-hidden="true" /></Show>
      {control(item, live)}
    </span>
  );
  return (
    <div
      {...rest}
      role="toolbar"
      aria-label={own.label}
      class={classes(cx("ui-toolbar relative flex items-center gap-1 overflow-hidden", own.sized === true ? SIZED : "min-inline-0 flex-1"), own.class)}
      style={sizedStyle()}
      // The caller's `ref` is in `rest`: the spread hands it the element.
      ref={(el) => { root = el; fit.bar(el); }}
      onKeyDown={onKeyDown}
    >
      <For each={barItems()}>{(item, i) => <>{entry(item, i(), true)}</>}</For>
      <Show when={menuItems().length > 0}>
        <span class="flex flex-none items-center" data-more="">
          <IconButton icon="ellipsis" label={moreName()} ref={setMore} tabIndex={tabOf(MORE)} onFocus={() => { setFocused(MORE); }} onPress={() => { setOpen(!open()); }} />
          <Menu open={open()} anchor={more()} label={moreName()} onClose={() => { setOpen(false); }}>
            <For each={menuItems()}>
              {(item, i) => (
                <>
                  <Show when={item.separator === true && i() > 0}><MenuDivider /></Show>
                  <MenuItem
                    label={item.label}
                    icon={item.icon}
                    danger={item.danger}
                    disabled={item.disabled}
                    checked={item.pressed}
                    onSelect={() => { own.onPress?.(item.key); }}
                  />
                </>
              )}
            </For>
          </Menu>
        </span>
      </Show>
      <div class={PROBE} aria-hidden="true" inert ref={fit.probe}>
        <For each={own.items}>{(item, i) => <>{entry(item, i(), false)}</>}</For>
        <span class="flex-none"><IconButton icon="ellipsis" label={moreName()} tabIndex={-1} /></span>
      </div>
    </div>
  );
}
