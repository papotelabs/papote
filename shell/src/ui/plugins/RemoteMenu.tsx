// The entries of a `ui-menu` and of its submenus (RemoteOverlays.tsx draws each item): the items
// after a `ui-menu-heading` are a group it names (ui/lib/MenuGroup.tsx), and a `ui-menu-item`
// holding items opens them in a submenu beside it (ui/lib/MenuEntries.tsx's SubmenuPanel), at most
// MAX_MENU_DEPTH levels in all. Each level keeps which of its items has its submenu open: a click,
// Enter, Space or → opens it with the focus in it; hovering an item opens its submenu (or closes
// another) after a short pause, the focus staying; ← or Escape closes it back to its item.

import { For, Show, createMemo, createSignal, onCleanup, type JSX } from "solid-js";
import { MAX_MENU_DEPTH } from "@papote/plugin";
import { textOf } from "../../plugins/components";
import { MenuGroup, MenuHeading } from "../lib/MenuGroup";
import { HOVER_MS, SubmenuPanel, type Side } from "../lib/MenuEntries";
import type { Ctx } from "./remoteCtx";

/** What an item hears from its level of the menu. */
export interface MenuSub {
  /** It holds items: choosing it opens them. */
  has: () => boolean;
  /** Its submenu is open. */
  open: () => boolean;
  /** A click, Enter, Space or →: its submenu opens, the focus in it. */
  opened: (el: HTMLElement) => void;
  /** The pointer came onto it. */
  hovered: (el: HTMLElement) => void;
}

/** A run of entries: those under `heading` (a node id), or before the first heading (null). */
export interface MenuSection {
  heading: string | null;
  ids: string[];
}

/** The entries cut into sections at each heading; `tagOf` reads an entry's tag. */
export function menuSections(ids: readonly string[], tagOf: (id: string) => string | undefined): MenuSection[] {
  const out: MenuSection[] = [{ heading: null, ids: [] }];
  for (const id of ids) {
    if (tagOf(id) === "ui-menu-heading") out.push({ heading: id, ids: [] });
    else out.at(-1)?.ids.push(id);
  }
  return out.filter((s) => s.heading !== null || s.ids.length > 0);
}

export function RemoteMenuEntries(props: {
  ids: readonly string[];
  ctx: Ctx;
  /** 1 for the menu itself, 2 for its submenus, and so on. */
  level: number;
  /** The way this level's submenus open: as the one it is in did. */
  side?: Side;
  item: (id: string, sub: MenuSub) => JSX.Element;
}) {
  const node = (id: string) => {
    const n = props.ctx.rt.tree.nodes[id];
    return n?.kind === "element" ? n : undefined;
  };
  const sections = createMemo(() => menuSections(props.ids, (id) => node(id)?.tag));
  const [open, setOpen] = createSignal<{ id: string; anchor: HTMLElement; focus: boolean } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cancelHover = () => { clearTimeout(timer); };
  onCleanup(cancelHover);

  const childrenOf = (id: string) => node(id)?.children ?? [];
  const has = (id: string) => props.level < MAX_MENU_DEPTH && node(id)?.tag === "ui-menu-item" && childrenOf(id).length > 0;
  const show = (id: string, anchor: HTMLElement, focus: boolean) => {
    cancelHover();
    setOpen({ id, anchor, focus });
  };
  const subFor = (id: string): MenuSub => ({
    has: () => has(id),
    open: () => open()?.id === id,
    opened: (el) => { if (has(id)) show(id, el, true); },
    hovered: (el) => {
      cancelHover();
      if (open()?.id === id) return;
      timer = setTimeout(() => {
        if (has(id)) show(id, el, false);
        else setOpen(null);
      }, HOVER_MS);
    },
  });

  const entry = (id: string) => (
    <>
      {props.item(id, subFor(id))}
      <Show when={open()?.id === id && has(id) ? open() : null}>
        {(o) => (
          <SubmenuPanel
            label={textOf(node(id)?.props.label) || "Menu"}
            id={id}
            side={props.side ?? "right"}
            anchor={o().anchor}
            focus={o().focus}
            onStay={cancelHover}
            onClose={() => { setOpen(null); }}
          >
            {(side) => <RemoteMenuEntries ids={childrenOf(id)} ctx={props.ctx} level={props.level + 1} side={side} item={props.item} />}
          </SubmenuPanel>
        )}
      </Show>
    </>
  );

  return (
    <For each={sections()}>
      {(section) => (
        <Show when={section.heading} fallback={<For each={section.ids}>{entry}</For>}>
          {(heading) => {
            const label = () => textOf(node(heading())?.props.label);
            return (
              <Show when={section.ids.length > 0} fallback={<MenuHeading label={label()} />}>
                <MenuGroup label={label()}>
                  <For each={section.ids}>{entry}</For>
                </MenuGroup>
              </Show>
            );
          }}
        </Show>
      )}
    </For>
  );
}
