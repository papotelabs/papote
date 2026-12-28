// The header tabs (wiki: App shell and workspace, the top bar): one per plugin tab whose `when`
// holds, in the person's order (state/tabOrder.ts), less those they hid, then the "All tabs"
// button. Each tab leads back to where it was left. A tab moves by a drag along the strip (a
// line shows where it lands), by the keymap's Move left / Move right of the `tab-strip` scope
// (Alt+Shift+←/→ by default, state/tabStripKeys.ts), or by its menu's Move left and Move right; its
// menu (right-click, the Menu key, Shift+F10) has Hide tab too, then the `shell.menu` items
// plugins lend its title (`tab:<id>/title`). The "All tabs" list (AllTabs.tsx) holds every tab,
// hidden ones too. The addresses keep pluginTabs' order: `/w/<ws>` is still its first tab.
// The strip scrolls sideways (tabStrip.ts): the open tab is kept in view, its edges fade where
// more tabs are, a vertical wheel scrolls it, and it is one Tab stop whose ← → Home End move the
// focus. While the open tab is scrolled out of view, the "All tabs" button stands for it.

import { For, Show, createMemo, onCleanup } from "solid-js";
import { keysOf, type KeyCommandDef } from "../../keys/keymap";
import { keyLabel, onMac } from "../../plugins/keys";
import { overrides } from "../../state/keymap";
import { TAB_LEFT_COMMAND, TAB_RIGHT_COMMAND } from "../../state/shellCommands";
import { TAB_STRIP_SCOPE, lendTabMove } from "../../state/tabStripKeys";
import { lentLabel } from "../../plugins/viewLabel";
import { pluginTabs, tabAt, usePlugins, useWorkFacts, type PluginTab } from "../../state/plugins";
import { conversationParam, followLink, route, viewWorktree } from "../../state/router";
import { openShellMenu } from "../../state/shellMenu";
import { arrangeTabs, movedBefore, movedTo, resetOrder, saveTabPrefs, steppedTo, tabPrefs, withHidden, type TabPrefs } from "../../state/tabOrder";
import { tabPlaceHref } from "../../state/tabPlaces";
import { tabt } from "../../state/tabStrings";
import { LucideIcon } from "../lib/Icon";
import { dropTarget, type ReorderTarget } from "../lib/listOrder";
import { cx } from "../lib/native";
import { menuTriggers } from "../lib/contextMenu";
import { createRowDrag } from "../lib/rowDrag";
import { AllTabs } from "./AllTabs";
import { createStripView } from "./tabStrip";
import { TAB, TAB_ICON, TAB_LABEL, TAB_LABEL_SIZER, TAB_XP } from "./topbarLook";

/**
 * The strip and its "All tabs" button, the bar's full height. At compact width a row of its own
 * under the others, the bar's full width (the mockup's `.htabs`); Topbar.tsx puts it last then.
 */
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
  "[--fade-to:to_right] rtl:[--fade-to:to_left]",
  "data-[more=start]:[mask-image:linear-gradient(var(--fade-to),transparent,#000_1.5rem)]",
  "data-[more=end]:[mask-image:linear-gradient(var(--fade-to),#000_calc(100%_-_1.5rem),transparent)]",
  "data-[more=both]:[mask-image:linear-gradient(var(--fade-to),transparent,#000_1.5rem,#000_calc(100%_-_1.5rem),transparent)]",
);

const segments = (tabs: readonly PluginTab[]) => tabs.map((t) => t.segment);

/** A command's first key now, as the menu shows it; none once the person unbound it. */
function keysLabel(def: KeyCommandDef, mac: boolean): string | undefined {
  const key = keysOf(def, overrides())[0];
  return key === undefined ? undefined : keyLabel(key, mac);
}

export function HeaderTabs(props: { slug: string }) {
  const plugins = usePlugins(() => props.slug);
  const facts = useWorkFacts(() => plugins().data);
  const tabs = createMemo(() => pluginTabs(plugins().data, facts()));
  const prefs = () => tabPrefs(props.slug);
  const all = createMemo(() => arrangeTabs(tabs(), prefs()));
  const hidden = createMemo(() => new Set(prefs().hidden));
  const shown = createMemo(() => all().filter((t) => !hidden().has(t.segment)));
  const current = createMemo(() => {
    const r = route();
    return r.name === "workspace" && r.slug === props.slug ? tabAt(tabs(), r.tab)?.segment ?? null : null;
  });
  /** The open tab when it is hidden: the "All tabs" button stands for it. */
  const hiddenCurrent = createMemo(() => {
    const c = current();
    return c !== null && hidden().has(c) ? all().find((t) => t.segment === c) ?? null : null;
  });
  const view = createStripView(current, () => segments(shown()));
  /** The open tab when the person scrolled it out of the strip's view: the "All tabs" button stands for it too. */
  const awayCurrent = createMemo(() => (view.away() ? shown().find((t) => t.segment === current()) ?? null : null));
  /** The order is pluginTabs' own: Reset order has nothing to do. */
  const defaultOrder = createMemo(() => all().every((t, i) => t.segment === tabs()[i]?.segment));

  let strip: HTMLDivElement | undefined;
  let allButton: HTMLElement | undefined;
  const save = (next: TabPrefs | null) => {
    if (next) saveTabPrefs(props.slug, next);
    return next !== null;
  };
  /** The tab keeps the focus once it moved (Solid moves its element). */
  const refocus = (segment: string) => {
    queueMicrotask(() => { strip?.querySelector<HTMLElement>(`[data-key="${CSS.escape(segment)}"]`)?.focus(); });
  };
  const step = (segment: string, by: -1 | 1) => {
    if (save(steppedTo(prefs(), segments(all()), segment, by, segments(shown())))) refocus(segment);
  };
  const hide = (segment: string, on: boolean) => { save(withHidden(prefs(), segment, on)); };
  // Move left / Move right (Alt+Shift+←/→ by default) are keymap commands of the strip's scope.
  // eslint-disable-next-line solid/reactivity -- the move runs from the keymap's keydown, an event handler
  onCleanup(lendTabMove((segment, by) => { step(segment, by); }));

  const drag = createRowDrag({
    axis: "x",
    item: "[data-key]",
    // The tabs are links: a press on one may start a drag.
    pressable: () => true,
    enabled: () => true,
    moving: (key) => [key],
    target: (keys, over, side) => dropTarget([segments(shown())], keys, over, side, false),
    drop: (keys, to) => {
      const key = keys[0];
      if (key !== undefined) save(movedBefore(prefs(), segments(all()), key, to.before, segments(shown())));
    },
  });

  const openMenu = (t: PluginTab, at: { x: number; y: number }, from: HTMLElement): boolean => {
    const visible = segments(shown());
    const i = visible.indexOf(t.segment);
    const mac = onMac();
    openShellMenu({
      workspace: props.slug,
      place: `tab:${t.segment}/title`,
      context: { tab: t.segment },
      owner: t.plugin.id,
      at,
      returnFocus: from,
      shellItems: [
        { id: "tab-move-left", label: tabt("menu.left"), icon: "arrow-left", keys: keysLabel(TAB_LEFT_COMMAND, mac), disabled: i <= 0, run: () => { step(t.segment, -1); } },
        { id: "tab-move-right", label: tabt("menu.right"), icon: "arrow-right", keys: keysLabel(TAB_RIGHT_COMMAND, mac), disabled: i < 0 || i >= visible.length - 1, run: () => { step(t.segment, 1); } },
        {
          id: "tab-hide",
          label: tabt("menu.hide"),
          icon: "eye-off",
          // The tab leaves the strip: the focus goes to the "All tabs" button, which lists it.
          run: () => { hide(t.segment, true); queueMicrotask(() => { allButton?.focus(); }); },
        },
      ],
    });
    return true;
  };

  return (
    <nav class={NAV} aria-label={tabt("strip.label")} data-slot="shell.tab">
      <div
        ref={(el) => { strip = el; view.ref(el); }}
        class={STRIP}
        data-part="tab-strip"
        data-key-scope={TAB_STRIP_SCOPE}
        data-more={view.more() ?? undefined}
        {...drag.handlers}
        {...view.handlers}
      >
        <For each={shown()}>
          {(t) => {
            // Switching tabs keeps the open conversation, and goes back to where the tab was left.
            const href = () => tabPlaceHref(props.slug, t.segment, conversationParam(), viewWorktree(props.slug));
            return (
              <a
                class={TAB}
                href={href()}
                draggable={false}
                tabindex={view.tabStop() === t.segment ? 0 : -1}
                aria-current={current() === t.segment ? "page" : undefined}
                data-key={t.segment}
                data-tab={t.segment}
                data-plugin={t.plugin.id}
                title={lentLabel(t.tab.title, t.plugin, t.plugin.id)}
                onClick={(e) => {
                  if (drag.takeClick()) e.preventDefault();
                  else followLink(e, href());
                }}
                {...menuTriggers<HTMLAnchorElement>((at, from) => openMenu(t, at, from))}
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
      <Show when={all().length > 0 || plugins().status === "error"}>
        <AllTabs
          slug={props.slug}
          tabs={all()}
          hidden={hidden()}
          current={current()}
          hiddenCurrent={hiddenCurrent()}
          awayCurrent={awayCurrent()}
          defaultOrder={defaultOrder()}
          status={plugins().status}
          error={plugins().error}
          anchorRef={(el) => { allButton = el; }}
          onHide={hide}
          onMove={(segment: string, to: ReorderTarget) => { save(movedTo(prefs(), segments(all()), segment, to)); }}
          onReset={() => { save(resetOrder(prefs())); }}
        />
      </Show>
    </nav>
  );
}
