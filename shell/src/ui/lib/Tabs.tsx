// `ui-tabs`, a strip of tabs: the Files mockup's editor tabs (unsaved dot, lock, preview in
// italics, close ✕, a ⋯ that opens the tab's menu, right-click, middle-click to close, double-click,
// drag to reorder: rowDrag.ts; an inline rename: TabRename.tsx). Calls back with the tab's `key`:
// `onSelect`, `onClose`, `onReorder(key, to)`, `onContextMenu`, `onActivate` (double-click) and
// `onRename`. Keys: ← → Home End move among the tabs, Enter or Space selects, Delete closes,
// Ctrl+Shift+← → moves the tab, the Menu key or Shift+F10 opens its menu. A long label is cut with
// an ellipsis at 16rem; the tab's accessible name and tooltip keep it whole. A tab's `mark` (an
// agent's session: `bot` and a title) is a pill after the label, its text cut the same way; its
// `label` joins the tab's name and tooltip, the pill itself is not read out.
// The mark's text is cut at 10rem (the label's stays 16rem), so a tab stays under about 27rem.
// A strip fuller than its width scrolls sideways (a vertical wheel too), the edge(s) with more tabs
// faded (stripScroll.ts, as the top bar's strip): the current tab, and a tab the arrows focus, is
// brought clear of the fade when the strip is first drawn and when another tab becomes the current
// one, by the strip's own scroll; a current tab whole in view that grows (its unsaved dot, say) is
// kept whole in view. The box (`.ui-tabs`) holds the line and the background, whole while the list
// in it (`role="tablist"`, tabs only) fades; with `onAdd`, on any look, a "+" button stands in the
// box after the list, so a full strip never scrolls it away.

import type { TabMark } from "@papote/plugin";
import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, splitProps } from "solid-js";
import { FADE_PX, reveal, STRIP_FADE, watchStrip, type MoreSide } from "./stripScroll";
import type { RenameEnd } from "./renameEnd";
import { TabRename } from "./TabRename";
import { tabText, tabTitle } from "./tabStrings";
import { Icon } from "./Icon";
import { FOCUS_INSET } from "./look";
import { classes, cx, type Native } from "./native";
import { dropTarget } from "./listOrder";
import { isMenuKey } from "./menuKey";
import { createRowDrag } from "./rowDrag";
import { moveSettled, orderOf, type PendingMove } from "./tabMoveFocus";

/** The strip's box: the Files mockup's editor tabs (`.edtabs`), its line and background. */
const BOX = "ui-tabs flex min-inline-0 items-stretch border-be border-border bg-surface-2";
/**
 * The list in it, scrolling sideways without a bar, faded where it has more tabs. `relative` makes
 * it the containing block of its tabs' screen-reader words (`sr-only`, absolute): else those of a
 * tab scrolled out of view widen the page around the strip, which then slides.
 */
const STRIP = cx("ui-tabs-list relative flex min-inline-0 flex-[0_1_auto] items-stretch overflow-x-auto [scrollbar-width:none]", STRIP_FADE);
/** The browser look: rounded tabs on a darker strip, the current one joined to the surface below it. */
const BOX_BROWSER = "ui-tabs flex min-inline-0 items-end bg-surface-2 px-2 pt-1.5";
const STRIP_BROWSER = cx("ui-tabs-list relative flex min-inline-0 flex-[0_1_auto] items-end gap-px overflow-x-auto [scrollbar-width:none]", STRIP_FADE);
const TAB_BROWSER = cx(
  "ui-tab group inline-flex min-inline-0 flex-[0_1_15rem] items-center whitespace-nowrap rounded-t-md text-xs text-muted hover:bg-surface",
  "data-current:bg-surface data-current:text-text",
);
/** The "+" after the last tab of the browser look. */
const TAB_ADD = cx(
  "ui-tab-add ms-1 inline-grid inline-[1.75rem] block-[1.75rem] flex-none place-items-center self-center rounded-pill border-0 bg-transparent p-0 text-muted hover:bg-surface hover:text-text",
  "[&_.ui-icon]:inline-[1rem] [&_.ui-icon]:block-[1rem]",
  FOCUS_INSET,
);
/** The "+" of the other looks: a square as tall as the strip, after the list. */
const TAB_ADD_PLAIN = cx(
  "ui-tab-add inline-grid min-inline-[2rem] flex-none place-items-center border-0 bg-transparent px-2 text-muted hover:bg-surface hover:text-text",
  "[&_.ui-icon]:inline-[0.9rem] [&_.ui-icon]:block-[0.9rem]",
  FOCUS_INSET,
);
/** A tab; the current one on the surface, the accent on its top edge. */
const TAB = cx(
  "ui-tab group inline-flex flex-none items-center whitespace-nowrap border-e border-border text-xs text-muted",
  "data-current:bg-surface data-current:font-semibold data-current:text-text data-current:shadow-[inset_0_2px_0_var(--accent)]",
);
const TAB_BUTTON = cx(
  "ui-tab-btn inline-flex min-inline-0 items-center gap-[0.4rem] border-0 bg-transparent px-[0.8rem] py-[0.4rem]",
  "[&_.ui-icon]:inline-[0.85rem] [&_.ui-icon]:block-[0.85rem]",
  FOCUS_INSET,
);
/** The ✕ and the ⋯ at a tab's end. */
const TAB_END_BUTTON = cx(
  "inline-grid place-items-center inline-[1.2rem] block-[1.2rem] me-[0.35rem] rounded-sm border-0 bg-transparent p-0 text-muted hover:bg-surface-2 hover:text-text",
  "[&_.ui-icon]:inline-[0.85rem] [&_.ui-icon]:block-[0.85rem]",
);
const TAB_CLOSE = cx("ui-tab-x", TAB_END_BUTTON);
/** The ⋯ of a tab with a menu: shown on hover, on the current tab and while the tab has focus. */
const TAB_MORE = cx(
  "ui-tab-more",
  TAB_END_BUTTON,
  "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 group-data-current:opacity-100 focus-visible:opacity-100",
);
/** The label, cut with an ellipsis past 16rem. */
const TAB_LABEL = "ui-tab-label min-inline-0 max-inline-[16rem] overflow-hidden text-ellipsis";
/** A tab's second mark: the Terminal mockup's `.tm-agent` pill. */
const TAB_MARK = cx(
  "ui-tab-mark inline-flex flex-none items-center gap-[0.2rem] rounded-pill bg-accent-soft ps-[0.3rem] pe-[0.4rem] py-[0.05rem]",
  "text-xs font-semibold text-accent-text [&_.ui-icon]:inline-[0.75rem] [&_.ui-icon]:block-[0.75rem]",
);
/** The mark's text, cut with an ellipsis past 10rem (the label's limit is 16rem). */
const TAB_MARK_TEXT = "ui-tab-mark-text min-inline-0 max-inline-[10rem] overflow-hidden text-ellipsis";

export interface TabItem {
  key: string;
  label: string;
  icon?: string;
  /** Not saved. */
  dot?: boolean;
  /** Read only. */
  lock?: boolean;
  /** In italics. */
  preview?: boolean;
  closable?: boolean;
  current?: boolean;
  /** The tab has a menu: a ⋯ button opens it (onContextMenu), as right-click does. */
  menu?: boolean;
  /** The label is drawn in a field to rename it (onRename). */
  editing?: boolean;
  /** The longest name the rename field takes (1 to 10,000; 256 when absent). */
  maxLength?: number;
  /** A second mark after the label; its `label` joins the tab's name and tooltip. */
  mark?: TabMark;
}

/** Where a tab's menu was asked for: a right-click's point, or below the tab for a key. */
export interface TabMenuRequest {
  key: string;
  /** In window pixels. */
  x: number;
  y: number;
  via: "mouse" | "key";
  from: HTMLElement;
}

export interface TabsProps extends Native<HTMLDivElement> {
  /** The strip's accessible name. */
  label: string;
  tabs: readonly TabItem[];
  reorderable?: boolean;
  /** `browser`: the look of a browser's tabs (rounded, joined to the page below, a flexible width). */
  look?: "browser";
  /** The accessible name of the "+" after the strip, drawn on any look when `onAdd` is set. */
  addLabel?: string;
  onAdd?: () => void;
  onSelect?: (key: string) => void;
  onClose?: (key: string) => void;
  onReorder?: (key: string, to: number) => void;
  onContextMenu?: (request: TabMenuRequest) => void;
  /** A double-click on the tab. */
  onActivate?: (key: string) => void;
  /** The rename of tab `key` ended: its new name (trimmed), or a cancel. */
  onRename?: (key: string, end: RenameEnd) => void;
  /** A plugin view's strip: its view's root, so a rename field takes the focus only as focusGate.ts allows. */
  focusRoot?: () => Element | undefined;
}

export function Tabs(props: TabsProps) {
  const [own, rest] = splitProps(props, ["label", "tabs", "reorderable", "look", "addLabel", "onAdd", "onSelect", "onClose", "onReorder", "onContextMenu", "onActivate", "onRename", "focusRoot", "class"]);
  const browser = () => own.look === "browser";
  const hasCurrent = () => own.tabs.some((t) => t.current === true);
  /** The list that scrolls (`role="tablist"`), in the strip's box. */
  let strip: HTMLElement | undefined;
  const [more, setMore] = createSignal<MoreSide>(null);
  onMount(() => { if (strip) onCleanup(watchStrip(strip, setMore)); });
  /** Brings the tab holding `el` clear of the fades. */
  const show = (el: HTMLElement | null | undefined) => {
    const tab = el?.closest<HTMLElement>("[data-key]");
    if (strip && tab) reveal(strip, tab);
  };

  const select = (tab: TabItem) => { if (tab.current !== true) own.onSelect?.(tab.key); };
  const close = (tab: TabItem) => { if (tab.closable === true) own.onClose?.(tab.key); };
  const reorder = (key: string, to: number) => {
    const from = own.tabs.findIndex((t) => t.key === key);
    if (from < 0 || to < 0 || to >= own.tabs.length || to === from || own.reorderable !== true) return;
    own.onReorder?.(key, to);
  };
  const drag = createRowDrag({
    axis: "x",
    item: "[data-key]",
    // The tab is a button: a press on it may start a drag, one on its close button may not.
    pressable: (e) => !(e.target instanceof Element && e.target.closest("[data-action=\"close-tab\"], [data-action=\"tab-menu\"]")),
    enabled: () => own.reorderable === true && own.onReorder !== undefined,
    moving: (key) => [key],
    target: (keys, over, side) => dropTarget([own.tabs.map((t) => t.key)], keys, over, side, false),
    drop: (keys, to) => { if (keys[0] !== undefined) reorder(keys[0], to.index); },
  });
  /** Focus moves among the tabs; nothing is selected until Enter, Space or a click. */
  const focusTab = (i: number) => {
    const all = strip?.querySelectorAll<HTMLElement>('[role="tab"]');
    if (!all || all.length === 0) return;
    const tab = all[(i + all.length) % all.length];
    tab?.focus({ preventScroll: true });
    show(tab);
  };
  /** The tab of `key`, as drawn now. */
  const tabButton = (key: string) => {
    for (const b of strip?.querySelectorAll<HTMLElement>('[role="tab"]') ?? []) if (b.closest<HTMLElement>("[data-key]")?.dataset.key === key) return b;
    return undefined;
  };
  /** A tab moved by the keys keeps the focus once drawn at its place, though drawn anew (tabMoveFocus.ts). */
  let pending: PendingMove | null = null;
  createEffect(() => {
    const keys = own.tabs.map((t) => t.key);
    if (!pending) return;
    if (moveSettled(pending, keys) === "wait") return;
    const key = pending.key;
    pending = null;
    const active = document.activeElement;
    // Only when the focus fell with the old tab (or stayed in the strip): never taken from elsewhere.
    if (active === null || active === document.body || strip?.contains(active) === true) tabButton(key)?.focus();
  });
  // The current tab comes into view when the strip is first drawn and when another tab becomes the
  // current one: the strip's own scroll, just enough to clear the fade, never the page's. When the
  // current tab grows (its dot, lock, label or mark) it is kept so, but only if it was whole in view
  // before. No other update scrolls it, so the person's own scroll of the strip is kept.
  const currentKey = createMemo(() => own.tabs.find((t) => t.current === true)?.key);
  /** What sets the current tab's width; a string, so an equal one redrawn wakes nothing. */
  const currentLook = createMemo(() => {
    const t = own.tabs.find((c) => c.current === true);
    return t ? JSON.stringify([t.label, t.icon, t.dot, t.lock, t.mark?.icon, t.mark?.text, t.closable, t.menu, t.editing]) : "";
  });
  /** The current tab's key and width when last measured: its element may have been drawn anew since. */
  let measured: { key: string | undefined; width: number } | undefined;
  createEffect(on([currentKey, currentLook], ([key]) => {
    const tab = strip?.querySelector<HTMLElement>("[data-key][data-current]");
    if (!strip || !tab) { measured = undefined; return; }
    const s = strip.getBoundingClientRect();
    const t = tab.getBoundingClientRect();
    const before = measured?.key === key ? measured : undefined;
    measured = { key, width: t.width };
    if (before) {
      // The same tab changed: it grew at its end side; its box before must have been whole in view,
      // give or take a pixel (the strip's scroll is whole pixels, a tab's box is not).
      const grew = t.width - before.width;
      const rtl = getComputedStyle(strip).direction === "rtl";
      if (grew <= 0 || t.left + (rtl ? grew : 0) < s.left - 1 || t.right - (rtl ? 0 : grew) > s.right + 1) return;
      // Only its end side moved: with that side still clear of the fade nothing is hidden by the
      // growth, and a start the person left cut or in the fade stays where they put it.
      if (rtl ? t.left >= s.left + FADE_PX : t.right <= s.right - FADE_PX) return;
    }
    show(tab);
  }));
  const addName = () => own.addLabel || tabText("add");
  /** A rename ended: by Enter or Escape, focus goes back to the tab, drawn again by then. */
  const renamed = (tab: TabItem, end: RenameEnd, byKey: boolean) => {
    const key = tab.key;
    own.onRename?.(key, end);
    if (!byKey) return;
    requestAnimationFrame(() => { tabButton(key)?.focus(); });
  };
  /** The ⋯ opens the menu below itself, as right-click does at the pointer. */
  const openMenu = (tab: TabItem, from: HTMLElement) => {
    const r = from.getBoundingClientRect();
    own.onContextMenu?.({ key: tab.key, x: r.left, y: r.bottom, via: "mouse", from });
  };
  const onKey = (e: KeyboardEvent & { currentTarget: HTMLElement }, tab: TabItem, i: number) => {
    if (e.ctrlKey && e.shiftKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      e.preventDefault();
      const to = i + (e.key === "ArrowLeft" ? -1 : 1);
      if (to >= 0 && to < own.tabs.length && own.reorderable === true) pending = { key: tab.key, order: orderOf(own.tabs.map((t) => t.key)) };
      reorder(tab.key, to);
      return;
    }
    pending = null;
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const moves: Record<string, number> = { ArrowLeft: i - 1, ArrowRight: i + 1, Home: 0, End: -1 };
    const to = moves[e.key];
    if (to !== undefined) {
      e.preventDefault();
      focusTab(to);
    } else if (e.key === "Delete") {
      e.preventDefault();
      close(tab);
    } else if (isMenuKey(e)) {
      e.preventDefault();
      e.stopPropagation();
      const r = e.currentTarget.getBoundingClientRect();
      own.onContextMenu?.({ key: tab.key, x: r.left, y: r.bottom, via: "key", from: e.currentTarget });
    }
  };

  return (
    <div
      {...rest}
      ref={(el) => { if (typeof rest.ref === "function") rest.ref(el); }}
      class={classes(browser() ? BOX_BROWSER : BOX, own.class)}
    >
    <div
      ref={(el) => { strip = el; }}
      class={browser() ? STRIP_BROWSER : STRIP}
      role="tablist"
      aria-label={own.label}
      data-more={more() ?? undefined}
      {...drag.handlers}
      onPointerDown={(e) => { pending = null; drag.handlers.onPointerDown(e); }}
    >
      <For each={own.tabs}>
        {(tab, i) => (
          <div class={browser() ? TAB_BROWSER : TAB} role="presentation" data-current={tab.current === true ? "" : undefined} data-key={tab.key}>
            <Show when={tab.editing === true} fallback={<button
              type="button"
              role="tab"
              class={cx(TAB_BUTTON, tab.closable === true && "pe-1", browser() && "flex-1 justify-start text-start")}
              data-preview={tab.preview === true ? "" : undefined}
              aria-selected={tab.current === true ? "true" : "false"}
              tabindex={tab.current === true || (!hasCurrent() && i() === 0) ? 0 : -1}
              aria-keyshortcuts={tab.closable === true ? "Delete" : undefined}
              title={tabTitle(tab)}
              onClick={() => { if (!drag.takeClick()) select(tab); }}
              onDblClick={() => { own.onActivate?.(tab.key); }}
              onAuxClick={(e) => {
                if (e.button !== 1) return;
                e.preventDefault();
                close(tab);
              }}
              on:contextmenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                own.onContextMenu?.({ key: tab.key, x: e.clientX, y: e.clientY, via: "mouse", from: e.currentTarget });
              }}
              on:keydown={(e) => { onKey(e, tab, i()); }}
            >
              <Icon name={tab.icon ?? null} />
              <Show when={tab.lock === true}>
                <Icon name="lock" class="ui-tab-lock" />
                <span class="sr-only">{tabText("readOnly")}</span>
              </Show>
              <span class={cx(TAB_LABEL, tab.preview === true && "italic", browser() && "flex-1 text-start")}>{tab.label}</span>
              <Show when={tab.dot === true}>
                <span class="ui-tab-dot mx-[0.2rem] inline-[7px] block-[7px] rounded-[50%] bg-pending-text" aria-hidden="true" />
                <span class="sr-only">{tabText("notSaved")}</span>
              </Show>
              <Show when={tab.mark}>
                {(mark) => (
                  <>
                    <Show when={mark().icon !== undefined || mark().text !== undefined}>
                      <span class={TAB_MARK} aria-hidden="true">
                        <Show when={mark().icon}>{(icon) => <Icon name={icon()} />}</Show>
                        <Show when={mark().text}>{(text) => <span class={TAB_MARK_TEXT}>{text()}</span>}</Show>
                      </span>
                    </Show>
                    <span class="sr-only">{tabText("marked", { mark: mark().label })}</span>
                  </>
                )}
              </Show>
            </button>}>
              <span class="ui-tab-editing inline-flex min-inline-0 items-center ps-[0.45rem] [&_.ui-icon]:inline-[0.85rem] [&_.ui-icon]:block-[0.85rem]">
                <Icon name={tab.icon ?? null} />
                <TabRename label={tab.label} maxLength={tab.maxLength} focusRoot={own.focusRoot} onEnd={(end, byKey) => { renamed(tab, end, byKey); }} />
              </span>
            </Show>
            {/* The ⋯ and the ✕ are for the mouse only: a tab list holds only tabs; the Menu key or
                Shift+F10 opens the menu and Delete closes the focused tab (its aria-keyshortcuts
                says so). They keep their names for tools that read them. */}
            <Show when={tab.menu === true && tab.editing !== true}>
              <button
                type="button"
                class={TAB_MORE}
                tabindex="-1"
                aria-hidden="true"
                aria-label={tabText("more", { label: tab.label })}
                title={tabText("more", { label: tab.label })}
                aria-haspopup="menu"
                data-action="tab-menu"
                onClick={(e) => { openMenu(tab, e.currentTarget); }}
              >
                <Icon name="ellipsis" />
              </button>
            </Show>
            <Show when={tab.closable === true && tab.editing !== true}>
              <button
                type="button"
                class={TAB_CLOSE}
                tabindex="-1"
                aria-hidden="true"
                aria-label={tabText("close", { label: tab.label })}
                title={tabText("close", { label: tab.label })}
                data-action="close-tab"
                onClick={() => { close(tab); }}
              >
                <Icon name="x" />
              </button>
            </Show>
          </div>
        )}
      </For>
    </div>
      {/* Not a tab: beside the list, so the tab list holds only tabs and a full strip keeps it in view. */}
      <Show when={own.onAdd !== undefined}>
        <button type="button" class={browser() ? TAB_ADD : TAB_ADD_PLAIN} aria-label={addName()} title={addName()} data-action="add-tab" onClick={() => { own.onAdd?.(); }}>
          <Icon name="plus" />
        </button>
      </Show>
    </div>
  );
}
