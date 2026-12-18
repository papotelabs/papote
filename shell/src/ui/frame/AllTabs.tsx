// The "All tabs" button at the end of the header's tab strip and its list (the library's
// popover, as the workspace switcher's): every tab, hidden ones dimmed, in the person's order.
// A click selects a row, a double-click or Enter opens its tab; its eye (Space, from the keyboard) shows or hides it in the strip; rows move by a drag or Alt+↑/↓
// (SelectList's own moves); Reset order goes back to the plugins' order. A row's right-click menu
// has the eye's Show or Hide and Reset order (frameMenus.ts). While a hidden tab is
// the open one, the button is current (the accent underline) and shows that tab's icon.

import { Match, Show, Switch, createSignal, createUniqueId } from "solid-js";
import type { TopicState } from "../../api/topics";
import type { PluginTab } from "../../state/plugins";
import { conversationParam, navigate, viewWorktree } from "../../state/router";
import { tabPlaceHref } from "../../state/tabPlaces";
import { tabt } from "../../state/tabStrings";
import { Button, IconButton, Popover, SelectList } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { Icon, LucideIcon } from "../lib/Icon";
import type { ReorderTarget } from "../lib/listOrder";
import { cx } from "../lib/native";
import { POP_ITEM_TEXT, POP_LABEL, POP_SEP } from "../dock/look";
import { InvestigateError } from "../InvestigateButton";
import { allTabsEntries } from "./frameMenus";
import { TAB_ICON, TOUCH } from "./topbarLook";

/** The button's place: the bar's full height, its underline while a hidden tab is open. */
const ALL_WRAP = "flex flex-none items-center border-be-2 border-be-transparent has-[[aria-current=page]]:border-be-accent";
const ALL_BUTTON = cx("gap-1 text-muted hover:text-text aria-expanded:text-text aria-[current=page]:text-text [&_.ui-icon]:inline-[0.9rem] [&_.ui-icon]:block-[0.9rem]", TOUCH);
const LIST_POP = "flex inline-[min(18rem,calc(100vw_-_1rem))] flex-col gap-1 border-border";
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
  const label = () => {
    const t = props.hiddenCurrent;
    return t ? tabt("all.buttonHidden", { title: t.tab.title }) : tabt("all.button");
  };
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
          aria-current={props.hiddenCurrent ? "page" : undefined}
          data-action="all-tabs"
          onPress={() => setOpen(!open())}
        >
          <Show when={props.hiddenCurrent}>
            {(t) => <span class={TAB_ICON} data-tab={t().segment}><LucideIcon name={t().tab.icon} /></span>}
          </Show>
          <Icon name="chevron-down" />
        </Button>
      </span>
      {/* The popover sets the button's aria-haspopup and aria-expanded. */}
      <Popover open={open()} anchor={button()} placement="bottom-end" label={tabt("all.list")} id="all-tabs-pop" class={LIST_POP} onClose={close}>
        <h4 class={POP_LABEL}>{tabt("all.list")}</h4>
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
                      contextMenu(el, () => allTabsEntries({ title, hidden: off() }, { toggle: () => { props.onHide(t.segment, !off()); }, reset: props.onReset }));
                    }}
                    class={ROW}
                    data-tab={t.segment}
                    data-hidden={off() ? "" : undefined}
                  >
                    <span class={ROW_TEXT} data-off={off() ? "" : undefined}>
                      <span class={TAB_ICON}><LucideIcon name={t.tab.icon} /></span>
                      <span class={ROW_TITLE}>{title}</span>
                      <Show when={off()}><span class={ROW_NOTE}>{tabt("all.hidden")}</span></Show>
                    </span>
                    {/* For the pointer: an option holds no control, so the keyboard's way is Space on the row. */}
                    <IconButton
                      size="small"
                      icon={off() ? "eye-off" : "eye"}
                      label={off() ? tabt("all.show", { title }) : tabt("all.hide", { title })}
                      tabindex={-1}
                      aria-hidden="true"
                      data-action={off() ? "show-tab" : "hide-tab"}
                      onPress={(e) => {
                        e.stopPropagation();
                        props.onHide(t.segment, !off());
                      }}
                    />
                  </span>
                );
              }}
            </SelectList>
          </Match>
        </Switch>
        <span class={POP_SEP} />
        <Button size="large" emphasis="low" icon="rotate-ccw" class="justify-start text-start" data-action="reset-tab-order" onPress={props.onReset}>
          <span class={POP_ITEM_TEXT}>{tabt("all.reset")}</span>
        </Button>
      </Popover>
    </>
  );
}
