// The "All tabs" button, at the foot of the tabs rail (`look: "rail"`, TabsRail.tsx) or at the end
// of the compact top bar's strip, and its list (the library's popover, as the workspace
// switcher's): every tab, hidden ones dimmed, in the person's order.
// A filter under its title, which takes the focus as the list opens (the popover's first field),
// keeps the rows whose title holds its text (case and surrounding spaces aside), hidden ones too;
// it is empty each time the list opens and when the workspace changes. ↓ goes to the rows, Enter
// opens the first row found, Escape empties the filter, then closes the list; ↑ on the first row
// goes back to it. No row found: a line says so, as a status.
// A click selects a row, a double-click or Enter opens its tab; its eye (Space, from the keyboard) shows or hides it; rows move by a drag or Alt+↑/↓
// (SelectList's own moves) while the filter is empty: among some rows alone, a move's place is
// unclear. Reset order goes back to the plugins' order, greyed while the order is
// that one. A row's right-click menu has the eye's Show or Hide and Reset order (frameMenus.ts).
// From the strip the list opens under the button, never over the bar; from the rail, beside it.
// Its height is what the window leaves under the top bar (28rem at most): the title, the filter
// and Reset order stay, the rows scroll inside. While the open tab is hidden, or scrolled out of the list's view, the button is current
// (the strip's accent underline, the rail's filled row), shows that tab's icon, and its name says
// which of the two; otherwise the rail's counts the tabs scrolled out of its view.

import { Match, Show, Switch, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup, type JSX } from "solid-js";
import type { TopicState } from "../../api/topics";
import type { PluginTab } from "../../state/plugins";
import { conversationParam, navigate, viewWorktree } from "../../state/router";
import { tabPlaceHref } from "../../state/tabPlaces";
import { tabt } from "../../state/tabStrings";
import { Button, Popover, SelectList, TextField } from "../lib";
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
import { RAIL_ALL, RAIL_CHEVRON, RAIL_ICON, RAIL_LABEL, RAIL_MORE, RAIL_ROW } from "./tabsRailLook";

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
  /** Drawn as a row of the tabs rail rather than at the strip's end. */
  look?: "strip" | "rail";
  /** The rail's tabs scrolled out of its view, which the button counts. */
  outOfView?: number;
  /** The rail's tooltip handlers for the button (railTip.tsx), given its name. */
  tip?: (name: () => string) => Pick<JSX.HTMLAttributes<HTMLButtonElement>, "onPointerEnter" | "onPointerLeave" | "onPointerDown" | "onFocus" | "onBlur">;
}

export function AllTabs(props: AllTabsProps) {
  const [open, setOpen] = createSignal(false);
  const [button, setButton] = createSignal<HTMLButtonElement>();
  const close = () => setOpen(false);
  const go = (t: PluginTab) => {
    close();
    navigate(tabPlaceHref(props.slug, t.segment, conversationParam(), viewWorktree(props.slug)));
  };
  /** The open tab the button stands for: hidden, or out of the list's view. */
  const stood = () => props.hiddenCurrent ?? props.awayCurrent ?? null;
  const rail = () => props.look === "rail";
  /** The rail's tabs out of its view, counted while the button stands for no tab. */
  const more = () => (rail() && !stood() ? props.outOfView ?? 0 : 0);
  const label = () => {
    const t = stood();
    if (t) return tabt(props.hiddenCurrent ? "all.buttonHidden" : "all.buttonAway", { title: t.tab.title });
    return more() > 0 ? tabt("all.buttonMore", { count: more() }) : tabt("all.button");
  };
  const [room, setRoom] = createSignal(listRoom(0, window.innerHeight));
  /** From the rail the list stands beside the button, under the top bar: its room starts there. */
  const measure = () => {
    const b = button();
    if (!b) return;
    const from = rail() ? document.querySelector("[data-topbar]")?.getBoundingClientRect().bottom ?? 0 : b.getBoundingClientRect().bottom;
    setRoom(listRoom(from, window.innerHeight));
  };
  createEffect(() => {
    if (!open()) return;
    measure();
    window.addEventListener("resize", measure);
    onCleanup(() => { window.removeEventListener("resize", measure); });
  });
  /** Beside the rail: toward the page, the left right to left. */
  const placement = () => {
    if (!rail()) return "bottom-end";
    const b = button();
    return b && getComputedStyle(b).direction === "rtl" ? "left-start" : "right-start";
  };
  const keysHintId = createUniqueId();
  const filterHintId = createUniqueId();
  const [query, setQuery] = createSignal("");
  const needle = () => query().trim().toLowerCase();
  const filtering = () => needle() !== "";
  /** The rows the filter keeps, in the person's order. */
  const found = createMemo(() => {
    const q = needle();
    return q === "" ? props.tabs : props.tabs.filter((t) => t.tab.title.toLowerCase().includes(q));
  });
  // Another workspace's tabs: its filter starts empty.
  createEffect(on(() => props.slug, () => { setQuery(""); }, { defer: true }));
  /** The list opens, or closes, with an empty filter. */
  const toggle = () => {
    setQuery("");
    setOpen(!open());
  };
  /** SelectList's move of one row (`multiple={false}`). */
  const move = (keys: string[], to: ReorderTarget) => {
    const key = keys[0];
    if (key !== undefined) props.onMove(key, to);
  };
  let field: HTMLInputElement | undefined;
  let list: HTMLElement | undefined;
  const plain = (e: KeyboardEvent) => !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey;
  /** ↓ to the first row, Enter opens the first found, Escape empties a filter with text (overlay.ts's OWN_ESCAPE leaves it to the field). */
  const onFieldKey = (e: KeyboardEvent) => {
    if (!plain(e) || e.isComposing) return;
    if (e.key === "ArrowDown") {
      const row = list?.querySelector<HTMLElement>('[role="option"]');
      if (!row) return;
      e.preventDefault();
      row.focus();
    } else if (e.key === "Enter" && filtering()) {
      e.preventDefault();
      const first = found()[0];
      if (first) go(first);
    } else if (e.key === "Escape" && query() !== "") {
      e.preventDefault();
      setQuery("");
    }
  };
  /**
   * Space on a row shows or hides its tab, the eye's action (the list keeps Enter, the arrows and
   * Alt+arrows); ↑ on the first row goes back to the filter.
   */
  const onRowKey = (e: KeyboardEvent) => {
    if (!plain(e)) return;
    const target = e.target instanceof Element ? e.target : null;
    const row = target?.closest('[role="option"]');
    if (e.key === "ArrowUp" && row && row === list?.querySelector('[role="option"]') && field) {
      e.preventDefault();
      field.focus();
      return;
    }
    const segment = e.key === " " ? row?.querySelector<HTMLElement>("[data-tab]")?.dataset.tab : undefined;
    if (segment === undefined) return;
    e.preventDefault();
    props.onHide(segment, !props.hidden.has(segment));
  };
  const anchorRef = (el: HTMLButtonElement) => { setButton(el); props.anchorRef(el); };
  return (
    <>
      <Show
        when={rail()}
        fallback={
          <span class={ALL_WRAP}>
            <Button
              ref={anchorRef}
              emphasis="low"
              class={ALL_BUTTON}
              id="all-tabs"
              aria-label={label()}
              title={label()}
              aria-controls="all-tabs-pop"
              aria-current={stood() ? "page" : undefined}
              data-action="all-tabs"
              onPress={toggle}
            >
              <Show when={stood()}>
                {(t) => <span class={TAB_ICON} data-tab={t().segment}><LucideIcon name={t().tab.icon} /></span>}
              </Show>
              <Icon name="chevron-down" />
            </Button>
          </span>
        }
      >
        <RailAllButton anchorRef={anchorRef} label={label()} stood={stood()} more={more()} tip={props.tip} onPress={toggle} />
      </Show>
      {/* The popover sets the button's aria-haspopup and aria-expanded. */}
      <Popover open={open()} anchor={button()} placement={placement()} label={tabt("all.list")} id="all-tabs-pop" class={LIST_POP} onClose={close}>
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
            <span class="sr-only" id={filterHintId}>{tabt("all.filterKeys")}</span>
            <TextField
              ref={(el) => { field = el; }}
              search
              label={tabt("all.filter")}
              labelHidden
              placeholder={tabt("all.filter")}
              class="flex-none"
              value={query()}
              aria-describedby={filterHintId}
              data-field="all-tabs-filter"
              // overlay.ts's OWN_ESCAPE: the popover leaves this Escape to the field.
              data-own-escape={query() === "" ? "false" : "true"}
              onInput={setQuery}
              onKeyDown={onFieldKey}
            />
            <Show when={found().length > 0} fallback={<p class="m-0 px-2 text-xs text-muted" role="status" data-part="all-tabs-no-match">{tabt("all.noMatch", { query: query().trim() })}</p>}>
            <SelectList
              ref={(el) => { list = el; }}
              label={tabt("all.list")}
              items={found()}
              itemKey={(t) => t.segment}
              multiple={false}
              onActivate={go}
              current={(t) => t.segment === props.current}
              onReorder={filtering() ? undefined : move}
              onKeyDown={onRowKey}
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
            </Show>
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

/**
 * All tabs as a row of the rail: the grid icon (or the tab it stands for) and its label, the count
 * of the tabs out of view, the chevron toward the list; its name says what the count or the stood
 * tab means, and its label stays in the name while the rail shows its icons alone.
 */
function RailAllButton(props: {
  anchorRef: (el: HTMLButtonElement) => void;
  label: string;
  stood: PluginTab | null;
  more: number;
  tip: AllTabsProps["tip"];
  onPress: () => void;
}) {
  return (
    <Button
      ref={props.anchorRef}
      emphasis="low"
      class={cx(RAIL_ROW, RAIL_ALL)}
      id="all-tabs"
      label={props.label}
      aria-controls="all-tabs-pop"
      aria-current={props.stood ? "page" : undefined}
      data-action="all-tabs"
      data-more={props.more > 0 ? String(props.more) : undefined}
      onPress={() => { props.onPress(); }}
      {...props.tip?.(() => props.label)}
    >
      <span class={RAIL_ICON} data-tab={props.stood?.segment}>
        <LucideIcon name={props.stood?.tab.icon ?? "layout-grid"} />
      </span>
      <span class={RAIL_LABEL}>{tabt("all.button")}</span>
      <Show when={props.more > 0}>
        <span class={RAIL_MORE} aria-hidden="true" data-part="all-tabs-more">{tabt("all.moreBadge", { count: props.more })}</span>
      </Show>
      <span class={RAIL_CHEVRON}><Icon name="chevron-right" /></span>
    </Button>
  );
}
