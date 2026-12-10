// A menu's items drawn from data (contextMenu.ts's `MenuEntry`), inside a library Menu: actions,
// separators and submenus, at any depth, with the one look of MenuItem. A submenu opens beside
// its item, flipped to the other side or moved up when the window has no room (placement.ts):
// on hover (after a short pause, so crossing an item on the way does not open it), a click,
// Enter, Space or →; ← or Escape closes it and gives the focus back to its item. Choosing an
// action closes the whole menu (MenuItem's `MenuChosen`, which reaches through the portals).

import { For, Match, Show, Switch, createSignal, onCleanup, untrack, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import { SEPARATOR, isSubmenu, type MenuEntry, type MenuSubmenu } from "./contextMenu";
import { MENU, MenuDivider, MenuItem } from "./Menu";
import { MENU_ITEMS, boxOf, layerFor, menuKeys, useOverlay, usePosition } from "./overlay";

/** How long the pointer rests on an item before its submenu opens, or another closes. */
export const HOVER_MS = 180;

/** Which way a submenu opens: as its parent did, so a deep one does not cover the menu it came from. */
export type Side = "right" | "left";

export function MenuEntries(props: { entries: readonly MenuEntry[]; side?: Side }): JSX.Element {
  /** The submenu open at this level, and whether the keyboard opened it (it then takes focus). */
  const [open, setOpen] = createSignal<{ id: string; anchor: HTMLElement; focus: boolean } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const later = (f: () => void) => {
    clearTimeout(timer);
    timer = setTimeout(f, HOVER_MS);
  };
  onCleanup(() => { clearTimeout(timer); });
  const openSub = (s: MenuSubmenu, anchor: HTMLElement, focus: boolean) => {
    clearTimeout(timer);
    setOpen({ id: s.id, anchor, focus });
  };
  return (
    <For each={props.entries}>
      {(entry) => (
        <Switch>
          <Match when={entry === SEPARATOR}>
            <MenuDivider />
          </Match>
          <Match when={isSubmenu(entry) ? entry : null}>
            {(s) => (
              <>
                <MenuItem
                  label={s().label}
                  icon={s().icon}
                  disabled={s().disabled === true}
                  submenu={{ open: open()?.id === s().id }}
                  data-menu-item={s().id}
                  onPointerEnter={(e) => {
                    const el = e.currentTarget;
                    if (open()?.id !== s().id) later(() => { openSub(s(), el, false); });
                  }}
                  onSelect={(el) => { openSub(s(), el, true); }}
                />
                <Show when={open()?.id === s().id ? open() : null}>
                  {(o) => (
                    <SubmenuPanel
                      label={s().label}
                      id={s().id}
                      side={props.side ?? "right"}
                      anchor={o().anchor}
                      focus={o().focus}
                      onStay={() => { clearTimeout(timer); }}
                      onClose={() => { setOpen(null); }}
                    >
                      {(side) => <MenuEntries entries={s().items} side={side} />}
                    </SubmenuPanel>
                  )}
                </Show>
              </>
            )}
          </Match>
          <Match when={entry !== SEPARATOR && !isSubmenu(entry) ? entry : null}>
            {(a) => (
              <MenuItem
                label={a().label}
                icon={a().icon}
                keys={a().keys}
                detail={a().detail}
                danger={a().danger === true}
                disabled={a().disabled === true}
                checked={a().checked}
                data-menu-item={a().id}
                onPointerEnter={() => { if (open() !== null) later(() => { setOpen(null); }); }}
                onSelect={() => { a().run(); }}
              />
            )}
          </Match>
        </Switch>
      )}
    </For>
  );
}

/**
 * The panel of an open submenu, beside its item: `children` draws its entries, given the side it
 * opened on (its own submenus open that way). Also a plugin's `ui-menu` submenus' (ui/plugins/RemoteMenu.tsx).
 */
export function SubmenuPanel(props: {
  label: string;
  /** `data-submenu`, for tests and anchors. */
  id: string;
  anchor: HTMLElement;
  side: Side;
  /** Opened by a key or a click: its first item takes the focus; by hovering: the focus stays. */
  focus: boolean;
  /** The pointer came into it: a pending hover of the menu it opened from is dropped. */
  onStay: () => void;
  onClose: () => void;
  children: (side: Side) => JSX.Element;
}) {
  const [panel, setPanel] = createSignal<HTMLElement>();
  const open = () => true;
  useOverlay({
    open,
    panel,
    anchor: () => props.anchor,
    close: () => { props.onClose(); },
    focusIn: (p) => { if (props.focus) p.querySelector<HTMLElement>(MENU_ITEMS)?.focus(); },
  });
  const pos = usePosition(open, panel, () => boxOf(props.anchor), () => `${props.side}-start` as const, 0);
  /** The side it ended on, once placed (placement.ts flips it when the window has no room). */
  const opened = (): Side => {
    const p = pos();
    return p !== null && p.left < props.anchor.getBoundingClientRect().left ? "left" : "right";
  };
  // Its item, read now: once closed, its props are gone.
  const item = untrack(() => props.anchor);
  // Closed by Escape, a press outside or a parent closing, it goes from the page at once: focus
  // that was in it goes back to its item.
  onCleanup(() => {
    queueMicrotask(() => {
      const now = document.activeElement;
      if ((now === null || now === document.body || !now.isConnected) && item.isConnected) item.focus();
    });
  });
  const back = () => {
    props.onClose();
    item.focus();
  };
  return (
    <Portal mount={layerFor(props.anchor)}>
      <div
        ref={setPanel}
        class={MENU}
        role="menu"
        aria-label={props.label}
        tabindex="-1"
        data-overlay="menu"
        data-submenu={props.id}
        style={{ left: `${pos()?.left ?? 0}px`, top: `${pos()?.top ?? 0}px`, opacity: pos() ? 1 : 0 }}
        onPointerEnter={() => { props.onStay(); }}
        onKeyDown={(e) => {
          // Its keys are its own, not the menu it opened from.
          e.stopPropagation();
          if (e.key === "ArrowLeft") {
            e.preventDefault();
            back();
            return;
          }
          menuKeys(e, back);
        }}
      >
        {props.children(opened())}
      </div>
    </Portal>
  );
}
