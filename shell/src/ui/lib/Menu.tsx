// `ui-menu` (of `MenuItem`s and `MenuDivider`s) and `ui-popover`: drawn in a layer above the page
// (a portal on the page, or in the open modal dialog the anchor is in), opaque, placed by their
// anchor or at a point. The caller owns `open`; Escape, a press outside, Tab out of a menu, a
// chosen item and a popover's own Close (on a phone, or when it leaves no room outside it: popoverLook.ts)
// call `onClose` with the reason. Their way out is overlay.ts's.

import { Show, createComputed, createContext, createEffect, createMemo, createSignal, onCleanup, splitProps, useContext, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import type { ClosePayload, Placement } from "@papote/plugin";
import type { Box } from "../../plugins/placement";
import { keyLabel, onMac } from "../../plugins/keys";
import { refTo } from "./Button";
import { Icon } from "./Icon";
import { mt } from "./menuStrings";
import { pressCounts } from "./trustedPress";
import { selectedText } from "./menuResolve";
import { copyText } from "./textMenu";
import { DISABLED, FOCUS_INSET, OVERLAY, PANEL, TOUCH } from "./look";
import { classes, cx, type Native } from "./native";
import { MENU_ITEMS, boxOf, focusFirst, layerFor, menuKeys, useOverlay, usePosition } from "./overlay";
import { lib } from "./libStrings";
import { POPOVER_CLOSE, POPOVER_CLOSE_BAR, leavesNoRoom, popoverCloseBarShow, popoverWidthLook, popoverWidthStyle } from "./popoverLook";

/** A menu panel's look; the shell's `shell.menu` (ui/plugins/ShellMenu.tsx) draws its panel with it too. */
export const MENU = cx(
  OVERLAY,
  "ui-menu flex flex-col gap-px inline-max min-inline-[12rem] max-inline-[min(22rem,calc(100vw-16px))] max-block-[calc(100dvh-16px)] overflow-y-auto overscroll-contain p-1 border-border-strong",
  PANEL,
);
const MENU_ITEM = cx(
  "ui-menu-item flex items-center gap-2 inline-full rounded-sm border border-transparent bg-transparent px-2 py-[0.35rem] text-start text-sm",
  "hover:bg-surface-2 focus-visible:bg-accent-soft [&_.ui-icon]:inline-[0.95rem] [&_.ui-icon]:block-[0.95rem]",
  FOCUS_INSET,
  DISABLED,
  TOUCH,
);
/** The check mark's column, at the start of a check item. */
const MENU_CHECK = "ui-menu-check inline-[0.9rem] flex-none text-center text-accent-text";
/**
 * A plain item's same column, empty: kept only in a panel that holds a check item, so every label
 * of that menu starts at the same place. A submenu is a panel of its own, beside its parent's.
 */
const MENU_CHECK_KEPT = cx(MENU_CHECK, "hidden [.ui-menu:has([role=menuitemcheckbox])_&]:block");
/**
 * An item's label: one line when it fits the panel's cap; a longer one (a shell's name) wraps onto
 * a second line, long words breaking, and is cut after it. The row centres its icon, check mark
 * and keys beside it.
 */
const MENU_LABEL = "ui-menu-label line-clamp-2 [overflow-wrap:anywhere]";
/** What an item adds to its label (why it is disabled, how many it fits): a quieter second line. */
const MENU_DETAIL = "ui-menu-detail block truncate text-xs text-muted";
/** Keys and the submenu mark, at the end of the row. */
const MENU_KEYS = "ms-auto flex-none font-mono text-xs font-semibold text-muted";
const POPOVER = cx(
  OVERLAY,
  // Its width is popoverLook.ts's.
  // dvh: a phone's window less its browser bars, so the end is never under them.
  "ui-popover max-block-[calc(100dvh-16px)] overflow-auto overscroll-contain p-3 border-border",
  PANEL,
);

export type CloseReason = ClosePayload["reason"];

/** Tells assistive software the anchor opens `kind`, and whether it is open, while both stand. */
function useAnchorState(anchor: () => HTMLElement | undefined, open: () => boolean, kind: "menu" | "dialog"): void {
  createEffect(() => {
    const a = anchor();
    if (!a) return;
    a.setAttribute("aria-haspopup", kind);
    a.setAttribute("aria-expanded", String(open()));
    onCleanup(() => {
      a.removeAttribute("aria-haspopup");
      a.removeAttribute("aria-expanded");
    });
  });
}

interface OverlayPlace {
  open: boolean;
  /** The element it opens from: placed by it, and a press on it is not outside. */
  anchor?: HTMLElement;
  /** Placed by it when there is no anchor (and no point): the view or the panel it belongs to. */
  near?: HTMLElement;
  label: string;
  onClose: (reason: CloseReason) => void;
  children?: JSX.Element;
}

const MenuChosen = createContext<() => void>(() => undefined);

export interface MenuProps extends OverlayPlace, Native<HTMLDivElement> {
  /** A point of the window to open at (a right-click), instead of below the anchor. */
  at?: { x: number; y: number } | null;
  /**
   * A menu at a point (a right-click) starts with Copy for the text selected in the window when it
   * opened, as every right-click menu does (menuResolve.ts); `false` for the one that adds it itself.
   */
  selectionCopy?: boolean;
}

export function Menu(props: MenuProps) {
  const [own, rest] = splitProps(props, ["open", "anchor", "near", "label", "onClose", "children", "at", "class", "selectionCopy"]);
  const [panel, setPanel] = createSignal<HTMLElement>();
  const [selected, setSelected] = createSignal("");
  // Read as it opens, before the click or a focus move changes the selection.
  createComputed(() => { setSelected(own.open && own.at && own.selectionCopy !== false ? selectedText() : ""); });
  const open = () => own.open;
  const anchor = () => own.anchor;
  useAnchorState(anchor, open, "menu");
  const box = (): Box | null => {
    const p = own.at;
    if (p) return { left: p.x, top: p.y, width: 0, height: 0 };
    return boxOf(own.anchor) ?? boxOf(own.near);
  };
  useOverlay({ open, panel, anchor, close: (r) => { own.onClose(r); }, focusIn: (p) => { (p.querySelector<HTMLElement>(MENU_ITEMS) ?? p).focus(); } });
  const pos = usePosition(open, panel, box, () => "bottom-start", 2);
  /** An item was chosen: the menu closes. */
  const chosen = () => { own.onClose("select"); };
  return (
    <Show when={own.open}>
      <Portal mount={layerFor(own.anchor ?? own.near)}>
        <div
          {...rest}
          ref={setPanel}
          class={classes(MENU, own.class)}
          role="menu"
          aria-label={own.label}
          tabindex="-1"
          data-overlay="menu"
          style={{ left: `${pos()?.left ?? 0}px`, top: `${pos()?.top ?? 0}px`, opacity: pos() ? 1 : 0 }}
          onKeyDown={(e) => { menuKeys(e, () => { own.onClose("outside"); }); }}
        >
          <MenuChosen.Provider value={chosen}>
            <Show when={selected()}>
              {(text) => (
                <>
                  <MenuItem label={mt("edit.copy")} keys={keyLabel("Mod+C", onMac())} data-menu-item="text.copy" onSelect={() => { void copyText(text()); }} />
                  <MenuDivider />
                </>
              )}
            </Show>
            {own.children}
          </MenuChosen.Provider>
        </div>
      </Portal>
    </Show>
  );
}

export interface MenuItemProps extends Native<HTMLButtonElement> {
  label: string;
  /** A Lucide name. */
  icon?: string;
  /** Shown only (`Ctrl ↵`). */
  keys?: string;
  danger?: boolean;
  disabled?: boolean;
  /** A check item when set. */
  checked?: boolean;
  /** A second line under the label. */
  detail?: string;
  /**
   * Opens a submenu beside it (the shell's `shell.menu`, not in the plugin contract): marked `›`,
   * `aria-haspopup`, opened by → as well, and choosing it does not close its menu.
   */
  submenu?: { open: boolean };
  /** `el`: the item, to anchor a submenu on. */
  onSelect?: (el: HTMLButtonElement) => void;
}

export function MenuItem(props: MenuItemProps) {
  const [own, rest] = splitProps(props, ["label", "icon", "keys", "danger", "disabled", "checked", "detail", "submenu", "onSelect", "class", "onKeyDown", "ref"]);
  const chosen = useContext(MenuChosen);
  const check = () => typeof own.checked === "boolean";
  // Read in the handlers through a memo made here, in the item's owner: a prop written as a
  // condition (`submenu={a ? { open } : undefined}`) would make a memo with no owner at each press.
  const hasSubmenu = createMemo(() => own.submenu !== undefined);
  // The item itself: a press counts only when it is the person's, aimed at it (trustedPress.ts).
  let itemEl: HTMLButtonElement | undefined;
  return (
    <button
      {...rest}
      ref={(el) => { itemEl = el; refTo(own.ref, el); }}
      type="button"
      class={classes(cx(MENU_ITEM, own.danger === true && "text-bad-text"), own.class)}
      data-danger={own.danger === true ? "" : undefined}
      role={check() ? "menuitemcheckbox" : "menuitem"}
      aria-checked={check() ? own.checked === true : undefined}
      tabindex="-1"
      aria-haspopup={own.submenu ? "menu" : undefined}
      aria-expanded={own.submenu ? own.submenu.open : undefined}
      disabled={own.disabled ?? false}
      onClick={(e) => {
        if (itemEl === undefined || !pressCounts(e, itemEl)) return;
        own.onSelect?.(itemEl);
        if (!hasSubmenu()) chosen();
      }}
      onKeyDown={(e) => {
        if (typeof own.onKeyDown === "function") own.onKeyDown(e);
        if (e.defaultPrevented || !hasSubmenu() || e.key !== "ArrowRight") return;
        e.preventDefault();
        if (itemEl !== undefined && pressCounts(e, itemEl)) own.onSelect?.(itemEl);
      }}
    >
      <span class={check() ? MENU_CHECK : MENU_CHECK_KEPT} aria-hidden="true">{own.checked === true ? "✓" : ""}</span>
      <Icon name={own.icon ?? null} />
      <span class="flex-1 min-inline-0">
        <span class={MENU_LABEL}>{own.label}</span>
        <Show when={own.detail}>{(d) => <span class={MENU_DETAIL}>{d()}</span>}</Show>
      </span>
      <Show when={own.keys}>{(k) => <span class={MENU_KEYS}>{k()}</span>}</Show>
      <Show when={own.submenu}><span class={MENU_KEYS} aria-hidden="true">›</span></Show>
    </button>
  );
}

export function MenuDivider() {
  return <hr class="ui-menu-sep mx-0 my-1 block-px flex-none border-0 bg-border" />;
}

export interface PopoverProps extends OverlayPlace, Native<HTMLDivElement> {
  placement?: Placement;
  /** Its width in rem, steady as its content changes (never wider than the window); none: its content's. */
  width?: number;
  /** `fill`: the window's width less its margins at compact size. */
  compactWidth?: "fill";
  /** Below its anchor, or above where there is more room, never over it: its height capped to that room, scrolled inside. Shell only. */
  fit?: boolean;
}

export function Popover(props: PopoverProps) {
  const [own, rest] = splitProps(props, ["open", "anchor", "near", "label", "onClose", "children", "placement", "width", "compactWidth", "class", "fit"]);
  const [panel, setPanel] = createSignal<HTMLElement>();
  const open = () => own.open;
  const anchor = () => own.anchor;
  useAnchorState(anchor, open, "dialog");
  useOverlay({ open, panel, anchor, close: (r) => { own.onClose(r); }, focusIn: focusFirst });
  const pos = usePosition(open, panel, () => boxOf(own.anchor) ?? boxOf(own.near), () => own.placement ?? "bottom-start", 4, () => own.fit === true);
  const capped = () => { const h = pos()?.maxHeight; return h === undefined ? {} : { "max-height": `${h}px` }; };
  // Placed (on open, on a resize of it or the window): whether a press outside it is still possible.
  const [cramped, setCramped] = createSignal(false);
  createEffect(() => {
    const at = pos();
    const el = panel();
    const box = at && el ? { left: at.left, top: at.top, width: el.offsetWidth, height: el.offsetHeight } : null;
    setCramped(box !== null && leavesNoRoom(box, { width: window.innerWidth, height: window.innerHeight }));
  });
  return (
    <Show when={own.open}>
      <Portal mount={layerFor(own.anchor ?? own.near)}>
        <div
          {...rest}
          ref={setPanel}
          class={classes(cx(POPOVER, popoverWidthLook(own.width, own.compactWidth)), own.class)}
          role="dialog"
          aria-label={own.label}
          tabindex="-1"
          data-overlay="popover"
          style={{ ...popoverWidthStyle(own.width), ...capped(), left: `${pos()?.left ?? 0}px`, top: `${pos()?.top ?? 0}px`, opacity: pos() ? 1 : 0 }}
        >
          {/* A way out by touch where a press outside is out of reach; not where focus starts (overlay.ts's focusFirst). */}
          <div class={cx(POPOVER_CLOSE_BAR, popoverCloseBarShow(cramped()))} data-cramped={cramped() ? "" : undefined}>
            <button
              type="button"
              class={cx(POPOVER_CLOSE, FOCUS_INSET)}
              aria-label={lib("dialog.close")}
              title={lib("dialog.close")}
              data-overlay-close=""
              data-action="close-popover"
              onClick={() => { own.onClose("button"); }}
            >
              <Icon name="x" />
            </button>
          </div>
          {own.children}
        </div>
      </Portal>
    </Show>
  );
}
