// How the window is laid out, beside what the address holds: the conversations panel collapsed
// to the pane bar, widened or dragged to a width, the tabs rail collapsed to its icons, and on a
// phone which of the page or the conversations is on screen.
// Not in the URL: the wiki lists `pane`/`rpane` for toolbar panes (router.ts), not the panel's width.
// The panel's collapsed, wide and width and the rail's collapse are kept per machine in
// localStorage (`papote.layout`), so Papote opens again as it was left, a restart included.

import { createSignal } from "solid-js";
import { createStore, unwrap } from "solid-js/store";
import { isRecord } from "../api/patch";
import { readStoredJson, writeStored } from "./browserStorage";
import { keptRead, keptSignal } from "./kept";
import { keptPlaceStore } from "./placeKept";
import { framedWorkspace, navigate, rightPaneParam, withConversation, withRightPane } from "./router";

/** localStorage's key. */
export const LAYOUT_KEY = "papote.layout";

export interface KeptLayout {
  collapsed: boolean;
  wide: boolean;
  dockWidth: number | null;
  /** The composer's text box height in CSS pixels as its top line was dragged; null: its two rows. */
  composerHeight: number | null;
  /** A tab's left pane width in CSS pixels as its splitter dragged it; null: its default 16.5rem. */
  paneWidth: number | null;
  /** Each top-bar view item's width once drawn, by `plugin.item`: reserved while it loads again. */
  barItems: Record<string, number>;
  /** The tabs rail collapsed to its icons by the person (ui/frame/TabsRail.tsx). */
  tabsCollapsed: boolean;
}

/** The widest a top-bar item's kept width may be, in CSS pixels. */
export const BAR_ITEM_MAX_PX = 480;

/** A positive finite number, rounded; anything else null. */
function pixels(w: unknown): number | null {
  return typeof w === "number" && Number.isFinite(w) && w > 0 ? Math.round(w) : null;
}

/** The kept top-bar item widths that read: finite, from 0 to `BAR_ITEM_MAX_PX`. */
function barItemWidths(value: unknown): Record<string, number> {
  const widths: Record<string, number> = {};
  if (!isRecord(value)) return widths;
  for (const [key, w] of Object.entries(value)) {
    if (typeof w === "number" && Number.isFinite(w) && w >= 0 && w <= BAR_ITEM_MAX_PX) widths[key] = Math.round(w);
  }
  return widths;
}

/** A stored value as the layout: what does not read keeps its default. Pure. */
export function parseLayout(value: unknown): KeptLayout {
  const v = isRecord(value) ? value : {};
  return {
    collapsed: v.collapsed === true,
    wide: v.wide === true,
    dockWidth: pixels(v.dockWidth),
    composerHeight: pixels(v.composerHeight),
    paneWidth: pixels(v.paneWidth),
    barItems: barItemWidths(v.barItems),
    tabsCollapsed: v.tabsCollapsed === true,
  };
}

const kept = parseLayout(readStoredJson(LAYOUT_KEY));

const [collapsedSignal, setCollapsedSignal] = createSignal(kept.collapsed);
const [wideSignal, setWideSignal] = createSignal(kept.wide);
const [dockWidthSignal, setDockWidthSignal] = createSignal<number | null>(kept.dockWidth);
const [composerHeightSignal, setComposerHeightSignal] = createSignal<number | null>(kept.composerHeight);
const [paneWidthSignal, setPaneWidthSignal] = createSignal<number | null>(kept.paneWidth);
const [tabsCollapsedSignal, setTabsCollapsedSignal] = createSignal(kept.tabsCollapsed);
// A store, so a box's reserved width follows each new measurement of its own key only.
const [barItems, setBarItems] = createStore<Record<string, number>>(kept.barItems);

function save(): void {
  writeStored(
    LAYOUT_KEY,
    JSON.stringify({
      collapsed: collapsedSignal(),
      wide: wideSignal(),
      dockWidth: dockWidthSignal(),
      composerHeight: composerHeightSignal(),
      paneWidth: paneWidthSignal(),
      barItems: unwrap(barItems),
      tabsCollapsed: tabsCollapsedSignal(),
    }),
  );
}

/** The tabs rail shows its icons alone, as the person chose; kept across reloads. */
export const tabsCollapsed = tabsCollapsedSignal;
export function setTabsCollapsed(value: boolean): void {
  setTabsCollapsedSignal(value);
  save();
}

/** The width a top-bar view item had once drawn on this machine, in CSS pixels; null: none kept. Reactive, per key. */
export function barItemWidth(key: string): number | null {
  const w: unknown = barItems[key];
  return typeof w === "number" ? w : null;
}

/** Keeps a drawn top-bar item's width (capped at `BAR_ITEM_MAX_PX`); saved only when it changed. */
export function keepBarItemWidth(key: string, width: number): void {
  if (!Number.isFinite(width)) return;
  const w = Math.min(Math.max(Math.round(width), 0), BAR_ITEM_MAX_PX);
  if (barItemWidth(key) === w) return;
  setBarItems(key, w);
  save();
}

/** A tab's left pane width as its splitter dragged it (one width for every tab's pane); null: the default. */
export const paneWidth = paneWidthSignal;
export function setPaneWidth(value: number | null): void {
  setPaneWidthSignal(value);
  save();
}

/** The composer's text box height as dragged; null: its natural two rows. */
export const composerHeight = composerHeightSignal;
export function setComposerHeight(value: number | null): void {
  setComposerHeightSignal(value);
  save();
}

export const collapsed = collapsedSignal;
export function setCollapsed(value: boolean): void {
  setCollapsedSignal(value);
  save();
}
export const wide = wideSignal;
export function setWide(value: boolean): void {
  setWideSignal(value);
  save();
}
/** The panel's width in CSS pixels as the splitter dragged it; null: the width `wide` picks. */
export const dockWidth = dockWidthSignal;
export function setDockWidth(value: number | null): void {
  setDockWidthSignal(value);
  save();
}
/** Phone only: the conversations fill the screen instead of the page; kept on this machine. */
export const [phoneConvo, setPhoneConvo] = keptSignal("dock.phoneConvo", false, keptRead.boolean);

/** Opens the conversations panel, wherever the layout had put it (another right pane closes). */
export function showConversations(): void {
  setCollapsed(false);
  if (rightPaneParam() !== null) navigate(withRightPane(null));
  setPhoneConvo(true);
}

/** The top bar's workspace switcher is open; Settings' "in <workspace> ▾" opens it too. */
export const [switcherOpen, setSwitcherOpen] = createSignal(false);

/** Whether each place (Home, or a workspace by slug) shows its New conversation form: a draft. */
const startOpen = keptPlaceStore("dock.start.open", false, keptRead.boolean);

/**
 * The panel shows its New conversation form (its ＋ New, or the full view's), in `place` (null:
 * Home), by default the place the page holds. Each place keeps its own, across reloads.
 */
export function startingNew(place: string | null = framedWorkspace()): boolean {
  return startOpen.get(place);
}
export function setStartingNew(value: boolean, place: string | null = framedWorkspace()): void {
  startOpen.set(place, value);
}

/** Bumped to have the New conversation form focus its message box, when it is already on screen too. */
const [startFocusSignal, setStartFocus] = createSignal(0);
export const startFocus = startFocusSignal;

/**
 * The panel's New conversation form, ready to type in: the open conversation closes, the panel
 * opens, and the message box takes the focus. Its agent is the Assistant unless the form already
 * on screen had another chosen. The `conversation.new` command and the work area's "Ask the Assistant".
 */
export function startNewConversation(): void {
  navigate(withConversation(null));
  showConversations();
  setStartingNew(true);
  setStartFocus((n) => n + 1);
}

/** Text the New conversation form takes into its message box as it opens, then clears; null: none. */
const [startPromptSignal, setStartPrompt] = createSignal<{ text: string } | null>(null);
export const startPrompt = startPromptSignal;

/** The form took the prompt: it is not given again. */
export function takeStartPrompt(): void {
  setStartPrompt(null);
}

/**
 * The New conversation form, as `startNewConversation` opens it, with `prompt` in its message box:
 * nothing is sent (a power plugin's `papote.conversations.start`).
 */
export function startNewConversationWith(prompt: string): void {
  setStartPrompt({ text: prompt });
  startNewConversation();
}
