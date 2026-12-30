// `ui-page-header` and `ui-page-toolbar`: the one head of a plugin tab or sub-view. The title row
// holds the icon, the badge and the title (a heading, one line), then the toolbar: its controls,
// then its actions (a sized `Toolbar`, whose `auto` entries fold into ⋯). Under it, the meta line.
//
// Narrow, it gives way in this order: the actions fold (the toolbar shrinks to its least), then
// the header folds (the controls take a row of their own, under the meta), then the title is cut.
// "Folds" is measured, not a breakpoint: the whole title (a hidden copy, the probe) and each
// toolbar's least (reported through the context below) against the row's width. No slot is
// offered here: the header is the view's own, and a view puts what it wants in it.
//
// Led by its tabs (`lead: "tabs"`), it is one row that never folds: the toolbar's strip from its
// start, a spacer (MetaRoom.tsx, which says when the meta fits), the meta, the actions, the end;
// the title a visually hidden heading that still names the header.

import { Show, children, createContext, createMemo, createSignal, createUniqueId, onCleanup, splitProps, useContext, type Accessor, type JSX } from "solid-js";
import { Dynamic } from "solid-js/web";
import type { PageHeaderBadge, ToolbarItem } from "@papote/plugin";
import { ControlRowContext } from "../controlRow";
import { Icon } from "../Icon";
import { Badge } from "../layout";
import { classes, cx, type Native } from "../native";
import { createFitMeasure, PROBE } from "./fitMeasure";
import { MetaRoom } from "./MetaRoom";
import { headerFolds, middleSplit } from "./pageHeaderModel";
import { HEADER_GAP_PX, PAGE_HEADER, PAGE_HEADER_TABS, PAGE_TOOLBAR, TABS_GAP_PX } from "./pageHeaderLook";
import { Toolbar } from "./Toolbar";

/** What a header tells the toolbars in it, and hears from them. */
interface HeaderLink {
  /** Whether the header is folded: the controls on a row of their own. */
  folded: Accessor<boolean>;
  /** Whether its tabs lead it (`lead: "tabs"`): the toolbar draws its strip and actions that way. */
  tabs: Accessor<boolean>;
  /** A toolbar's widths at its least (its controls, its actions), followed until it goes. */
  report: (parts: Accessor<number[]>) => void;
  /** A toolbar that never folds the header (`nowrap`): while it is on, the title is cut instead. */
  pin: (on: Accessor<boolean>) => void;
}

const HeaderContext = createContext<HeaderLink>();

export interface PageHeaderProps extends Native<HTMLElement> {
  title: string;
  icon?: string;
  badge?: PageHeaderBadge;
  /** The quiet line under the title, as text; `metaNodes` after it. */
  meta?: string;
  metaNodes?: JSX.Element;
  truncate?: "end" | "middle";
  /**
   * `tabs`: the toolbar's tab strip leads the header (pageHeaderLook.ts's PAGE_HEADER_TABS): one
   * row that never folds, the title a visually hidden heading, the meta on the row before the
   * actions, given way first when narrow. `title` (absent): the title leads.
   */
  lead?: "title" | "tabs";
  /** The title's heading level: 2 in a tab. */
  level?: 2 | 3 | 4 | 5 | 6;
  /** On the title row after the title: a `PageToolbar`, typically. */
  children?: JSX.Element;
  /** At the very end of the title row, after the actions, weighed when folding: a pane's wand. */
  end?: JSX.Element;
}

export function PageHeader(props: PageHeaderProps) {
  const [own, rest] = splitProps(props, ["title", "icon", "badge", "meta", "metaNodes", "truncate", "lead", "level", "children", "end", "class"]);
  const titleId = `page-title-${createUniqueId()}`;
  const fit = createFitMeasure();
  const [reports, setReports] = createSignal<Accessor<number[]>[]>([]);
  const [pins, setPins] = createSignal<Accessor<boolean>[]>([]);
  const tabs = () => own.lead === "tabs";
  const titleWidth = () => fit.widths()[0] ?? 0;
  // Led by its tabs, it never folds: the meta gives way, then the strip scrolls.
  const folded = createMemo(() => !tabs() && headerFolds(titleWidth(), reports().flatMap((r) => r()), HEADER_GAP_PX, fit.available()));
  const [metaShown, setMetaShown] = createSignal(true);
  let metaBox: HTMLElement | undefined;
  const link: HeaderLink = {
    folded,
    tabs,
    report: (parts) => {
      setReports((all) => [...all, parts]);
      onCleanup(() => { setReports((all) => all.filter((p) => p !== parts)); });
    },
    pin: (on) => {
      setPins((all) => [...all, on]);
      onCleanup(() => { setPins((all) => all.filter((p) => p !== on)); });
    },
  };
  const pinned = () => pins().some((p) => p());
  const metaNodes = children(() => own.metaNodes);
  const hasMeta = () => (own.meta ?? "") !== "" || metaNodes.toArray().length > 0;
  /** What stands before the title; drawn twice, in the row and in the probe. */
  const lead = () => (
    <>
      <Show when={own.icon}>{(name) => <Icon name={name()} />}</Show>
      <Show when={own.badge}>{(b) => <Badge tone={b().tone}>{b().label}</Badge>}</Show>
    </>
  );
  const titleClass = () => {
    if (tabs()) return PAGE_HEADER_TABS.titleBox;
    return cx(PAGE_HEADER.titleBox, folded() ? PAGE_HEADER.titleFolded : pinned() ? PAGE_HEADER.titlePinned : PAGE_HEADER.titleFlat);
  };
  const metaClass = () => (tabs() ? cx(PAGE_HEADER_TABS.meta, !metaShown() && PAGE_HEADER_TABS.metaGone) : PAGE_HEADER.meta);
  return (
    <header
      {...rest}
      role="group"
      aria-labelledby={titleId}
      class={classes(tabs() ? PAGE_HEADER_TABS.root : PAGE_HEADER.root, own.class)}
      data-folded={folded() ? "" : undefined}
      data-lead={tabs() ? "tabs" : undefined}
      style={!tabs() && titleWidth() > 0 ? { "--title-w": `${Math.ceil(titleWidth()) + 1}px` } : undefined}
    >
      <div class={tabs() ? PAGE_HEADER_TABS.row : PAGE_HEADER.row} ref={fit.bar}>
        <div class={titleClass()}>
          {lead()}
          <Dynamic component={`h${own.level ?? 2}`} id={titleId} class={cx(PAGE_HEADER.heading, own.truncate === "middle" ? PAGE_HEADER.cutMiddle : PAGE_HEADER.cutEnd)} title={own.title}>
            <Show when={own.truncate === "middle"} fallback={own.title}>
              <MiddleCut text={own.title} />
            </Show>
          </Dynamic>
        </div>
        <Show when={hasMeta()}>
          <div class={metaClass()} ref={(el) => { metaBox = el; }}>
            <Show when={own.meta}>{(m) => <span>{m()}</span>}</Show>
            {metaNodes()}
          </div>
        </Show>
        <Show when={folded()}><span class={PAGE_HEADER.breakRow} aria-hidden="true" /></Show>
        <Show when={tabs()}>
          <MetaRoom class={PAGE_HEADER_TABS.spacer} gap={TABS_GAP_PX} meta={() => (hasMeta() ? metaBox : undefined)} onShown={setMetaShown} />
        </Show>
        <HeaderContext.Provider value={link}>
          {own.children}
          <HeaderEnd>{own.end}</HeaderEnd>
        </HeaderContext.Provider>
      </div>
      <Show when={!tabs()}>
        <div class={PROBE} aria-hidden="true" inert ref={fit.probe}>
          <span class={PAGE_HEADER.probe}>{lead()}<span>{own.title}</span></span>
        </div>
      </Show>
    </header>
  );
}

/** Reports a box's inline size, in whole px, as it changes, until it goes. */
function watchWidth(el: HTMLElement, set: (px: number) => void): void {
  const measure = () => { set(Math.ceil(el.getBoundingClientRect().width)); };
  measure();
  if (typeof ResizeObserver !== "function") return;
  const observer = new ResizeObserver(measure);
  observer.observe(el);
  onCleanup(() => { observer.disconnect(); });
}

/** The header's `end`: a box at the end of the title row, weighed as one more part (none while empty). */
function HeaderEnd(props: { children?: JSX.Element }) {
  const header = useContext(HeaderContext);
  const [width, setWidth] = createSignal(0);
  // eslint-disable-next-line solid/reactivity -- handed over once: the header reads it in its own memo
  header?.report(() => [width()]);
  return <div class={header?.tabs() === true ? PAGE_HEADER_TABS.end : PAGE_HEADER.end} ref={(el) => { watchWidth(el, setWidth); }}>{props.children}</div>;
}

/** A title cut in its middle: the whole text for assistive software, the two parts drawn. */
function MiddleCut(props: { text: string }) {
  const parts = createMemo(() => middleSplit(props.text));
  return (
    <>
      <span class="sr-only">{props.text}</span>
      <span class={PAGE_HEADER.head} aria-hidden="true">{parts().head}</span>
      <span class={PAGE_HEADER.tail} aria-hidden="true">{parts().tail}</span>
    </>
  );
}

export interface PageToolbarProps extends Native<HTMLDivElement> {
  /** The actions' accessible name. */
  label: string;
  items: readonly ToolbarItem[];
  overflowLabel?: string;
  /** In a header, the controls never fold to a row of their own: the title is cut to make room. */
  nowrap?: boolean;
  onPress?: (key: string) => void;
  /** The view's controls, at the start. */
  children?: JSX.Element;
}

export function PageToolbar(props: PageToolbarProps) {
  const [own, rest] = splitProps(props, ["label", "items", "overflowLabel", "nowrap", "onPress", "children", "class"]);
  const header = useContext(HeaderContext);
  const controls = children(() => <ControlRowContext.Provider value={true}>{own.children}</ControlRowContext.Provider>);
  const hasControls = () => controls.toArray().length > 0;
  const [controlsWidth, setControlsWidth] = createSignal(0);
  const [least, setLeast] = createSignal(0);
  // What the header weighs to fold: the controls at their width, the actions at their least.
  const parts = createMemo(() => (own.nowrap === true ? [] : [hasControls() ? controlsWidth() : 0, own.items.length > 0 ? least() : 0]));
  // eslint-disable-next-line solid/reactivity -- handed over once: the header reads it in its own memo
  header?.report(parts);
  // eslint-disable-next-line solid/reactivity -- handed over once: the header reads it in its own memo
  header?.pin(() => own.nowrap === true);
  const watch = (el: HTMLElement) => { watchWidth(el, setControlsWidth); };
  const folded = () => header?.folded() === true;
  const tabs = () => header?.tabs() === true;
  const rootClass = () => {
    if (!header) return PAGE_TOOLBAR.alone;
    return tabs() ? PAGE_TOOLBAR.inTabsHeader : PAGE_TOOLBAR.inHeader;
  };
  const controlsClass = () => {
    if (tabs()) return PAGE_TOOLBAR.controlsTabs;
    return cx(PAGE_TOOLBAR.controls, folded() ? PAGE_TOOLBAR.controlsFolded : PAGE_TOOLBAR.controlsFlat);
  };
  return (
    <div {...rest} class={classes(rootClass(), own.class)}>
      <Show when={hasControls()}>
        <div class={controlsClass()} ref={watch}>
          {controls()}
        </div>
      </Show>
      <Show when={own.items.length > 0}>
        <Toolbar
          class={tabs() ? PAGE_TOOLBAR.actionsTabs : PAGE_TOOLBAR.actions}
          label={own.label}
          items={own.items}
          overflowLabel={own.overflowLabel}
          foldLabels={tabs()}
          sized
          onSize={(s) => { setLeast(s.least); }}
          onPress={(key) => { own.onPress?.(key); }}
        />
      </Show>
    </div>
  );
}
