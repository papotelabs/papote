// A menu's headings (`ui-menu-heading`): text that names the items after it, up to the next one.
// Not an item: the arrow keys pass over it (overlay.ts's MENU_ITEMS are the `menuitem` roles), and
// the items it heads are a `group` it names, which a screen reader says as the focus enters it.

import { createUniqueId, type JSX } from "solid-js";

const HEADING = "ui-menu-heading m-0 px-2 pbs-1.5 pbe-0.5 text-xs font-bold text-muted";

/** A heading and the items after it (`children`): a group named by the heading. */
export function MenuGroup(props: { label: string; children?: JSX.Element }) {
  const id = createUniqueId();
  return (
    <div class="ui-menu-group flex flex-col gap-px" role="group" aria-labelledby={id}>
      <p id={id} class={HEADING} aria-hidden="true">{props.label}</p>
      {props.children}
    </div>
  );
}

/** A heading with no item after it: drawn, read as plain text. */
export function MenuHeading(props: { label: string }) {
  return <p class={HEADING} role="presentation">{props.label}</p>;
}
