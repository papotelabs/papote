// The grip of a row that moves (a `reorderable` table's or list's): six dots, Lucide's
// `grip-vertical`, in the row's muted colour. Decorative: the row says how it moves (its
// `aria-keyshortcuts`, Alt+↑/↓) and the pointer grabs the whole row, not only the grip.

import { ICON } from "./look";

export function RowGrip(props: { class?: string }) {
  return (
    <span class={props.class} data-row-grip="" aria-hidden="true">
      <svg class={ICON} viewBox="0 0 24 24" aria-hidden="true" data-icon="grip-vertical">
        <circle cx="9" cy="12" r="1" /><circle cx="9" cy="5" r="1" /><circle cx="9" cy="19" r="1" />
        <circle cx="15" cy="12" r="1" /><circle cx="15" cy="5" r="1" /><circle cx="15" cy="19" r="1" />
      </svg>
    </span>
  );
}

/** What a row that moves says it takes: Alt+↑ and Alt+↓. */
export const MOVE_KEYS = "Alt+ArrowUp Alt+ArrowDown";
