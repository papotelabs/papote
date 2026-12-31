// The bridge of the navigation family: `ui-breadcrumb`, `ui-toolbar`, `ui-split-button`,
// `ui-picker`, `ui-page-header` (with its `ui-page-meta`) and `ui-page-toolbar` read their node's
// props into the library (ui/lib/nav). A press is sent as `select` (breadcrumb), `press` (toolbar,
// page toolbar, split button) or `select` (a split button's menu entry); a picker's choice is
// shown at once and sent as `change`.

import { Show, useContext } from "solid-js";
import { choiceOptionsOf, listboxGroupsOf, textOf, toneOf } from "../../plugins/components";
import { Breadcrumb as LibBreadcrumb } from "../lib/nav/Breadcrumb";
import { breadcrumbItemsOf, nameOf, pickerFilters, pickerWidthOf, splitOptionsOf, toolbarItemsOf } from "../lib/nav/navModel";
import { Picker as LibPicker } from "../lib/nav/Picker";
import { SplitButton as LibSplitButton } from "../lib/nav/SplitButton";
import { Toolbar as LibToolbar } from "../lib/nav/Toolbar";
import { PageHeader as LibPageHeader, PageToolbar as LibPageToolbar } from "../lib/nav/PageHeader";
import { leadOf, pageBadgeOf, truncateOf } from "../lib/nav/pageHeaderModel";
import { HostWand, SlotWand } from "./NodeWand";
import { bind, flag, type Ctx, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";
import { WandHostContext, createWandHost } from "./wandSlots";

export const Breadcrumb: Part = (props) => (
  <LibBreadcrumb
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    label={nameOf(props.node.props.label, "Path")}
    items={breadcrumbItemsOf(props.node.props.items)}
    current={props.node.props.current !== false}
    moreLabel={textOf(props.node.props.moreLabel) || undefined}
    data-node={props.node.id}
    onSelect={(key) => { props.ctx.rt.event(props.node.id, "select", { key }); }}
  />
);

export const Toolbar: Part = (props) => (
  <LibToolbar
    label={nameOf(props.node.props.label, "Actions")}
    items={toolbarItemsOf(props.node.props.items)}
    overflowLabel={textOf(props.node.props.overflowLabel) || undefined}
    data-node={props.node.id}
    onPress={(key) => { props.ctx.rt.event(props.node.id, "press", { key }); }}
  />
);

/** Whether node `id` is a `ui-page-meta`: the header draws it as its meta line, not on its title row. */
const isMeta = (ctx: Ctx, id: string): boolean => {
  const n = ctx.rt.tree.nodes[id];
  return n?.kind === "element" && n.tag === "ui-page-meta";
};

/**
 * The title is a heading of level 2 in a tab, the view's offset added (4 in a card). With a `menu`
 * place, right-click and the Menu key open it (`bind`), and its wand ends the title row unless a
 * `wandSlot` inside takes it, as a `ui-stack`'s does. A header that is itself a `wandSlot` draws
 * there the wand of the nearest named host around it (the stack of a Wiki page), claimed.
 * `lead: "tabs"` (anything else is the title form) lets its toolbar's tab strip lead it.
 */
export const PageHeader: Part = (props) => {
  const meta = () => props.node.children.filter((id) => isMeta(props.ctx, id)).slice(0, 1);
  const metaIds = () => meta().flatMap((id) => {
    const n = props.ctx.rt.tree.nodes[id];
    return n?.kind === "element" ? n.children : [];
  });
  const row = () => props.node.children.filter((id) => !isMeta(props.ctx, id));
  const parent = useContext(WandHostContext);
  const host = createWandHost(parent, {
    menu: () => props.node.props.menu,
    menuContext: () => props.node.props.menuContext,
  });
  return (
    <LibPageHeader
      ref={(el) => { bind(el, props.node.id, props.ctx); }}
      data-node={props.node.id}
      title={textOf(props.node.props.title)}
      icon={textOf(props.node.props.icon) || undefined}
      badge={pageBadgeOf(props.node.props.badge)}
      meta={textOf(props.node.props.meta) || undefined}
      metaNodes={<WandHostContext.Provider value={host}><RemoteChildren ids={metaIds()} ctx={props.ctx} /></WandHostContext.Provider>}
      truncate={truncateOf(props.node.props.truncate)}
      lead={leadOf(props.node.props.lead)}
      level={Math.min(6, Math.max(2, 2 + props.ctx.headingOffset)) as 2 | 3 | 4 | 5 | 6}
      end={<>
        <HostWand ctx={props.ctx} host={host} />
        <Show when={flag(props.node.props.wandSlot)}><SlotWand ctx={props.ctx} from={parent} /></Show>
      </>}
    >
      <WandHostContext.Provider value={host}><RemoteChildren ids={row()} ctx={props.ctx} /></WandHostContext.Provider>
    </LibPageHeader>
  );
};

export const PageToolbar: Part = (props) => (
  <LibPageToolbar
    label={nameOf(props.node.props.label, "Actions")}
    items={toolbarItemsOf(props.node.props.items)}
    overflowLabel={textOf(props.node.props.overflowLabel) || undefined}
    nowrap={flag(props.node.props.nowrap)}
    data-node={props.node.id}
    onPress={(key) => { props.ctx.rt.event(props.node.id, "press", { key }); }}
  >
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibPageToolbar>
);

export const SplitButton: Part = (props) => (
  <LibSplitButton
    text={textOf(props.node.props.text)}
    icon={textOf(props.node.props.icon) || undefined}
    tone={toneOf(props.node.props.tone)}
    disabled={flag(props.node.props.disabled)}
    options={splitOptionsOf(props.node.props.options)}
    menuLabel={textOf(props.node.props.menuLabel) || undefined}
    aria-label={textOf(props.node.props.label) || undefined}
    data-node={props.node.id}
    onPress={() => { props.ctx.rt.event(props.node.id, "press"); }}
    onSelect={(key) => { props.ctx.rt.event(props.node.id, "select", { key }); }}
  />
);

export const Picker: Part = (props) => {
  const options = () => choiceOptionsOf(props.node.props.options);
  return (
    <LibPicker
      label={nameOf(props.node.props.label, "Choice")}
      value={textOf(props.node.props.value)}
      options={options()}
      icon={textOf(props.node.props.icon) || undefined}
      placeholder={textOf(props.node.props.placeholder) || undefined}
      tone={toneOf(props.node.props.tone)}
      disabled={flag(props.node.props.disabled)}
      mono={flag(props.node.props.mono)}
      dashed={flag(props.node.props.dashed)}
      check={props.node.props.check === "start" ? "start" : "end"}
      groups={listboxGroupsOf(props.node.props.groups)}
      filter={pickerFilters(props.node.props.filter, options().length)}
      filterLabel={textOf(props.node.props.filterLabel) || undefined}
      width={pickerWidthOf(props.node.props.width)}
      data-node={props.node.id}
      onChange={(value) => {
        props.ctx.rt.tree.local(props.node.id, "value", value);
        props.ctx.rt.event(props.node.id, "change", { value });
      }}
    />
  );
};
