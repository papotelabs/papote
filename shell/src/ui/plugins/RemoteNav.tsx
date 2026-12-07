// The bridge of the navigation family: `ui-breadcrumb`, `ui-toolbar`, `ui-split-button` and
// `ui-picker` read their node's props into the library (ui/lib/nav). A press is sent as `select`
// (breadcrumb), `press` (toolbar, split button) or `select` (a split button's menu entry); a
// picker's choice is shown at once and sent as `change`.

import { choiceOptionsOf, listboxGroupsOf, textOf, toneOf } from "../../plugins/components";
import { Breadcrumb as LibBreadcrumb } from "../lib/nav/Breadcrumb";
import { breadcrumbItemsOf, nameOf, pickerFilters, pickerWidthOf, splitOptionsOf, toolbarItemsOf } from "../lib/nav/navModel";
import { Picker as LibPicker } from "../lib/nav/Picker";
import { SplitButton as LibSplitButton } from "../lib/nav/SplitButton";
import { Toolbar as LibToolbar } from "../lib/nav/Toolbar";
import { bind, flag, type Part } from "./remoteCtx";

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
