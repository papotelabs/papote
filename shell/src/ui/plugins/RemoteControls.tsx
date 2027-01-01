// The bridge from a view's control nodes to the library (ui/lib): buttons, the text field and
// area, select, checkbox, switch, segmented control and link (`ui-slot` is RemoteSlot.tsx). A
// choice the person makes is shown at once (the shell sets the prop in the tree) and sent as
// `change`; the view may set it back. Clicks go through the runtime, never to the worker directly.

import { Show, useContext } from "solid-js";
import { createCompact } from "./compactOf";
import type { Emphasis, Size } from "@papote/plugin";
import { isRecord } from "../../api/patch";
import { textOf, toneOf } from "../../plugins/components";
import type { TreeNode } from "../../plugins/tree";
import { Button as LibButton, IconButton as LibIconButton } from "../lib/Button";
import { Checkbox as LibCheckbox, Segmented as LibSegmented, Select as LibSelect, SwitchControl as LibSwitch, TextArea as LibTextArea, type Choice } from "../lib/fields";
import { Noted, noteAttrs } from "../lib/FieldNote";
import { notesOf } from "../lib/formModel";
import { Link as LibLink } from "../lib/Link";
import { RowContext } from "../lib/VirtualList";
import { bind, flag, keepOf, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

/** `small` or `large`, or none. */
export function sizeOf(value: unknown): Size | undefined {
  return value === "small" || value === "large" ? value : undefined;
}

/** `low` or `high`, or none. */
export function emphasisOf(value: unknown): Emphasis | undefined {
  return value === "low" || value === "high" ? value : undefined;
}

export const Button: Part = (props) => (
  <LibButton
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    tone={toneOf(props.node.props.tone)}
    size={sizeOf(props.node.props.size)}
    emphasis={emphasisOf(props.node.props.emphasis)}
    icon={textOf(props.node.props.icon) || undefined}
    label={textOf(props.node.props.label) || undefined}
    disabled={flag(props.node.props.disabled)}
    data-node={props.node.id}
    onPress={() => { props.ctx.rt.event(props.node.id, "press"); }}
  >
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibButton>
);

function rowTabIndex(focused: boolean): 0 | -1 {
  return focused ? 0 : -1;
}

/** In a list row (VirtualList's RowContext) it is a tab stop on the focused row only, and a press keeps focus put. */
export const IconButton: Part = (props) => {
  const row = useContext(RowContext);
  return (
    <LibIconButton
      ref={(el) => { bind(el, props.node.id, props.ctx); }}
      icon={textOf(props.node.props.icon)}
      // `label` is required; a view that forgot it still gets a name: the icon's.
      label={textOf(props.node.props.label) || textOf(props.node.props.icon) || "Button"}
      tone={toneOf(props.node.props.tone)}
      size={sizeOf(props.node.props.size)}
      disabled={flag(props.node.props.disabled)}
      autoFocus={flag(props.node.props.autoFocus)}
      focusRoot={() => props.ctx.root()}
      data-node={props.node.id}
      data-row-button={row ? "" : undefined}
      tabIndex={row ? rowTabIndex(row.focused()) : undefined}
      onMouseDown={row ? (e) => { e.preventDefault(); } : undefined}
      onPress={() => { props.ctx.rt.event(props.node.id, "press"); }}
    />
  );
};

/** `ui-text-field`, with the view's suggestions: RemoteTextField.tsx. */
export { TextField } from "./RemoteTextField";

export const TextArea: Part = (props) => (
  <Noted id={`${props.ctx.domId}-${props.node.id}-note`} hint={notesOf(props.node.props).hint} error={notesOf(props.node.props).error}>
  <LibTextArea
    {...noteAttrs(`${props.ctx.domId}-${props.node.id}-note`, notesOf(props.node.props))}
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    label={textOf(props.node.props.label) || "Text"}
    placeholder={textOf(props.node.props.placeholder)}
    value={textOf(props.node.props.value)}
    rows={typeof props.node.props.rows === "number" ? props.node.props.rows : undefined}
    disabled={flag(props.node.props.disabled)}
    keep={keepOf(props.node)}
    data-node={props.node.id}
    onInput={(value) => { props.ctx.rt.input(props.node.id, value); }}
    onSubmit={(value) => { props.ctx.rt.event(props.node.id, "submit", { value }); }}
  />
  </Noted>
);

/** At most this many options are drawn: a select is not a list. */
export const MAX_OPTIONS = 500;

/** A select's options as the shell can draw them; anything else in the list is left out. */
export function optionsOf(value: unknown): Choice[] {
  if (!Array.isArray(value)) return [];
  const out: Choice[] = [];
  for (const o of value.slice(0, MAX_OPTIONS)) {
    if (!isRecord(o) || typeof o.value !== "string") continue;
    out.push({ value: o.value, label: typeof o.label === "string" ? o.label : o.value, detail: typeof o.detail === "string" ? o.detail : undefined });
  }
  return out;
}

/** Shows the choice at once in the tree, then tells the view. */
function choose(props: Parameters<Part>[0], value: string): void {
  props.ctx.rt.tree.local(props.node.id, "value", value);
  props.ctx.rt.event(props.node.id, "change", { value });
}

export const Select: Part = (props) => (
  <Noted id={`${props.ctx.domId}-${props.node.id}-note`} hint={notesOf(props.node.props).hint} error={notesOf(props.node.props).error}>
  <LibSelect
    {...noteAttrs(`${props.ctx.domId}-${props.node.id}-note`, notesOf(props.node.props))}
    label={textOf(props.node.props.label) || "Choice"}
    value={textOf(props.node.props.value)}
    options={optionsOf(props.node.props.options)}
    placeholder={textOf(props.node.props.placeholder) || undefined}
    disabled={flag(props.node.props.disabled)}
    data-node={props.node.id}
    onChange={(value) => { choose(props, value); }}
  />
  </Noted>
);

/** With `collapse`, a compact view draws it as a select (as many segments as a phone has no room for). */
export const Segmented: Part = (props) => {
  const compact = createCompact(() => props.ctx.root());
  return (
    <Show
      when={flag(props.node.props.collapse) && compact()}
      fallback={
        <LibSegmented
          label={textOf(props.node.props.label) || "Choice"}
          value={textOf(props.node.props.value)}
          options={optionsOf(props.node.props.options)}
          disabled={flag(props.node.props.disabled)}
          data-node={props.node.id}
          onChange={(value) => { choose(props, value); }}
        />
      }
    >
      <LibSelect
        aria-label={textOf(props.node.props.label) || "Choice"}
        value={textOf(props.node.props.value)}
        options={optionsOf(props.node.props.options)}
        disabled={flag(props.node.props.disabled)}
        data-node={props.node.id}
        onChange={(value) => { choose(props, value); }}
      />
    </Show>
  );
};

export const Checkbox: Part = (props) => (
  <LibCheckbox
    label={textOf(props.node.props.label)}
    checked={flag(props.node.props.checked)}
    indeterminate={flag(props.node.props.indeterminate)}
    detail={textOf(props.node.props.detail) || undefined}
    badge={textOf(props.node.props.badge) || undefined}
    done={flag(props.node.props.done)}
    disabled={flag(props.node.props.disabled)}
    data-node={props.node.id}
    onChange={(checked) => {
      props.ctx.rt.tree.local(props.node.id, "indeterminate", false);
      props.ctx.rt.tree.local(props.node.id, "checked", checked);
      props.ctx.rt.event(props.node.id, "change", { checked });
    }}
  />
);

export const SwitchControl: Part = (props) => (
  <LibSwitch
    label={textOf(props.node.props.label)}
    checked={flag(props.node.props.checked)}
    disabled={flag(props.node.props.disabled)}
    data-node={props.node.id}
    onChange={(checked) => {
      props.ctx.rt.tree.local(props.node.id, "checked", checked);
      props.ctx.rt.event(props.node.id, "change", { checked });
    }}
  />
);

/** The text of nodes `ids` and of what they hold, in order: a cut link's whole text, for its tooltip. */
export function textUnder(nodes: Readonly<Record<string, TreeNode | undefined>>, ids: readonly string[]): string {
  return ids.map((id) => {
    const node = nodes[id];
    if (node === undefined) return "";
    return node.kind === "text" ? node.data : textUnder(nodes, node.children);
  }).join("");
}

export const Link: Part = (props) => (
  <LibLink
    href={textOf(props.node.props.href)}
    tone={toneOf(props.node.props.tone)}
    emphasis={emphasisOf(props.node.props.emphasis)}
    truncate={flag(props.node.props.truncate)}
    title={flag(props.node.props.truncate) ? textUnder(props.ctx.rt.tree.nodes, props.node.children).trim() || undefined : undefined}
    standalone
    data-node={props.node.id}
  >
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibLink>
);
