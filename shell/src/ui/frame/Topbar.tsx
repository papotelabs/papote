// The top bar (the mockups "A Side rail"). From regular width, 48px high in three columns: at the
// start the context, the logo mark (Home; the wordmark is on Home itself) in a box as wide as the
// tabs rail under it (TabsRail.tsx, railForm.ts), a dev build's pill, Back and Forward
// (HistoryNav.tsx), then the breadcrumb: the workspace switcher, and the items plugins lend the
// workspace (`shell.status` with `area: "workspace"`, the Git branch and checkout chips) drawn as its
// next parts, each cut before it reaches the search (on a Settings page, from 110rem where it fits,
// a "Settings" pill after them; the violet gear says it at every width); the search field centred
// on the window while the start fits in its half, else after it, narrowing to its icon before a
// name is cut (SearchField.tsx: it opens the palette and shows its key); at the end the items plugins lend the header (`shell.status` with `area: "header"`, the
// Screenshot plugin's camera), the robot (Agents.tsx: the conversations that need the person and
// those working), the bell (Bell.tsx) and the Settings gear, at an even pitch. The workspace's tabs
// are not in the bar there: they stand in the tabs rail beside the page.
//
// Under regular width the bar is as before the rail: one row that wraps, Search an icon among the
// tools, the tabs on a row of their own last (HeaderTabs.tsx; on a Settings page too, none marked
// open there, the violet gear saying where the person is); under 44rem a second row for Back and Forward, a dev build's pill, the
// workspace items and the header items (topbarLook.ts's BAR). Power plugins' views placed at
// `header.start` and `header.end` (InjectPlace) come first and last. The nodes are in the page in
// the order each width draws them (barLayout.ts), so Tab follows what is seen.

import type { Workspace } from "@bindings/Workspace";
import { For, Show, createMemo, createSignal } from "solid-js";
import { workspaces } from "../../state/client";
import { setSwitcherOpen, switcherOpen, tabsCollapsed } from "../../state/layout";
import { pluginTabs, statusItems, tabAt, usePlugins, workFacts } from "../../state/plugins";
import { PaletteOpener } from "../keys/PaletteOpener";
import { InjectPlace } from "../plugins/InjectPlace";
import { PluginStatusItems } from "../plugins/StatusItems";
import { currentSearch, followLink, navigate, pluginSettingsHref, route, settingsHref, workspaceHref } from "../../state/router";
import { keepConversation } from "../../state/links";
import { workspaceReturnHref } from "../../state/placeMemory";
import { DEFAULT_PAGE } from "../../state/settingsCategories";
import { updatesOn } from "../../state/experimental";
import { updates } from "../../state/updateClient";
import { gearUpdate } from "../../state/updates";
import { WorkspaceAvatar } from "../brand/Avatar";
import { Loader } from "../brand/Loader";
import { Logo } from "../brand/Logo";
import { GearIcon, HomeIcon } from "../icons";
import { Button, Glyph, Popover } from "../lib";
import { cx } from "../lib/native";
import { menuTriggers } from "../lib/contextMenu";
import { createWorkspaceMenu } from "../workspace/WorkspaceMenu";
import { NewWorkspaceDialog } from "../workspace/NewWorkspaceDialog";
import { closeNewWorkspace, newWorkspaceOpen, openNewWorkspace } from "../../state/newWorkspaceFlowDraft";
import { pathEnds } from "../../state/workspaceMenu";
import { wt } from "../../state/workspaceStrings";
import { Agents } from "./Agents";
import { createBarLayout } from "./barLayout";
import { createEndWidth } from "./barEndWidth";
import { Bell } from "./Bell";
import { DevPill } from "./DevPill";
import { HeaderTabs } from "./HeaderTabs";
import { HistoryNav } from "./HistoryNav";
import { SignOutButton } from "./SignOutButton";
import { toastsBelow } from "./toastAnchor";
import { BAR, BAR_BREAK, BAR_END, BAR_MIDDLE, BAR_ROOM, BAR_RULE, BAR_START, BRAND, HEADER_ITEMS, SWITCHER_BOX, TB_ICON, TOUCH, WORKSPACE_ITEMS } from "./topbarLook";
import { createRailNarrow, railForm } from "./railForm";
import { SearchField } from "../keys/SearchField";
import { POP_ITEM, POP_ITEM_TEXT, POP_SEP } from "../dock/look";
import { NMAIN, NMETA } from "../look";
import { SICO_STROKE } from "../lib/look";

const LOGO = cx("inline-flex items-center rounded-sm px-[0.3rem] py-[0.125rem] text-inherit no-underline", TOUCH);
/**
 * On a Settings page, "Settings" after the breadcrumb, from 110rem (1760px; under it the bar has no
 * room for it beside the breadcrumb, and the violet gear says it, as at compact width). Still short
 * of room, its word is cut, down to the gear.
 */
const HERE = cx(
  "inline-flex min-inline-[2.4rem] shrink cursor-default items-center gap-2 rounded-pill border border-border bg-surface px-[0.7rem] py-[0.125rem] text-sm font-semibold",
  "ms-3 max-[110rem]:hidden",
);
/**
 * The gear, at the end on every page; on a Settings page its icon is in Papote's violet, with no box
 * (a box there read as a hover that stayed), as the robot's and the bell's while open. Below regular width its auto
 * margin pushes it to the row's end; from regular width BAR_END's `justify-end` does, keeping the
 * header items, the robot and the bell beside it (an auto margin there would take the end's free
 * room and leave them by the search). From regular width its end
 * margin puts its centre on the right pane bar's icon column: that bar is Layout.tsx's last grid
 * column (3rem, 3.25rem from wide) with a 1px start border and its icons centred, against the
 * top bar's 0.5rem end padding plus half this 2.25rem gear (TB_ICON).
 */
const GEAR = cx(
  "relative max-regular:ms-auto regular:me-[calc((3rem-1px)/2-1.125rem-var(--space-2))] wide:me-[calc((3.25rem-1px)/2-1.125rem-var(--space-2))] inline-grid flex-none place-items-center rounded-sm border border-transparent text-[1rem] text-inherit no-underline",
  "hover:bg-surface-2 aria-[current=page]:text-[var(--core)]",
  "[&_.sico]:block-[1.15rem] [&_.sico]:inline-[1.15rem] max-regular:block-[44px] max-regular:inline-[44px]",
  TB_ICON,
);
/** The gear's dot while an update of Papote can be downloaded or installed. */
const UPDATE_DOT = "absolute inset-bs-[4px] end-[4px] block-[8px] inline-[8px] rounded-[50%] border-2 border-surface bg-accent";
/**
 * The switcher's button: the compact button, less tall (the bar's 32px from regular width), its name at the tabs' size.
 * From regular width a grid of auto columns, the name's at least 4ch (6ch from wide width, four
 * characters and the ellipsis), or the name's own length when shorter (`--name-ch`, so a short
 * name leaves no empty room before the ▾): its narrowest is then the icon, those characters and
 * the ▾ (a flex row's narrowest counts the whole name), and it never shrinks below that, so
 * nothing of it is drawn over the items after it. topbarLook.ts's BAR_ROOM keeps that room.
 */
const SWITCH_BUTTON = cx(
  "min-inline-0 py-[0.125rem]! regular:block-[2rem] text-sm! font-semibold max-[44rem]:gap-1! max-[44rem]:px-[0.4rem]!",
  "regular:min-inline-auto regular:inline-grid regular:grid-flow-col regular:grid-cols-[auto_minmax(min(4ch,var(--name-ch,4ch)),auto)]",
  "wide:grid-cols-[auto_minmax(min(6ch,var(--name-ch,6ch)),auto)]",
);
/**
 * Its name, cut with an ellipsis; it keeps four characters at 1280px (the breadcrumb's other parts
 * give way first, and the search leaves the room), about three under wide width and under 44rem,
 * the bar's tools on row 1 leaving that much.
 */
const SWITCH_NAME = cx(
  // At most 24 characters from regular width: a longer name is cut rather than take the search's room.
  "min-inline-0 truncate regular:min-inline-[min(4ch,var(--name-ch,4ch))] wide:min-inline-[min(6ch,var(--name-ch,6ch))] regular:max-inline-[24ch]",
  "max-[44rem]:min-inline-[min(4ch,var(--name-ch,4ch))]",
);
/** The ▾ beside it, which alone opens the workspace list. */
const SWITCH_ARROW = "py-[0.125rem]! px-[0.35rem]! regular:block-[2rem] text-sm!";
/** The switcher's popover, under the chip; at compact width the bar's width. */
const SWITCHER = "flex inline-[min(24rem,calc(100vw_-_1rem))] flex-col gap-[2px] border-border";
/** The workspace list's rows, on the library's popover (its frame, padding and place). */
const OPTION = cx(
  "flex inline-full items-center gap-3 rounded-sm border border-transparent bg-transparent p-2 text-start text-sm text-inherit no-underline",
  "hover:bg-surface-2 aria-[current=true]:border-accent-line aria-[current=true]:bg-accent-soft",
  TOUCH,
);
/** Home, first in the switcher's list and apart from the workspaces: marked while Home is the page shown. */
const HOME_ITEM = cx(POP_ITEM, "aria-[current=page]:border-accent-line aria-[current=page]:bg-accent-soft");
/** New workspace, last in the list: the library's quiet button, laid out as the list's rows (POP_ITEM). */
const NEW_ITEM = "inline-full justify-start px-[0.5rem]! py-[0.35rem]! text-start font-normal!";

export function Topbar(props: { workspace: Workspace | null; settings: boolean }) {
  // While an update of Papote can be downloaded or installed, the gear has a dot and leads to General.
  // None while Updates is off (Settings › Experimental).
  const update = createMemo(() => (updatesOn() ? gearUpdate(updates.state.status?.state, updates.state.laterVersion) : null));
  // On a plugin's tab the gear opens that plugin's own settings page (row 118 of MVP scope).
  const plugins = usePlugins(() => props.workspace?.slug ?? null);
  const tabPlugin = createMemo(() => {
    const r = route();
    if (props.settings || r.name !== "workspace" || r.slug !== props.workspace?.slug) return null;
    return tabAt(pluginTabs(plugins().data, null), r.tab)?.plugin.id ?? null;
  });
  // The open conversation stays open, on the Settings page the gear already shows too.
  const gearHref = () => {
    const ws = props.workspace?.slug ?? null;
    const plugin = tabPlugin();
    let href: string;
    if (update()) href = settingsHref("papote/updates", ws);
    else href = plugin !== null ? pluginSettingsHref(plugin, ws) : settingsHref(DEFAULT_PAGE, ws);
    return ws === null ? href : keepConversation(href, currentSearch());
  };
  const gearLabel = () => {
    const n = update();
    if (!n) return null;
    const next = n.ready ? "install" : "download";
    return `Papote ${n.version} is ready to ${next}`;
  };
  const gearTitle = () => {
    const base = props.settings ? "Settings: you are here" : "Settings";
    const label = gearLabel();
    return label ? `${base} · ${label}` : base;
  };
  // Made once and moved between the spots below as the width changes; the plugins' views (their
  // items, InjectPlace) stay put, for a frame moved in the page loads again.
  const history = <HistoryNav />;
  // The dev build's pill: after the logo; under 44rem on the second row, after Back and Forward,
  // so the first row's room goes to the workspace's name (about 40px: "Ho…" became "Home").
  const dev = <DevPill />;
  // Under regular width, the workspace's tabs on a row of their own, on a Settings page too.
  const tabs = (
    <span class="contents" data-part="bar-tabs">
      <Show when={props.workspace?.slug}>{(slug) => <HeaderTabs slug={slug()} />}</Show>
    </span>
  );
  const here = (
    <Show when={props.settings}>
      <span class={HERE} data-part="bar-here"><GearIcon class={cx(SICO_STROKE, "inline-[1rem] block-[1rem] flex-none")} /><span class="min-inline-0 truncate">Settings</span></span>
    </Show>
  );
  const endWidth = createEndWidth();
  const layout = createBarLayout();
  const narrow = () => layout() === "narrow";
  const regular = () => layout() === "regular";
  // The brand box is as wide as the tabs rail's form.
  const railNarrow = createRailNarrow();
  const form = () => railForm(tabsCollapsed(), railNarrow());
  const signOut = <span class="contents"><SignOutButton /></span>;
  const tools = (
    <span class="contents" data-part="bar-tools">
      {/* From regular width Search is the field in the middle of the bar. */}
      <span class="contents">{regular() ? null : <PaletteOpener />}</span>
      <Agents workspace={props.workspace?.slug ?? null} />
      <Bell workspace={props.workspace?.slug ?? null} />
      <span class="contents">{narrow() ? null : signOut}</span>
      <a
        class={GEAR}
        href={gearHref()}
        aria-label={gearLabel() ? `Settings: ${gearLabel()}` : "Settings"}
        title={gearTitle()}
        aria-current={props.settings ? "page" : undefined}
        data-action="open-settings"
        onClick={(e) => { followLink(e, gearHref()); }}
      >
        <GearIcon />
        <Show when={update()}><span class={UPDATE_DOT} aria-hidden="true" data-part="update-dot" /></Show>
      </a>
    </span>
  );
  // In the order they are seen, so in the order the keyboard reaches them: regular, the context
  // (logo, dev pill, Back and Forward, the breadcrumb), Search, then the utilities; compact, one
  // row with the tabs last on a row of their own; narrow, the first row ending with Search…the gear,
  // the second holding Back and Forward, the plugins' items, Sign out and `header.end`, then the tabs' row.
  return (
    <header class={cx(BAR, BAR_ROOM)} style={endWidth.style()} data-topbar="" data-form={form()} ref={toastsBelow}>
      <span class={BAR_START} data-part="bar-start">
        <InjectPlace place="header.start" />
        <span class={BRAND} data-part="bar-brand">
          <a class={LOGO} href="/" onClick={(e) => { followLink(e, "/"); }}>
            <Logo size={24} />
            <span class="sr-only">Papote, Home</span>
          </a>
          <span class="contents">{narrow() ? null : dev}</span>
        </span>
        <span class="contents">{narrow() ? null : history}</span>
        <span class={BAR_RULE} aria-hidden="true" />
        <WorkspaceSwitcher current={props.workspace} />
        <span class="contents">{narrow() ? tools : null}</span>
        <span class={BAR_BREAK} aria-hidden="true" data-part="bar-break" />
        <span class="contents">{narrow() ? history : null}</span>
        <span class="contents">{narrow() ? dev : null}</span>
        <Show when={props.workspace?.slug}>{(slug) => <WorkspaceItems slug={slug()} />}</Show>
        <span class="contents">{regular() ? here : null}</span>
      </span>
      <span class="contents">{regular() ? <span class={BAR_MIDDLE}><SearchField /></span> : null}</span>
      <span class={BAR_END} data-part="bar-end" ref={endWidth.ref}>
        <Show when={props.workspace?.slug}>{(slug) => <HeaderItems slug={slug()} />}</Show>
        <span class="contents">{narrow() ? signOut : null}</span>
        <span class="contents">{narrow() ? null : tools}</span>
        <InjectPlace place="header.end" />
      </span>
      <span class="contents">{regular() ? null : tabs}</span>
    </header>
  );
}

/**
 * The items plugins lend the workspace (`area: "workspace"`, the Git branch chip), right after
 * the workspace switcher and close to it, as a pair; on every page of the workspace. A popover
 * a view opens from one is drawn by the library on the overlay layer, so the bar does not clip it.
 */
function WorkspaceItems(props: { slug: string }) {
  const plugins = usePlugins(() => props.slug);
  // No item: no box either, or its gap would widen the bar.
  const any = () => statusItems(plugins().data, "workspace", workFacts(plugins().data)).length > 0;
  return (
    <Show when={any()}>
      <span class={WORKSPACE_ITEMS} data-slot="shell.status" data-area="workspace">
        <PluginStatusItems workspace={props.slug} snapshot={plugins().data} place="workspace" />
      </span>
    </Show>
  );
}

/**
 * The items plugins lend the header, after the tabs, on every page of the workspace (Settings
 * too): a running view hears its plugin's notices, such as the camera's `capture`.
 */
function HeaderItems(props: { slug: string }) {
  const plugins = usePlugins(() => props.slug);
  return (
    <span class={HEADER_ITEMS} data-slot="shell.status" data-area="header">
      <PluginStatusItems workspace={props.slug} snapshot={plugins().data} place="header" />
    </span>
  );
}

/**
 * It opens a workspace, from a Settings page too (the workspace menu's Settings item leads to a
 * workspace's settings). Its button, when it shows a workspace, and each row of its list have the
 * workspace menu (ui/workspace/WorkspaceMenu.tsx). The list is the library's popover, on the
 * overlay stack: the menu opened over it, and a dialog that menu opens, take Escape and presses
 * first, and the list stays open meanwhile; focus moves into it and back to the button. In it:
 * Home first, apart; the workspaces, each with its folder; then New workspace, which closes the
 * list and opens the dialog Home has, from any page.
 */
export function WorkspaceSwitcher(props: { current: Workspace | null }) {
  const open = switcherOpen;
  const setOpen = setSwitcherOpen;
  const [button, setButton] = createSignal<HTMLButtonElement>();
  const close = () => setOpen(false);
  // A row deleted from the list gives focus to the button.
  const menu = createWorkspaceMenu({ id: "ws-switcher-menu", fallback: button, onLeave: close });
  /** New workspace's dialog: opened once the list has closed, so focus comes back to the list's button. */
  const adding = () => newWorkspaceOpen("topbar");
  const setAdding = (on: boolean) => { if (on) openNewWorkspace("topbar"); else closeNewWorkspace(); };
  const onHome = () => route().name === "home" || route().name === "conversations";

  const label = () => props.current?.name ?? wt("switcher.home");
  /** The name's length as the switcher's floor reads it (SWITCH_NAME): a short name keeps no empty room. */
  const nameCh = createMemo(() => `${String(Array.from(new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(label())).length)}ch`);
  /** The button's workspace menu, while it shows a workspace (on Home it has none). */
  const openButtonMenu = (at: { x: number; y: number }, from: HTMLElement): boolean => {
    const slug = props.current?.slug;
    if (slug === undefined) return false;
    menu.open(slug, at, from);
    return true;
  };
  // With a workspace, its name leads to it and the ▾ beside it opens the list; on Home the one
  // button opens the list, having nowhere else to lead.
  const [arrow, setArrow] = createSignal<HTMLButtonElement>();
  const anchor = () => (props.current ? arrow() : button());
  const onName = () => {
    const slug = props.current?.slug;
    if (slug === undefined) setOpen(!open());
    else { close(); navigate(workspaceHref(slug)); }
  };
  return (
    <>
      {/* A low-emphasis button: no outline at rest, a fill on hover; keyboard focus shows the
          global focus-visible ring (styles/base.css). The compact size keeps the bar about 40px. */}
      <span class={SWITCHER_BOX} style={{ "--name-ch": nameCh() }}>
        <Button
          ref={setButton}
          emphasis="low"
          class={SWITCH_BUTTON}
          id="workspace-switcher"
          aria-controls={props.current ? undefined : "ws-pop"}
          aria-describedby="workspace-switcher-hint"
          onPress={onName}
          {...menuTriggers<HTMLButtonElement>(openButtonMenu)}
        >
          <Show when={props.current} fallback={<HomeIcon />}>
            {(ws) => <WorkspaceAvatar slug={ws().slug} avatar={ws().avatar} size={20} />}
          </Show>
          <span class={SWITCH_NAME}>{label()}</span>
          <Show when={!props.current}>
            <span class="text-[0.85em] text-muted" aria-hidden="true">▾</span>
          </Show>
        </Button>
        {/* Its name is the name it shows (axe's label-content-name-mismatch); what it does, a description. */}
        <span hidden id="workspace-switcher-hint">{props.current ? wt("switcher.openCurrent") : wt("switcher.openHome")}</span>
        <Show when={props.current}>
          <Button
            ref={setArrow}
            emphasis="low"
            class={SWITCH_ARROW}
            id="workspace-switcher-list"
            aria-controls="ws-pop"
            aria-label={wt("switcher.label")}
            onPress={() => setOpen(!open())}
          >
            <span class="text-[0.85em] text-muted" aria-hidden="true">▾</span>
          </Button>
        </Show>
      </span>
      {/* The popover sets its anchor's aria-haspopup and aria-expanded. */}
      <Popover open={open()} anchor={anchor()} placement="bottom-start" label={wt("switcher.label")} id="ws-pop" class={SWITCHER} onClose={close}>
        <a class={HOME_ITEM} href="/" aria-current={onHome() ? "page" : undefined} data-action="switcher-home" onClick={(e) => { close(); followLink(e, "/"); }}>
          <Glyph name="house" /> <span class={POP_ITEM_TEXT}>{wt("switcher.home")}</span>
        </a>
        <span class={POP_SEP} />
        {/* A label over the rows, not a heading: the popover sits outside the page's outline. */}
        <p class="m-0 mbe-2 text-xs text-muted">{wt("switcher.heading")}</p>
        <Show when={workspaces.status !== "loading"} fallback={<output class="text-xs text-muted flex items-center gap-1"><Loader size={16} decorative /> {wt("switcher.loading")}</output>}>
          <Show when={workspaces.status === "ready"} fallback={<p class="text-xs text-bad-text">{workspaces.error}</p>}>
            <For each={workspaces.list} fallback={<p class="text-xs text-muted">{wt("switcher.none")}</p>}>
              {(ws) => (
                <a
                  class={OPTION}
                  href={workspaceHref(ws.slug)}
                  aria-current={ws.slug === props.current?.slug ? "true" : undefined}
                  data-workspace={ws.slug}
                  onClick={(e) => { close(); followLink(e, workspaceReturnHref(ws.slug)); }}
                  {...menu.triggers(ws.slug)}
                >
                  <WorkspaceAvatar slug={ws.slug} avatar={ws.avatar} size={28} />
                  <span class={NMAIN}>
                    <b class="text-sm truncate" title={ws.name}>{ws.name}</b>{" "}
                    <Show when={ws.folder}>{(folder) => <FolderLine path={folder()} />}</Show>
                  </span>
                </a>
              )}
            </For>
          </Show>
        </Show>
        <span class={POP_SEP} />
        <Button emphasis="low" size="large" class={NEW_ITEM} aria-haspopup="dialog" data-action="switcher-new-workspace" onPress={() => { close(); setAdding(true); }}>
          <Glyph name="plus" /> <span class={POP_ITEM_TEXT}>{wt("new.button")}</span>
        </Button>
      </Popover>
      {menu.view}
      <NewWorkspaceDialog open={adding()} opener="topbar" onClose={() => { setAdding(false); }} />
    </>
  );
}

/** A workspace's folder on one line, cut in its middle when long (its start and its last name stay), whole in its `title`. */
function FolderLine(props: { path: string }) {
  const ends = () => pathEnds(props.path);
  return (
    <span class={cx(NMETA, "flex min-inline-0")} title={props.path} data-part="workspace-folder">
      <span class="truncate">{ends()[0]}</span>
      <span class="max-inline-[70%] flex-none truncate">{ends()[1]}</span>
    </span>
  );
}
