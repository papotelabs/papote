// `ui-toolbar`: a row of actions. An entry is `always` in the bar, `auto` (in the bar while it
// fits, else in the overflow menu, the last first) or `menu` (always in the overflow menu). A hidden
// copy of the row measures every entry, so the fit does not depend on what is drawn. An entry with
// `pressed` is a toggle. Looks and arithmetic: navModel.ts.

import { For, Show, createEffect, createSignal, splitProps } from "solid-js";
import type { ToolbarItem } from "@papote/plugin";
import { Button, IconButton } from "../Button";
import { Menu, MenuDivider, MenuItem } from "../Menu";
import { classes, type Native } from "../native";
import { createFitMeasure, PROBE } from "./fitMeasure";
import { labelShown, toolbarFit } from "./navModel";

/** The space between two entries, in px (`gap-1`). */
const GAP_PX = 4;

export interface ToolbarProps extends Native<HTMLElement> {
  label: string;
  items: readonly ToolbarItem[];
  /** The overflow button's accessible name and tooltip. */
  overflowLabel?: string;
  onPress?: (key: string) => void;
}

export function Toolbar(props: ToolbarProps) {
  const [own, rest] = splitProps(props, ["label", "items", "overflowLabel", "onPress", "class"]);
  const fit = createFitMeasure();
  const [open, setOpen] = createSignal(false);
  const [more, setMore] = createSignal<HTMLElement>();
  createEffect(() => { own.items.map((i) => `${i.key}${i.label}${i.icon ?? ""}${i.iconOnly === true}${i.show ?? ""}${i.separator === true}`); queueMicrotask(fit.measure); });
  const moreName = () => own.overflowLabel ?? "More";
  /** Which entries are in the bar: all of them until the probe has measured. */
  const inBar = (): boolean[] => {
    const w = fit.widths();
    if (w.length !== own.items.length + 1) return own.items.map((i) => i.show !== "menu");
    return toolbarFit(own.items.map((i, k) => ({ show: i.show ?? "always", width: w[k] ?? 0 })), fit.available(), w[own.items.length] ?? 0, GAP_PX);
  };
  const barItems = () => { const f = inBar(); return own.items.filter((_, k) => f[k]); };
  const menuItems = () => { const f = inBar(); return own.items.filter((_, k) => !f[k]); };
  const control = (item: ToolbarItem) => (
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
        onPress={() => { own.onPress?.(item.key); }}
      >
        {item.label}
      </Button>
    </Show>
  );
  const entry = (item: ToolbarItem, index: number, live: boolean) => (
    <span class="flex flex-none items-center gap-1" data-live={live ? "" : undefined}>
      <Show when={item.separator === true && index > 0}><span class="ui-toolbar-sep inline-px block-[1.2rem] flex-none bg-border" aria-hidden="true" /></Show>
      {control(item)}
    </span>
  );
  return (
    <div {...rest} role="toolbar" aria-label={own.label} class={classes("ui-toolbar relative flex min-inline-0 flex-1 items-center gap-1 overflow-hidden", own.class)} ref={fit.bar}>
      <For each={barItems()}>{(item, i) => <>{entry(item, i(), true)}</>}</For>
      <Show when={menuItems().length > 0}>
        <span class="flex flex-none items-center">
          <IconButton icon="ellipsis" label={moreName()} ref={setMore} onPress={() => { setOpen(!open()); }} />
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
