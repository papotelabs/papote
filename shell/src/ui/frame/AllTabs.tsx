// The "All tabs" button at the end of the header's tab strip and its list (the library's
// popover, as the workspace switcher's): every tab, hidden ones dimmed, in the person's order.
// A click selects a row, a double-click or Enter opens its tab; its eye (Space, from the keyboard) shows or hides it in the strip; rows move by a drag or Alt+↑/↓
// (SelectList's own moves); Reset order goes back to the plugins' order, greyed while the order is
// that one. A row's right-click menu has the eye's Show or Hide and Reset order (frameMenus.ts).
// The list opens under the button and never over the bar: its height is what the window leaves
// below (28rem at most) and its rows scroll inside. While the open tab is hidden, or scrolled out
// of the strip's view, the button is current (the accent underline), shows that tab's icon, and
// its name says which of the two.

import { Match, Show, Switch, createEffect, createSignal, createUniqueId, onCleanup } from "solid-js";
import type { TopicState } from "../../api/topics";
import type { PluginTab } from "../../state/plugins";
import { conversationParam, navigate, viewWorktree } from "../../state/router";
import { tabPlaceHref } from "../../state/tabPlaces";
import { tabt } from "../../state/tabStrings";
import { Button, Popover, SelectList } from "../lib";
import { iconButtonLook } from "../lib/Button";
import { contextMenu } from "../lib/contextMenu";
import { Icon, LucideIcon } from "../lib/Icon";
import type { ReorderTarget } from "../lib/listOrder";
import { FOCUS_INSET } from "../lib/look";
import { cx } from "../lib/native";
import { POP_ITEM_TEXT, POP_LABEL, POP_SEP } from "../dock/look";
import { InvestigateError } from "../InvestigateButton";
import { allTabsEntries } from "./frameMenus";
import { TAB_ICON, TAB_XP, TOUCH } from "./topbarLook";

/** The button's place: the bar's full height, its underline while it stands for the open tab. */
const ALL_WRAP = "flex flex-none items-stretch border-be-2 border-be-transparent has-[[aria-current=page]]:border-be-accent";
/**
 * The button fills that place, as a tab does (square, its focus ring inside): its bottom edge is
 * then the bar's, less the underline, so the list anchored on it opens under the bar, not over it.
 */
const ALL_BUTTON = cx("gap-1 rounded-none text-muted hover:text-text aria-expanded:text-text aria-[current=page]:text-text [&_.ui-icon]:inline-[0.9rem] [&_.ui-icon]:block-[0.9rem]", FOCUS_INSET, TOUCH);
const LIST_POP = "inline-[min(18rem,calc(100vw_-_1rem))] border-border";
/** What the popover holds, as high as `listRoom` allows: the title and Reset order stay, the rows scroll. */
const LIST_BOX = "flex min-block-0 flex-col gap-1";

/** The popover's own frame around its content (padding and border), its gap under the button and the room kept at the window's edge, in px. */
const AROUND_PX = 26 + 4 + 8;

/**
 * How high the list's content may be, in px, for a button whose bottom edge is at `anchorBottom`
 * in a window `viewHeight` high: what is left below it, 28rem at most and 8rem at least, so the
 * popover fits under the button rather than being moved over it.
 */
export function listRoom(anchorBottom: number, viewHeight: number, rem = 16): number {
  return Math.max(8 * rem, Math.min(28 * rem, viewHeight - anchorBottom - AROUND_PX));
}
/** A row: its icon and title, dimmed while hidden; the eye at the end. */
const ROW = "flex min-inline-0 flex-1 items-center gap-2 text-sm";
const ROW_TEXT = "flex min-inline-0 flex-1 items-center gap-2 data-off:opacity-55";
const ROW_TITLE = "min-inline-0 truncate";
const ROW_NOTE = "text-xs text-muted";

export interface AllTabsProps {
  slug: string;
  /** Every tab, in the person's order. */
  tabs: readonly PluginTab[];
  hidden: ReadonlySet<string>;
  /** The open tab's segment. */
  current: string | null;
  /** The open tab, when it is hidden. */
  hiddenCurrent: PluginTab | null;
  /** The open tab, when it is shown in the strip but scrolled out of its view. */
  awayCurrent?: PluginTab | null;
  /** The order is the plugins' own: Reset order would change nothing. */
  defaultOrder?: boolean;
  status: TopicState<unknown>["status"];
  error: string | null;
  /** The button, which takes the focus once a tab is hidden. */
  anchorRef: (el: HTMLElement) => void;
  onHide: (segment: string, hide: boolean) => void;
  onMove: (segment: string, to: ReorderTarget) => void;
  onReset: () => void;
}

export function AllTabs(props: AllTabsProps) {
  const [open, setOpen] = createSignal(false);
  const [button, setButton] = createSignal<HTMLButtonElement>();
  const close = () => setOpen(false);
  const go = (t: PluginTab) => {
    close();
    navigate(tabPlaceHref(props.slug, t.segment, conversationParam(), viewWorktree(props.slug)));
  };
  /** The open tab the button stands for: hidden, or out of the strip's view. */
  const stood = () => props.hiddenCurrent ?? props.awayCurrent ?? null;
  const label = () => {
    const t = stood();
    if (!t) return tabt("all.button");
    return tabt(props.hiddenCurrent ? "all.buttonHidden" : "all.buttonAway", { title: t.tab.title });
  };
  const [room, setRoom] = createSignal(listRoom(0, window.innerHeight));
  const measure = () => {
    const b = button();
    if (b) setRoom(listRoom(b.getBoundingClientRect().bottom, window.innerHeight));
  };
  createEffect(() => {
    if (!open()) return;
    measure();
    window.addEventListener("resize", measure);
    onCleanup(() => { window.removeEventListener("resize", measure); });
  });
  const keysHintId = createUniqueId();
  /** Space on a row shows or hides its tab, the eye's action (the list keeps Enter, the arrows and Alt+arrows). */
  const toggleByKey = (e: KeyboardEvent) => {
    if (e.key !== " " || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const target = e.target instanceof Element ? e.target : null;
    const segment = target?.closest('[role="option"]')?.querySelector<HTMLElement>("[data-tab]")?.dataset.tab;
    if (segment === undefined) return;
    e.preventDefault();
    props.onHide(segment, !props.hidden.has(segment));
  };
  return (
    <>
      <span class={ALL_WRAP}>
        <Button
          ref={(el: HTMLButtonElement) => { setButton(el); props.anchorRef(el); }}
          emphasis="low"
          class={ALL_BUTTON}
          id="all-tabs"
          aria-label={label()}
          title={label()}
          aria-controls="all-tabs-pop"
          aria-current={stood() ? "page" : undefined}
          data-action="all-tabs"
          onPress={() => setOpen(!open())}
        >
          <Show when={stood()}>
            {(t) => <span class={TAB_ICON} data-tab={t().segment}><LucideIcon name={t().tab.icon} /></span>}
          </Show>
          <Icon name="chevron-down" />
        </Button>
      </span>
      {/* The popover sets the button's aria-haspopup and aria-expanded. */}
      <Popover open={open()} anchor={button()} placement="bottom-end" label={tabt("all.list")} id="all-tabs-pop" class={LIST_POP} onClose={close}>
       <div class={LIST_BOX} style={{ "max-block-size": `${String(room())}px` }} data-part="all-tabs-box">
        {/* Its title: the popover is named so already, so not a heading of the page's outline. */}
        <p class={cx(POP_LABEL, "m-0")} aria-hidden="true">{tabt("all.list")}</p>
        <span class="sr-only" id={keysHintId}>{tabt("all.keys")}</span>
        <Switch>
          <Match when={props.status === "loading" && props.tabs.length === 0}>
            <output class="px-2 text-xs text-muted block">{tabt("all.loading")}</output>
          </Match>
          <Match when={props.status === "error" && props.tabs.length === 0}>
            <p class="px-2 text-xs text-bad-text" role="alert">{props.error}</p>
            <InvestigateError class="inline-flex flex-wrap items-center gap-2 px-2" surface="workspace" area="All tabs list" message={props.error ?? ""} details={{ Workspace: props.slug }} />
          </Match>
          <Match when={props.tabs.length === 0}>
            <p class="px-2 text-xs text-muted">{tabt("all.none")}</p>
          </Match>
          <Match when={props.tabs.length > 0}>
            <SelectList
              label={tabt("all.list")}
              items={props.tabs}
              itemKey={(t) => t.segment}
              multiple={false}
              onActivate={go}
              current={(t) => t.segment === props.current}
              onReorder={(keys, to) => {
                const key = keys[0];
                if (key !== undefined) props.onMove(key, to);
              }}
              onKeyDown={toggleByKey}
              aria-describedby={keysHintId}
              data-part="all-tabs-list"
            >
              {(t) => {
                const off = () => props.hidden.has(t.segment);
                const title = t.tab.title;
                return (
                  <span
                    ref={(el) => {
                      contextMenu(el, () => allTabsEntries({ title, hidden: off(), defaultOrder: props.defaultOrder === true }, { toggle: () => { props.onHide(t.segment, !off()); }, reset: props.onReset }));
                    }}
                    class={ROW}
                    data-tab={t.segment}
                    data-hidden={off() ? "" : undefined}
                  >
                    <span class={ROW_TEXT} data-off={off() ? "" : undefined}>
                      <span class={TAB_ICON}><LucideIcon name={t.tab.icon} /></span>
                      <span class={ROW_TITLE}>{title}</span>
                      {/* The flask of its tab in the strip. */}
                      <Show when={t.plugin.experimental === true}>
                        <span class={TAB_XP} data-experimental="" title={tabt("experimental")} role="img" aria-label={tabt("experimental")}>
                          <LucideIcon name="flask-conical" />
                        </span>
                      </Show>
                      <Show when={off()}><span class={ROW_NOTE}>{tabt("all.hidden")}</span></Show>
                    </span>
                    {/* For the pointer alone, so no button: an option holds no control, and the keyboard's way is Space on the row. */}
                    <span
                      class={iconButtonLook("small")}
                      title={off() ? tabt("all.show", { title }) : tabt("all.hide", { title })}
                      aria-hidden="true"
                      data-control=""
                      data-action={off() ? "show-tab" : "hide-tab"}
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onHide(t.segment, !off());
                      }}
                    >
                      <Icon name={off() ? "eye-off" : "eye"} />
                    </span>
                  </span>
                );
              }}
            </SelectList>
          </Match>
        </Switch>
        <span class={POP_SEP} />
        <Button size="large" emphasis="low" icon="rotate-ccw" class="flex-none justify-start text-start" disabled={props.defaultOrder === true} data-action="reset-tab-order" onPress={props.onReset}>
          <span class={POP_ITEM_TEXT}>{tabt("all.reset")}</span>
        </Button>
       </div>
      </Popover>
    </>
  );
}
