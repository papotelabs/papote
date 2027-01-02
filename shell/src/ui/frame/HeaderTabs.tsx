// The workspace's tabs in the top bar, at compact width only (wiki: App shell and workspace, the
// tabs); from regular width they stand in the tabs rail beside the page (TabsRail.tsx). One per
// plugin tab whose `when` holds, in the person's order, less those they hid, then the "All tabs"
// button; the order, Hide, the moves and the menu are tabsModel.ts's, shared with the rail. Each
// tab leads back to where it was left. A tab moves by a drag along the strip (a line shows where it
// lands), by the keymap's Move left / Move right of the `tab-strip` scope (Alt+Shift+←/→ by
// default, state/tabStripKeys.ts), or by its menu. The "All tabs" list (AllTabs.tsx) holds every
// tab, hidden ones too. The strip scrolls sideways (tabStrip.ts): the open tab is kept in view, its
// edges fade where more tabs are, a vertical wheel scrolls it, and it is one Tab stop whose ← →
// Home End move the focus. While the open tab is scrolled out of view, "All tabs" stands for it.
// It is drawn on the workspace's Settings pages too, where no tab is open.

import { For, Show, createMemo } from "solid-js";
import { lentLabel } from "../../plugins/viewLabel";
import { conversationParam, followLink, viewWorktree } from "../../state/router";
import { tabPlaceHref } from "../../state/tabPlaces";
import { TAB_STRIP_SCOPE } from "../../state/tabStripKeys";
import { tabt } from "../../state/tabStrings";
import { LucideIcon } from "../lib/Icon";
import { cx } from "../lib/native";
import { menuTriggers } from "../lib/contextMenu";
import { STRIP_FADE } from "../lib/stripScroll";
import { AllTabs } from "./AllTabs";
import { createStripView } from "./tabStrip";
import { createTabsModel, segments } from "./tabsModel";
import { TAB, TAB_ICON, TAB_LABEL, TAB_LABEL_SIZER, TAB_XP } from "./topbarLook";

/** The strip and its "All tabs" button: a row of its own under the others, the bar's full width (the mockup's `.htabs`). */
const NAV = cx(
  "-my-[0.375rem] flex min-inline-0 flex-auto items-stretch self-stretch",
  "max-regular:-mx-3 max-regular:mbs-1 max-regular:-mbe-1 max-regular:basis-full max-regular:border-bs max-regular:border-border max-regular:px-2",
);
/**
 * The tabs: scroll sideways; nothing shown while none is. An edge with more tabs beyond it
 * (`data-more`, tabStrip.ts) fades over 1.5rem, so a label cut there reads as "more this way".
 */
const STRIP = cx(
  "flex min-inline-0 items-stretch gap-[2px] overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
  STRIP_FADE,
);

export function HeaderTabs(props: { slug: string }) {
  let strip: HTMLDivElement | undefined;
  let allButton: HTMLElement | undefined;
  const model = createTabsModel({ slug: () => props.slug, axis: "x", list: () => strip, allButton: () => allButton });
  const view = createStripView(model.current, () => segments(model.shown()));
  /** The open tab when the person scrolled it out of the strip's view: the "All tabs" button stands for it too. */
  const awayCurrent = createMemo(() => (view.away() ? model.shown().find((t) => t.segment === model.current()) ?? null : null));

  return (
    <nav class={NAV} aria-label={tabt("strip.label")} data-slot="shell.tab">
      <div
        ref={(el) => { strip = el; view.ref(el); }}
        class={STRIP}
        data-part="tab-strip"
        data-key-scope={TAB_STRIP_SCOPE}
        data-more={view.more() ?? undefined}
        {...model.drag.handlers}
        {...view.handlers}
      >
        <For each={model.shown()}>
          {(t) => {
            // Switching tabs keeps the open conversation, and goes back to where the tab was left.
            const href = () => tabPlaceHref(props.slug, t.segment, conversationParam(), viewWorktree(props.slug));
            return (
              <a
                class={TAB}
                href={href()}
                draggable={false}
                tabindex={view.tabStop() === t.segment ? 0 : -1}
                aria-current={model.current() === t.segment ? "page" : undefined}
                data-key={t.segment}
                data-tab={t.segment}
                data-plugin={t.plugin.id}
                title={lentLabel(t.tab.title, t.plugin, t.plugin.id)}
                onClick={(e) => {
                  if (model.drag.takeClick()) e.preventDefault();
                  else followLink(e, href());
                }}
                {...menuTriggers<HTMLAnchorElement>((at, from) => model.openMenu(t, at, from))}
              >
                <span class={TAB_ICON}><LucideIcon name={t.tab.icon} /></span>
                <span class={TAB_LABEL}>
                  <span>{t.tab.title}</span>
                  <span class={TAB_LABEL_SIZER} aria-hidden="true">{t.tab.title}</span>
                </span>
                {/* Its manifest says `experimental`: a small flask, named for screen readers. */}
                <Show when={t.plugin.experimental === true}>
                  <span class={TAB_XP} data-experimental="" title={tabt("experimental")} role="img" aria-label={tabt("experimental")}>
                    <LucideIcon name="flask-conical" />
                  </span>
                </Show>
              </a>
            );
          }}
        </For>
      </div>
      {/* Without any tab there is nothing to list, unless the plugins could not be read: it says why. */}
      <Show when={model.all().length > 0 || model.plugins().status === "error"}>
        <AllTabs
          slug={props.slug}
          tabs={model.all()}
          hidden={model.hidden()}
          current={model.current()}
          hiddenCurrent={model.hiddenCurrent()}
          awayCurrent={awayCurrent()}
          defaultOrder={model.defaultOrder()}
          status={model.plugins().status}
          error={model.plugins().error}
          anchorRef={(el) => { allButton = el; }}
          onHide={model.hide}
          onMove={model.move}
          onReset={model.reset}
        />
      </Show>
    </nav>
  );
}
