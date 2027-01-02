// Panes plugins lend (`shell.pane`, wiki: Plugin manifest, "shell.pane"): a tab's left column, one
// pane at a time switched by the rail of icon buttons (`nav data-slot="shell.panes"`), the open one
// in the address as `?pane=<plugin>:<id>`; and the right bar's panes, shown in the conversations'
// place (`?rpane=<plugin>:<id>`). Each pane's view gets `{ pane, tab, route }` and may go elsewhere
// with `navigate { route }`. A badge on its rail button comes from its `badge.handler`.
// A pane head's menu holds the shell's Collapse and Close pane (paneMenu.ts), then the plugins'.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { Show, createEffect, createMemo, createSignal, mapArray, on, onCleanup, onMount, type Accessor } from "solid-js";
import { paneWidth, setPaneWidth } from "../../state/layout";
import { keptRead, keptStore } from "../../state/kept";
import { isRecord } from "../../api/patch";
import { toneOf } from "../../plugins/components";
import type { RouteInfo, Tone } from "@papote/plugin";
import { connection } from "../../state/client";
import { isBadgeChanged } from "../../plugins/badgeChanged";
import { folderEpoch } from "../../state/folderEpoch";
import { callPlugin, menuBlocks, workFacts, type PluginPane } from "../../state/plugins";
import { NO_PANE } from "../../plugins/contributions";
import { navigate, viewWorktree, withPane, withRightPane } from "../../state/router";
import { openShellMenu, type ShellMenuItem } from "../../state/shellMenu";
import { paneHeadItems } from "./paneMenu";
import { belowOf } from "./remoteCtx";
import { Button, IconButton, RAIL_BADGE_MAX, Rail, Splitter, type RailEntry } from "../lib";
import { tabt } from "../../state/tabStrings";
import { cx } from "../lib/native";
import { RIGHT_PANE } from "../frame/Layout";
import { Splitter as PanelSplitter } from "../frame/PanelChrome";
import { anchorToasts, toastsBeside } from "../frame/toastAnchor";
import { PluginFailed } from "./PluginTabPage";
import { RemoteView } from "./RemoteView";
import { goToRoute } from "./viewHelpers";
import { KeptHostScroll } from "./hostScroll";
import { SCROLL_AT_EDGE } from "./viewLook";
import { WandButton } from "./WandButton";
import { DOCK, DOCK_HEAD } from "../dock/look";

/**
 * Where a tab's pane and its page stop standing side by side and take turns (state/paneTurn.ts): a
 * page under 40rem (its own width, container `page`) holds no rail (3rem), pane (16.5rem) and
 * page's least room (20rem) side by side. Not the `compact` class (48rem): with the conversations
 * panel open, a 1280 px window leaves the page about 46rem, where both still fit. Stacked, the pane
 * left its page a strip of the diff (QA): each now fills the work area in its turn. Written out in
 * each class below, as Tailwind reads class names whole; WorkArea.tsx too.
 */
export const PANE_TURNS_BELOW = "40rem";

/**
 * Narrow (PANE_TURNS_BELOW), the pane or the page whose turn it is not: laid over the work area and
 * not drawn (`invisible`: out of the tab order and of what assistive software reads), still laid
 * out, so its scroll, its view and what was typed in it are there when its turn comes back or the
 * work area widens. Its parent (WorkArea.tsx) is `relative`.
 */
export const TURN_AWAY = "@max-[40rem]/page:invisible @max-[40rem]/page:absolute @max-[40rem]/page:inset-0";

/**
 * The rail of a tab's panes: a column beside the page; a row above it while the page is narrow
 * (PANE_TURNS_BELOW), without the pressed mark and tips, above the pane or the page, its buttons
 * bringing the pane's list back. `--toast-nav` tells the toasts so (toastAnchor.ts).
 */
const PANE_RAIL = cx(
  "inline-[3rem] flex-none @max-[40rem]/page:[--toast-nav:above]",
  "@max-[40rem]/page:inline-auto @max-[40rem]/page:flex-row @max-[40rem]/page:overflow-x-auto @max-[40rem]/page:border-e-0 @max-[40rem]/page:border-be",
  "@max-[40rem]/page:border-border @max-[40rem]/page:px-2 @max-[40rem]/page:py-1",
  "@max-[40rem]/page:[&_.ui-rail-item[aria-pressed=true]]:before:hidden @max-[40rem]/page:[&_.ui-rail-item_.ui-rail-tip]:hidden",
  "@max-[40rem]/page:[&_.ui-rail-sep]:mx-1 @max-[40rem]/page:[&_.ui-rail-sep]:my-0 @max-[40rem]/page:[&_.ui-rail-sep]:block-[1.4rem] @max-[40rem]/page:[&_.ui-rail-sep]:inline-px",
);

/**
 * The open pane of a tab, beside the rail, as wide as its splitter put it (`--tab-pane-w`, else
 * 16.5rem); while the page is narrow (PANE_TURNS_BELOW), the whole work area under the rail in its
 * turn (the page in its own: TURN_AWAY), its width kept for when the work area widens.
 */
const TAB_PANE = cx(
  // `relative z-[1]`: its splitter's grab strip, past its end edge, lies over the page's edge (Splitter.tsx).
  "@container/lpane relative z-[1] flex min-block-0 min-inline-0 inline-[var(--tab-pane-w,16.5rem)] flex-none flex-col bg-surface outline-none",
  "@max-[40rem]/page:inline-auto @max-[40rem]/page:flex-1",
);
/** The pane's narrowest, and the room the page keeps beside the rail and the pane, in rem. */
const PANE_MIN_REM = 12;
const PAGE_MIN_REM = 20;
const TAB_PANE_HEAD = cx(
  "flex min-block-[2.6rem] flex-none items-center gap-2 border-be border-border ps-3 pe-2",
  "[&_h2]:text-xs [&_h2]:font-bold [&_h2]:text-muted",
);
/**
 * A pane's body: its view fills it and draws its own padding. A view that holds a widget sized by
 * its container (`fills`: a list or tree, as Git's Changes) lays out as a plugin tab's does
 * (viewLook.ts's TAB_PAGE): each stack on the way to it grows, and the list takes the height left
 * down to the pane's bottom, scrolling itself, instead of stopping at its 24rem default. The box
 * that scrolls reaches the pane's edges through the view's padding (SCROLL_AT_EDGE), so its scroll
 * bar is on the pane's border. A list's box keeps its list's least height here (4.5rem at most), so
 * a pane too short scrolls rather than drawing the list's rows over the node after it (Git's Review
 * pane: its line of keys over the files); elsewhere the box may shrink, as a short panel needs.
 */
export const PANE_VIEW = cx(
  "min-block-0 p-0 [&>.remote-view]:min-block-0 [&>.remote-view]:flex-1 [&_.ui-list]:min-block-[auto]",
  "[&>.remote-view]:fills:flex [&>.remote-view]:fills:flex-col",
  "[&>.remote-view>.remote-root]:fills:flex [&>.remote-view>.remote-root]:fills:min-block-0 [&>.remote-view>.remote-root]:fills:flex-[1_1_0] [&>.remote-view>.remote-root]:fills:flex-col",
  "[&_.ui-stack]:fills:min-block-0 [&_.ui-stack]:fills:flex-[1_1_auto] [&_.ui-virtual-list]:[--list-min:4.5rem]",
  "[&_.ui-markdown]:px-[var(--pad-inline)]",
  SCROLL_AT_EDGE,
);

/**
 * A pane's badge, `{ text, tone }` from its handler; null while unknown, empty or failed. Asked when
 * its button appears, when its plugin's state changes, when the workspace's folder changes to
 * another (state/folderEpoch.ts), when the tab views another worktree (`folder`, the worktree's
 * slug, in the call; none for the main checkout) and on `badge.changed`, but not when the
 * plugin stops for being idle: a handler call restarts it (wiki: Plugin runtime, "The idle stop"),
 * so the last badge is kept until it runs again.
 */
function usePaneBadge(workspace: () => string, pane: () => PluginPane | undefined): Accessor<{ text: string; tone: Tone } | null> {
  const [badge, setBadge] = createSignal<{ text: string; tone: Tone } | null>(null);
  // Asked again only when the pane, its handler or its plugin's state changes, not on a new snapshot object.
  const handlerNow = createMemo(() => pane()?.pane.badge?.handler);
  const stateNow = createMemo(() => pane()?.plugin.state);
  const keyNow = createMemo(() => pane()?.key);
  // `badge.changed` from the plugin's backend: ask the handler again at once.
  const [again, askAgain] = createSignal(0);
  const stopListening = connection.onPluginEvent((event) => {
    const p = pane();
    if (p !== undefined && isBadgeChanged(event, workspace(), p.plugin.id, p.pane.id)) askAgain((n) => n + 1);
  });
  onCleanup(stopListening);
  // The workspace's folder changed to another: what the badge counted was about the old one.
  const folderNow = () => folderEpoch(workspace());
  // The worktree the tab views (`?wt`): the badge counts that folder, as the view's own calls name it.
  const worktreeNow = () => viewWorktree(workspace());
  createEffect(
    on(
      [keyNow, handlerNow, stateNow, again, folderNow, worktreeNow],
      ([key, handler, state, asked, folder, worktree], before) => {
        const p = pane();
        if (p === undefined || handler === undefined || state === "failed") {
          setBadge(null);
          return;
        }
        // Only the state moved, to the idle stop: asking now would wake the plugin again.
        if (state === "stopped-idle" && before !== undefined && key === before[0] && handler === before[1] && asked === before[3] && folder === before[4] && worktree === before[5]) return;
        // Another folder is viewed: the last count was about the other one.
        if (before !== undefined && worktree !== before[5]) setBadge(null);
        let live = true;
        onCleanup(() => { live = false; });
        callPlugin(workspace(), p.plugin.id, handler, worktree === null ? { pane: p.pane.id } : { pane: p.pane.id, folder: worktree }).then(
          (value) => {
            if (!live) return;
            const text = isRecord(value) && typeof value.text === "string" ? value.text.trim().slice(0, RAIL_BADGE_MAX) : "";
            setBadge(text === "" ? null : { text, tone: toneOf(isRecord(value) ? value.tone : null) });
          },
          () => { if (live) setBadge(null); },
        );
      },
    ),
  );
  return badge;
}

/**
 * The rail of a tab's panes (`nav data-slot="shell.panes"`): the tab owner's first, a line, then
 * those other plugins lend. Not drawn at all when the tab has none, so the page starts at the
 * window's edge (the mockups' rail always holds buttons; Files' own Explorer | Search is in its view).
 */
export function PaneRail(props: { workspace: string; owner: string; panes: PluginPane[]; open: string | null; onPick: (key: string) => void }) {
  // One badge per pane, asked while its pane stays: a new snapshot object asks nothing again.
  const keys = createMemo(() => props.panes.map((p) => p.key), [], { equals: (a, b) => a.length === b.length && a.every((k, i) => k === b[i]) });
  const badges = createMemo(
    mapArray(keys, (key) => {
      const entry = createMemo(() => props.panes.find((p) => p.key === key));
      return { key, badge: usePaneBadge(() => props.workspace, entry) };
    }),
  );
  const items = createMemo(() =>
    props.panes.map((entry, i): RailEntry => {
      const lent = entry.plugin.id !== props.owner;
      const from = lent ? `lent by ${entry.plugin.name}` : `${entry.plugin.name} plugin`;
      const badge = badges().find((b) => b.key === entry.key)?.badge();
      return {
        key: entry.key,
        label: entry.pane.title,
        icon: entry.pane.icon ?? "panel-left",
        detail: from,
        badge: badge?.text,
        badgeTone: badge?.tone,
        pressed: props.open === entry.key,
        lent,
        separated: i > 0 && lent && props.panes[i - 1]?.plugin.id === props.owner,
        name: badge ? `${entry.pane.title}: ${badge.text}, ${from}` : `${entry.pane.title}, ${from}`,
        controls: "tab-pane",
      };
    }),
  );
  return (
    <Show when={items().length > 0}>
      <Rail
        ref={toastsBeside}
        class={PANE_RAIL}
        side="start"
        label="Panes lent by the workspace's plugins"
        data-slot="shell.panes"
        items={items()}
        onSelect={(key) => { props.onPick(key); }}
      />
    </Show>
  );
}

/** Opens the `shell.menu` of a pane's title, at `pane:<plugin>:<id>/title`, the shell's items first. */
function openTitleMenu(workspace: string, entry: PluginPane, at: { x: number; y: number }, from: HTMLElement | null, shellItems: readonly ShellMenuItem[]): void {
  openShellMenu({ workspace, place: `pane:${entry.key}/title`, context: { pane: entry.key }, owner: entry.plugin.id, at, returnFocus: from, shellItems });
}

/** The shell's items of a tab's pane: Close pane, as a press on its open rail button. */
const TAB_PANE_ITEMS = () => paneHeadItems({ collapse: null, close: () => { navigate(withPane(NO_PANE)); } });

/**
 * A tab pane's way to its tab's page while they take turns (narrow, `/page`): a button named after
 * the page ("Show Git") where the lender's name stands when wide. Its page's "Back to {pane}"
 * brings the list back (WorkArea.tsx). Hidden when wide, rather than shown when narrow: a plain
 * `hidden` loses to the button's own `inline-flex`.
 */
const SHOW_PAGE = "@min-[40rem]/page:hidden";
const LENDER = "text-xs font-semibold text-plug";

/** The head of a pane: its title, who lends it, and its `⋯` menu when plugins lend its title items. */
function PaneHead(props: {
  workspace: string;
  snapshot: PluginsSnapshot | undefined;
  entry: PluginPane;
  shellItems: () => ShellMenuItem[];
  /** A tab's pane: its page's title, and what shows that page (narrow only). */
  page?: { title: string; show: () => void } | undefined;
}) {
  const hasMenu = () =>
    menuBlocks(props.snapshot, `pane:${props.entry.key}/title`, { pane: props.entry.key }, workFacts(props.snapshot).file, props.entry.plugin.id).length > 0;
  return (
    <>
      <h2>{props.entry.pane.title}</h2>
      <span class="flex-1" />
      {/* Who lends it, unless the pane is named after its plugin ("Mockups" twice). */}
      <Show when={props.entry.plugin.name !== props.entry.pane.title}>
        <span class={cx(LENDER, props.page !== undefined && "@max-[40rem]/page:hidden")} data-pane-lender>{props.entry.plugin.name}</span>
      </Show>
      <Show when={props.page}>
        {(page) => (
          <Button class={SHOW_PAGE} size="small" emphasis="low" icon="arrow-right" data-action="pane-show-page" aria-controls="work-area" onPress={() => { page().show(); }}>
            {tabt("pane.showPage", { tab: page().title })}
          </Button>
        )}
      </Show>
      <WandButton workspace={props.workspace} place={`pane:${props.entry.key}/title`} context={{ pane: props.entry.key }} owner={props.entry.plugin.id} />
      <Show when={hasMenu()}>
        <IconButton
          icon="ellipsis"
          label={`${props.entry.pane.title} actions`}
          aria-haspopup="menu"
          data-action="pane-menu"
          onPress={(e) => { openTitleMenu(props.workspace, props.entry, belowOf(e.currentTarget), e.currentTarget, props.shellItems()); }}
        />
      </Show>
    </>
  );
}

/**
 * A pane's view in its worker, or its plugin's failure with Reload. A pane may only `navigate` to a
 * route; `onNavigated` hears each one once followed (a tab's pane: whether it opened something in
 * the page, state/paneTurn.ts).
 */
function PaneBody(props: { workspace: string; entry: PluginPane; tab: string | null; route: RouteInfo; onNavigated?: () => void }) {
  return (
    <Show
      when={props.entry.plugin.state !== "failed"}
      fallback={<PluginFailed workspace={props.workspace} id={props.entry.plugin.id} name={props.entry.plugin.name} error={props.entry.plugin.error} />}
    >
      <RemoteView
        workspace={props.workspace}
        plugin={props.entry.plugin.id}
        pluginName={props.entry.plugin.name}
        path={props.entry.pane.view}
        viewId={props.entry.pane.id}
        slot="shell.pane"
        context={{ pane: props.entry.pane.id, tab: props.tab, route: props.route }}
        onNavigate={(m) => {
          goToRoute(m);
          props.onNavigated?.();
        }}
      />
    </Show>
  );
}

/** Whose scope a pane's kept scroll is in: its view's, as RemoteView names it. */
const paneOwner = (workspace: string, entry: PluginPane) => ({ workspace, plugin: entry.plugin.id, view: `shell.pane:${entry.pane.id}` });

/** Right-click on a pane's head opens its title menu. */
function onHeadMenu(workspace: string, entry: PluginPane, e: MouseEvent, shellItems: readonly ShellMenuItem[]): void {
  e.preventDefault();
  openTitleMenu(workspace, entry, { x: e.clientX, y: e.clientY }, e.currentTarget instanceof HTMLElement ? e.currentTarget : null, shellItems);
}

/**
 * The bar after a tab's pane: dragged, or moved by ← → (Shift: ten rem), Home and End, it resizes
 * the pane, kept per workspace and pane (`paneWidths` below); a click or Enter puts it back to its default width.
 * It stands last in the pane, just past its end edge (where a bar of its own between the two would
 * be), so it is inside the landmark it resizes (axe's region rule), as the panel's splitter is
 * (ui/frame/PanelChrome.tsx); it measures the row the pane sits in. Its narrow layout follows the
 * page's width (`/page`), not the pane's own container: there the pane and the page take turns, and
 * it is not drawn.
 */
function TabPaneSplitter(props: { pane: () => HTMLElement | undefined; id: string }) {
  const [room, setRoom] = createSignal(0);
  const rem = () => Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  onMount(() => {
    const row = props.pane()?.parentElement;
    if (!row) return;
    const measure = () => { setRoom(row.clientWidth); };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(row);
    onCleanup(() => { observer.disconnect(); });
  });
  const min = () => PANE_MIN_REM * rem();
  // The rail (3rem) and the page's least room stay beside the pane.
  const max = () => Math.max(min(), room() - (3 + PAGE_MIN_REM) * rem());
  const value = () => Math.min(max(), Math.max(min(), tabPaneWidth(props.id) ?? props.pane()?.offsetWidth ?? 16.5 * rem()));
  return (
    <Splitter
      class="absolute! inset-y-0 end-[-1px] @max-[40rem]/page:hidden"
      label="Resize the pane"
      title="Drag to resize · click for the default width"
      value={value()}
      min={min()}
      max={max()}
      step={rem()}
      grows="before"
      data-action="resize-tab-pane"
      onMove={(v) => { setTabPaneWidth(props.id, Math.round(v)); }}
      onActivate={() => { setTabPaneWidth(props.id, null); }}
    />
  );
}

/**
 * Each pane's own width in px, per workspace and pane (`<slug>/<plugin>:<pane>`): a pane never
 * resized takes the last width given to any (`papote.layout`'s, state/layout.ts), which a resize
 * sets too, so a new pane opens as wide as the last one was made.
 */
const paneWidths = keptStore<number | null>("host.paneWidth", null, keptRead.number(1, 100_000), { scope: "workspace", max: 200 });

function tabPaneWidth(id: string): number | null {
  return paneWidths.get(id) ?? paneWidth();
}

/** Sets a pane's width (kept once the drag rests), or puts it and the shared one back to the default. */
function setTabPaneWidth(id: string, width: number | null): void {
  if (width === null) paneWidths.forget(id);
  else paneWidths.set(id, width, { draft: true });
  setPaneWidth(width);
}

/**
 * The open pane of a tab's left column, and the splitter that sizes it. `away`: narrow, the page's
 * turn (TURN_AWAY); `onNavigated`: its view moved the address (WorkArea.tsx decides the turn).
 */
export function TabPane(props: {
  workspace: string;
  snapshot: PluginsSnapshot | undefined;
  entry: PluginPane;
  route: RouteInfo;
  away?: boolean;
  onNavigated?: () => void;
  /** The tab's page's title, and `onShowPage` what shows it: narrow, the head's "Show {page}". */
  page?: string | undefined;
  onShowPage?: () => void;
}) {
  const page = () => {
    const title = props.page;
    const show = props.onShowPage;
    return title === undefined || show === undefined ? undefined : { title, show };
  };
  let section: HTMLElement | undefined;
  const widthId = () => `${props.workspace}/${props.entry.key}`;
  const width = () => {
    const w = tabPaneWidth(widthId());
    return w === null ? undefined : { "--tab-pane-w": `${String(w)}px` };
  };
  return (
    <section ref={section} class={cx(TAB_PANE, props.away === true && TURN_AWAY)} style={width()} id="tab-pane" tabindex="-1" data-turn-away={props.away === true ? "" : undefined} aria-label={props.entry.pane.title} data-pane={props.entry.key} data-plugin={props.entry.plugin.id}>
      <div class={TAB_PANE_HEAD} onContextMenu={(e) => { onHeadMenu(props.workspace, props.entry, e, TAB_PANE_ITEMS()); }}>
        <PaneHead workspace={props.workspace} snapshot={props.snapshot} entry={props.entry} shellItems={TAB_PANE_ITEMS} page={page()} />
      </div>
      {/* Its scroll kept per pane and tab, in the pane view's scope (hostScroll.tsx). */}
      <KeptHostScroll owner={paneOwner(props.workspace, props.entry)} name={() => `host.pane:${props.route.tab ?? ""}`}>
        {(scroll) => (
          <div ref={scroll} class={cx("flex flex-1 flex-col gap-px overflow-x-hidden overflow-y-auto text-sm", PANE_VIEW)}>
            <PaneBody workspace={props.workspace} entry={props.entry} tab={props.route.tab} route={props.route} onNavigated={() => props.onNavigated?.()} />
          </div>
        )}
      </KeptHostScroll>
      <TabPaneSplitter pane={() => section} id={widthId()} />
    </section>
  );
}

/** A right-bar pane, in the conversations' place (ui/frame/Layout.tsx hides them while it shows). */
export function RightPane(props: { workspace: string; snapshot: PluginsSnapshot | undefined; entry: PluginPane; route: RouteInfo; onCollapse: () => void }) {
  /** Collapse to the bar (its button), Close pane: the conversations take its place again. */
  const items = () => paneHeadItems({ collapse: () => { props.onCollapse(); }, close: () => { navigate(withRightPane(null)); } });
  return (
    <aside class={cx(DOCK, RIGHT_PANE)} aria-label={props.entry.pane.title} data-pane={props.entry.key} data-plugin={props.entry.plugin.id}>
      <PanelSplitter />
      <div class={DOCK_HEAD} ref={anchorToasts} onContextMenu={(e) => { onHeadMenu(props.workspace, props.entry, e, items()); }}>
        <PaneHead workspace={props.workspace} snapshot={props.snapshot} entry={props.entry} shellItems={items} />
        <IconButton
          icon="arrow-right-to-line"
          label="Collapse to the bar"
          class="max-regular:hidden"
          data-action="collapse-pane"
          onPress={() => { props.onCollapse(); }}
        />
      </div>
      <KeptHostScroll owner={paneOwner(props.workspace, props.entry)} name={() => "host.pane"}>
        {(scroll) => (
          <div ref={scroll} class={cx("flex flex-1 flex-col gap-2 overflow-y-auto", PANE_VIEW)}>
            <PaneBody workspace={props.workspace} entry={props.entry} tab={null} route={props.route} />
          </div>
        )}
      </KeptHostScroll>
    </aside>
  );
}
