// What surrounds the conversations panel in every frame (a workspace, Home): the splitter (drawn in each right pane), the
// pane bar (Conversations, and Activity and the plugins' right panes in a workspace), and the
// compact bottom bar switching page, conversations, Activity and those panes. All three are the
// library's (Splitter, Rail), placed here in the shell's grid (Layout.tsx).

import { createEffect, createMemo, createSignal, on, onCleanup, onMount, type JSX } from "solid-js";
import type { PluginPane } from "../../plugins/contributions";
import { railNeedsYouName } from "../../state/conversationListStrings";
import { collapsed, dockWidth, phoneConvo, setCollapsed, setDockWidth, setPhoneConvo, setWide, wide } from "../../state/layout";
import { afterPanelMotion } from "../../state/motion";
import { navigate, rightPaneParam, withRightPane, type RightPane } from "../../state/router";
import { ActivityIcon, BubbleIcon } from "../icons";
import { Rail, Splitter as LibSplitter, type RailEntry } from "../lib";
import { cx } from "../lib/native";
import { railEntries } from "./frameMenus";

/** The page keeps at least this much room beside the panel, in rem. */
const PAGE_MIN_REM = 28;
/** The panel's narrowest, in rem. */
const DOCK_MIN_REM = 16;

/** The width the shell's grid gives its third column (the panel), and the grid's own, in px. */
function measureDock(shell: HTMLElement): { dock: number; shell: number } {
  const columns = getComputedStyle(shell).gridTemplateColumns.split(" ");
  return { dock: Number.parseFloat(columns[2] ?? "") || 0, shell: shell.clientWidth };
}

/** The shell's grid (Layout.tsx's FrameShell) around `el`. */
const shellOf = (el: HTMLElement | undefined): HTMLElement | null => el?.closest<HTMLElement>("[data-frame-shell]") ?? null;

/**
 * The bar between the page and the right side: dragged, or moved by ← → (Shift: ten rem), Home
 * and End, it resizes the panel; a click or Enter widens or narrows it (the mockup's). It stands
 * first in each right pane (the conversations, Activity, a plugin's), on that pane's start edge,
 * so it is inside the landmark it resizes; the grid's second column is then empty.
 */
export function Splitter() {
  let bar: HTMLDivElement | undefined;
  const [room, setRoom] = createSignal({ dock: 0, shell: 0 });
  const rem = () => Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  const measure = () => {
    const shell = shellOf(bar);
    if (shell) setRoom(measureDock(shell));
  };
  onMount(() => {
    const shell = shellOf(bar);
    if (!shell) return;
    const observer = new ResizeObserver(measure);
    observer.observe(shell);
    // The column animates (Layout.tsx): read it again once it has settled.
    const settled = (e: TransitionEvent) => { if (e.target === shell) measure(); };
    shell.addEventListener("transitionend", settled);
    onCleanup(() => {
      observer.disconnect();
      shell.removeEventListener("transitionend", settled);
    });
  });
  // The grid moves when a preset or a drag changes the width: read it once it has.
  createEffect(on([wide, dockWidth, collapsed], () => { requestAnimationFrame(measure); }));
  const min = () => DOCK_MIN_REM * rem();
  const max = () => Math.max(min(), room().shell - PAGE_MIN_REM * rem());
  const value = () => Math.min(max(), Math.max(min(), dockWidth() ?? room().dock));
  return (
    <LibSplitter
      ref={bar}
      class="absolute! inset-y-0 start-0 group-data-collapsed/shell:hidden max-regular:hidden"
      label="Resize the conversations"
      title="Drag to resize · click to widen or narrow"
      value={value()}
      min={min()}
      max={max()}
      step={rem()}
      grows="after"
      data-action="resize-panel"
      onMove={(v) => { setDockWidth(Math.round(v)); }}
      onActivate={() => {
        setDockWidth(null);
        setWide(!wide());
      }}
    />
  );
}

const SHOWN = "Shown · click to collapse to the bar";

/** The pane bar, the shell's last column: smaller buttons below wide; gone at compact width, where the phone bar holds its panes. */
const PANE_BAR = cx(
  "relative z-6 col-start-4 row-start-1 max-regular:hidden",
  "max-wide:[&_.ui-rail-item]:inline-[2.25rem] max-wide:[&_.ui-rail-item]:block-[2.25rem]",
);

/** The bottom bar, at compact width only, above the phone's home indicator. */
const PHONE_BAR =
  "flex-none border-bs border-border pbe-[env(safe-area-inset-bottom)] shadow-[0_-6px_18px_rgb(40_30_10/0.06)] regular:hidden";

/**
 * The right toolbar: Conversations, then Activity in a workspace (`withActivity`; Home has no
 * workspace to show the activity of). Choosing a pane shows it in place of the open one; choosing
 * the one shown collapses the side to this bar. Usage is not built.
 */
export function ConversationsRail(props: { needsYou: number; withActivity?: boolean; panes?: readonly PluginPane[] }) {
  // Home has no right pane but the conversations, whatever `?rpane` says.
  const pane = () => (props.withActivity ? rightPaneParam() : null);
  const shown = (key: string | null) => !collapsed() && pane() === key;
  const items = createMemo((): RailEntry[] => {
    const need = props.needsYou;
    const out: RailEntry[] = [{
      key: "conversations",
      label: "Conversations",
      glyph: () => <BubbleIcon class="" />,
      badge: need > 0 ? String(need) : undefined,
      badgeTone: "danger",
      name: need > 0 ? railNeedsYouName(need) : "Conversations",
      detail: shown(null) ? SHOWN : "Click to show",
      pressed: shown(null),
      controls: "conversations-panel",
    }];
    if (!props.withActivity) return out;
    out.push({
      key: "activity",
      label: "Activity",
      glyph: () => <ActivityIcon class="" />,
      detail: shown("activity") ? SHOWN : "What the plugins reached · Papote",
      pressed: shown("activity"),
      controls: "pane-activity",
    });
    for (const entry of props.panes ?? []) {
      out.push({
        key: entry.key,
        label: entry.pane.title,
        icon: entry.pane.icon ?? "panel-right",
        name: `${entry.pane.title}, lent by ${entry.plugin.name}`,
        detail: shown(entry.key) ? SHOWN : `lent by ${entry.plugin.name}`,
        pressed: shown(entry.key),
        lent: true,
      });
    }
    return out;
  });
  const choose = (key: string) => {
    const target = key === "conversations" ? null : key;
    if (shown(target)) {
      if (target === null) setCollapsed(true);
      else collapseRight();
      return;
    }
    setCollapsed(false);
    navigate(withRightPane(target as RightPane | null));
  };
  /** Collapses the side to this bar, as choosing the shown pane does. */
  const collapseSide = () => {
    if (pane() === null) setCollapsed(true);
    else collapseRight();
  };
  /** An item's right-click menu: Show or Hide it (its click) | Collapse to the bar while another is shown. */
  const menu = (key: string) => {
    const item = items().find((i) => i.key === key);
    if (item === undefined) return null;
    const target = key === "conversations" ? null : key;
    return railEntries({ label: item.label, shown: shown(target), open: !collapsed() }, { toggle: () => { choose(key); }, collapse: collapseSide });
  };
  return <Rail class={PANE_BAR} side="end" label="Right panes" data-rail="right" items={items()} onSelect={choose} menu={menu} />;
}

/**
 * Collapses the right side to its bar; the next pane opened there is the conversations. The pane
 * shown (Activity, a plugin's) stays while it slides away: `?rpane` goes once it has, unless the
 * side was opened again meanwhile.
 */
export function collapseRight(): void {
  setCollapsed(true);
  afterPanelMotion(() => {
    if (collapsed() && rightPaneParam() !== null) navigate(withRightPane(null));
  });
}

/**
 * Compact width only (CSS): the page, the conversations, or (in a workspace, `withActivity`)
 * Activity, one at a time. The pane bar is hidden there, so its panes are here: none is lost.
 */
export function PhoneTabbar(props: { pageLabel: string; pageIcon: JSX.Element; sideLabel?: string; needsYou: number; withActivity?: boolean; panes?: readonly PluginPane[] }) {
  const pane = () => (props.withActivity ? rightPaneParam() : null);
  const side = (key: string | null) => phoneConvo() && pane() === key;
  const items = createMemo((): RailEntry[] => {
    const out: RailEntry[] = [
      { key: "page", label: props.pageLabel, glyph: () => props.pageIcon, pressed: !phoneConvo() },
      {
        key: "conversations",
        label: props.sideLabel ?? "Conversations",
        glyph: () => <BubbleIcon />,
        badge: props.needsYou > 0 ? String(props.needsYou) : undefined,
        badgeTone: "danger",
        pressed: side(null),
      },
    ];
    if (!props.withActivity) return out;
    out.push({ key: "activity", label: "Activity", glyph: () => <ActivityIcon />, pressed: side("activity") });
    for (const entry of props.panes ?? []) out.push({ key: entry.key, label: entry.pane.title, icon: entry.pane.icon ?? "panel-right", pressed: side(entry.key) });
    return out;
  });
  const choose = (key: string) => {
    if (key === "page") {
      setPhoneConvo(false);
      return;
    }
    const target = (key === "conversations" ? null : key) as RightPane | null;
    setCollapsed(false);
    setPhoneConvo(true);
    if (pane() !== target) navigate(withRightPane(target));
  };
  return <Rail class={PHONE_BAR} orientation="horizontal" label="Switch view" data-rail="phone" items={items()} onSelect={choose} />;
}
