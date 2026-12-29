// `ui-breadcrumb`: a trail of places from the root to the current one. The last step is the
// current page (`aria-current`) and cannot be pressed. When the trail does not fit, the steps
// before the last are folded, from the first, into a `…` button that opens them as a menu.

import { For, Show, createEffect, createSignal, on, splitProps } from "solid-js";
import type { BreadcrumbItem } from "@papote/plugin";
import { Icon } from "../Icon";
import { FOCUS_INSET, MIRROR_RTL } from "../look";
import { Menu, MenuItem } from "../Menu";
import { classes, type Native } from "../native";
import { createFitMeasure, PROBE } from "./fitMeasure";
import { breadcrumbFit } from "./navModel";
import { navWords } from "./navStrings";

const STEP = `ui-crumb flex-none rounded-sm border-0 bg-transparent px-1 py-[0.1rem] text-sm text-muted hover:bg-surface-2 hover:text-text ${FOCUS_INSET}`;
const CURRENT = "ui-crumb-current min-inline-0 truncate px-1 py-[0.1rem] text-sm font-semibold text-text";
export const BREADCRUMB = "ui-breadcrumb relative flex min-inline-0 flex-1 overflow-hidden [.ui-stack>&]:flex-none";
const SEP = "ui-crumb-sep flex-none text-muted [&_.ui-icon]:inline-[0.85rem] [&_.ui-icon]:block-[0.85rem]";

export interface BreadcrumbProps extends Native<HTMLElement> {
  label: string;
  items: readonly BreadcrumbItem[];
  /** The last step is the page shown (true, the default), or every step is pressable (false). */
  current?: boolean;
  /** The folded steps' menu's accessible name and the `…` button's. */
  moreLabel?: string;
  onSelect?: (key: string) => void;
}

export function Breadcrumb(props: BreadcrumbProps) {
  const [own, rest] = splitProps(props, ["label", "items", "current", "moreLabel", "onSelect", "class"]);
  const fit = createFitMeasure();
  const [open, setOpen] = createSignal(false);
  const [more, setMore] = createSignal<HTMLElement>();
  // New steps are measured again; a label that changes width is caught by the probe's observer.
  createEffect(on(() => own.items, () => { queueMicrotask(fit.measure); }, { defer: true }));
  /** How many steps from the last are drawn. */
  const kept = () => {
    const w = fit.widths();
    // The probe holds the steps, then the `…` button last.
    const steps = w.slice(0, own.items.length);
    return steps.length === own.items.length ? breadcrumbFit(steps, fit.available(), w[own.items.length] ?? 0) : own.items.length;
  };
  const first = () => own.items.length - kept();
  const folded = () => own.items.slice(0, first());
  const shown = () => own.items.slice(first());
  const moreName = () => own.moreLabel ?? navWords.t("more");
  const step = (item: BreadcrumbItem, index: number, last: boolean, interactive: boolean) => (
    <li class="flex flex-none items-center gap-1" data-key={item.key}>
      <Show when={index > 0}><span class={SEP} aria-hidden="true"><Icon name="chevron-right" class={MIRROR_RTL} /></span></Show>
      <Show
        when={!last || own.current === false}
        fallback={<span class={CURRENT} aria-current={interactive ? "page" : undefined}><Icon name={item.icon ?? null} />{item.label}</span>}
      >
        <button type="button" class={STEP} tabindex={interactive ? undefined : -1} onClick={() => { own.onSelect?.(item.key); }}>
          <Icon name={item.icon ?? null} />{item.label}
        </button>
      </Show>
    </li>
  );
  // It takes the room left in a row; in a stack (a column) it keeps its own height: grown and
  // clipped, it would shrink to nothing beside a sibling that fills (a Wiki page's Markdown).
  return (
    <nav {...rest} class={classes(BREADCRUMB, own.class)} aria-label={own.label} ref={fit.bar}>
      <ol class="m-0 flex min-inline-0 list-none flex-nowrap items-center gap-1 p-0">
        <Show when={folded().length > 0}>
          <li class="flex flex-none items-center gap-1">
            <button
              type="button"
              class={STEP}
              ref={setMore}
              aria-label={moreName()}
              title={moreName()}
              onClick={() => { setOpen(!open()); }}
            >
              …
            </button>
            <Menu open={open()} anchor={more()} label={moreName()} onClose={() => { setOpen(false); }}>
              <For each={folded()}>{(item) => <MenuItem label={item.label} icon={item.icon} onSelect={() => { own.onSelect?.(item.key); }} />}</For>
            </Menu>
          </li>
        </Show>
        <For each={shown()}>
          {(item, i) => <>{step(item, first() + i(), first() + i() === own.items.length - 1, true)}</>}
        </For>
      </ol>
      <ol class={PROBE} aria-hidden="true" inert ref={fit.probe}>
        <For each={own.items}>{(item, i) => <>{step(item, i(), i() === own.items.length - 1, false)}</>}</For>
        <li class="flex-none"><span class={STEP}>…</span></li>
      </ol>
    </nav>
  );
}
