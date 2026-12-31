// The tabs rail (wiki: App shell and workspace, the tabs; the mockups "A Side rail"): the
// workspace's tabs down the window's start edge, beside the page, from regular width (under it they
// stay in the top bar, HeaderTabs.tsx). One per plugin tab whose `when` holds, in the person's
// order, less those they hid; the order, Hide, the moves and the menu are tabsModel.ts's, shared
// with the strip. Each tab leads back to where it was left; the open one is a filled row. It
// stands on the workspace's Settings pages too, where no tab is open (nothing filled).
//
// Its form follows the window and the person (railForm.ts): icon beside label, 176 px, from about
// 1440 px; icon over label, 72 px, under it; icons alone, 48 px, once collapsed, each tab then
// showing its name in a tooltip on hover and on keyboard focus (railTip.tsx) and keeping it as its
// accessible name. The foot starts with a Marketplace link (the plugins' Marketplace, a line of
// its own, always shown, its name in the tooltip too while icons alone), then All tabs. The
// collapse button, beside or under All tabs, says "Collapse sidebar" or "Expand sidebar" with
// `aria-expanded`; the choice is kept across reloads (state/layout.ts) and is the palette's
// "Collapse or expand the tabs sidebar" too.
//
// The list scrolls when the tabs are more than its height (tabStrip.ts, `axis: "y"`): the open tab
// kept in view, the edges fading where more tabs are, and All tabs, pinned at the foot, counting
// the tabs out of view. A tab moves by a vertical drag (a line shows where it lands), by the
// keymap's Move up / Move down (Alt+Shift+↑/↓; Alt+Shift+←/→ too) or by its menu; the list is one
// Tab stop whose ↑ ↓ Home End move the focus.

import { For, Show, createMemo, createUniqueId } from "solid-js";
import { setTabsCollapsed, tabsCollapsed } from "../../state/layout";
import { lentLabel } from "../../plugins/viewLabel";
import { conversationParam, followLink, marketplaceHref, viewWorktree } from "../../state/router";
import { tabPlaceHref } from "../../state/tabPlaces";
import { TAB_STRIP_SCOPE } from "../../state/tabStripKeys";
import { tabt } from "../../state/tabStrings";
import { toastsBeside } from "./toastAnchor";
import { IconButton } from "../lib";
import { LucideIcon } from "../lib/Icon";
import { menuTriggers } from "../lib/contextMenu";
import { cx } from "../lib/native";
import { AllTabs } from "./AllTabs";
import { createRailNarrow, railForm } from "./railForm";
import { createRailTip } from "./railTip";
import { createStripView } from "./tabStrip";
import { createTabsModel, segments } from "./tabsModel";
import { RAIL, RAIL_FOOT, RAIL_ICON, RAIL_LABEL, RAIL_LIST, RAIL_MARKET, RAIL_MARKET_LABEL, RAIL_ROW, RAIL_SEP, RAIL_TOGGLE, RAIL_XP } from "./tabsRailLook";

export function TabsRail(props: { slug: string }) {
  let list: HTMLDivElement | undefined;
  let allButton: HTMLElement | undefined;
  const model = createTabsModel({ slug: () => props.slug, axis: "y", list: () => list, allButton: () => allButton });
  const view = createStripView(model.current, () => segments(model.shown()), "y");
  const awayCurrent = createMemo(() => (view.away() ? model.shown().find((t) => t.segment === model.current()) ?? null : null));
  const narrow = createRailNarrow();
  const form = () => railForm(tabsCollapsed(), narrow());
  const iconsOnly = () => form() === "icons";
  const tip = createRailTip();
  const listId = createUniqueId();
  const toggleLabel = () => (tabsCollapsed() ? tabt("rail.expand") : tabt("rail.collapse"));
  const marketHref = () => marketplaceHref(props.slug);

  return (
    <nav
      ref={toastsBeside}
      class={RAIL}
      aria-label={tabt("strip.label")}
      data-slot="shell.tab"
      data-part="tabs-rail"
      data-form={form()}
      onKeyDown={(e) => { if (e.key === "Escape") tip.hide(); }}
    >
      <div
        ref={(el) => { list = el; view.ref(el); }}
        id={listId}
        class={RAIL_LIST}
        data-part="tab-list"
        data-key-scope={TAB_STRIP_SCOPE}
        data-more={view.more() ?? undefined}
        {...model.drag.handlers}
        onFocusIn={view.handlers.onFocusIn}
        onFocusOut={view.handlers.onFocusOut}
        onKeyDown={view.handlers.onKeyDown}
        // A tab's tooltip stays beside its tab as the list moves.
        onScroll={() => { view.handlers.onScroll(); tip.moved(); }}
      >
        <For each={model.shown()}>
          {(t) => {
            // Switching tabs keeps the open conversation, and goes back to where the tab was left.
            const href = () => tabPlaceHref(props.slug, t.segment, conversationParam(), viewWorktree(props.slug));
            const name = () => lentLabel(t.tab.title, t.plugin, t.plugin.id);
            return (
              <a
                class={RAIL_ROW}
                href={href()}
                draggable={false}
                tabindex={view.tabStop() === t.segment ? 0 : -1}
                aria-current={model.current() === t.segment ? "page" : undefined}
                data-key={t.segment}
                data-tab={t.segment}
                data-plugin={t.plugin.id}
                // The tooltip says the name while the label is not shown; the title, once it may be cut.
                title={iconsOnly() ? undefined : name()}
                onClick={(e) => {
                  if (model.drag.takeClick()) e.preventDefault();
                  else followLink(e, href());
                }}
                {...menuTriggers<HTMLAnchorElement>((at, from) => model.openMenu(t, at, from))}
                {...tip.handlers(t.segment, () => t.tab.title, iconsOnly)}
              >
                <span class={RAIL_ICON}><LucideIcon name={t.tab.icon} /></span>
                <span class={RAIL_LABEL}>{t.tab.title}</span>
                {/* Its manifest says `experimental`: a small flask, named for screen readers. */}
                <Show when={t.plugin.experimental === true}>
                  <span class={RAIL_XP} data-experimental="" title={tabt("experimental")} role="img" aria-label={tabt("experimental")}>
                    <LucideIcon name="flask-conical" />
                  </span>
                </Show>
              </a>
            );
          }}
        </For>
      </div>
      <span class={RAIL_SEP} aria-hidden="true" />
      <div class={RAIL_FOOT} data-part="rail-foot">
        {/* A link, as the tabs are: a middle click opens it apart, its address can be copied. */}
        <a
          class={cx(RAIL_ROW, RAIL_MARKET)}
          href={marketHref()}
          data-action="open-marketplace"
          title={iconsOnly() ? undefined : tabt("rail.marketplace")}
          onClick={(e) => { followLink(e, marketHref()); }}
          {...tip.handlers("marketplace", () => tabt("rail.marketplace"), iconsOnly)}
        >
          <span class={RAIL_ICON}><LucideIcon name="store" /></span>
          <span class={cx(RAIL_LABEL, RAIL_MARKET_LABEL)}>{tabt("rail.marketplace")}</span>
        </a>
        {/* Without any tab there is nothing to list, unless the plugins could not be read: it says why. */}
        <Show when={model.all().length > 0 || model.plugins().status === "error"}>
          <AllTabs
            look="rail"
            slug={props.slug}
            tabs={model.all()}
            hidden={model.hidden()}
            current={model.current()}
            hiddenCurrent={model.hiddenCurrent()}
            awayCurrent={awayCurrent()}
            outOfView={view.outOfView()}
            defaultOrder={model.defaultOrder()}
            status={model.plugins().status}
            error={model.plugins().error}
            anchorRef={(el) => { allButton = el; }}
            onHide={model.hide}
            onMove={model.move}
            onReset={model.reset}
            tip={(label) => tip.handlers("all-tabs", label, iconsOnly)}
          />
        </Show>
        {/* Its tooltip is the rail's (on keyboard focus too), not the browser's title. */}
        <IconButton
          class={RAIL_TOGGLE}
          icon={tabsCollapsed() ? "panel-left-open" : "panel-left-close"}
          label={toggleLabel()}
          title=""
          aria-expanded={!tabsCollapsed()}
          aria-controls={listId}
          data-action="toggle-tabs-rail"
          onPress={() => { tip.hide(); setTabsCollapsed(!tabsCollapsed()); }}
          {...tip.handlers("toggle", toggleLabel)}
        />
      </div>
      {tip.view()}
    </nav>
  );
}
