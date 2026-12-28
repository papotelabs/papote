// The suggestion popup of a text field (wiki: Remote rendering, "Text fields: the shell owns the
// value"): a listbox under the field, drawn in the overlay layer, that never takes focus. The
// field stays a combobox (`role`, `aria-controls`, `aria-activedescendant` on it) and keeps
// typing; `suggestionKey` reads its keys: ↓ ↑ move the active item, Enter chooses it, Escape
// closes. A press on an item chooses it without taking focus from the field.

import { For, Show, createSignal } from "solid-js";
import { Portal } from "solid-js/web";
import { fill, pluralForm } from "../../state/catalog";
import { FOCUS_INSET, OVERLAY, PANEL, TOUCH } from "./look";
import { cx } from "./native";
import { boxOf, layerFor, usePosition } from "./overlay";
import { suggestionId } from "./suggestionKeys";

const EN = {
  list: "Suggestions for {field}",
  "count.one": "{count} suggestion",
  "count.other": "{count} suggestions",
} as const;

const LIST = cx(
  OVERLAY,
  "ui-suggestions flex flex-col gap-px max-inline-[min(26rem,calc(100vw-16px))] max-block-[min(20rem,calc(100vh-16px))] overflow-y-auto p-1 border-border-strong",
  PANEL,
);
const ITEM = cx(
  "ui-suggestion flex cursor-pointer items-baseline gap-2 rounded-sm px-2 py-[0.35rem] text-start text-sm text-text",
  "hover:bg-surface-2 aria-selected:bg-accent-soft aria-selected:text-accent-text",
  FOCUS_INSET,
  TOUCH,
);
const ITEM_LABEL = "flex-1 min-inline-0 truncate";
const ITEM_DETAIL = "flex-none max-inline-[50%] truncate text-xs text-muted";

export interface SuggestionItem {
  value: string;
  label: string;
  detail?: string;
}

export interface SuggestionsProps {
  /** The list's DOM id, which the field's `aria-controls` names. */
  id: string;
  /** The field the list hangs under. */
  anchor: HTMLElement | undefined;
  open: boolean;
  items: readonly SuggestionItem[];
  /** The active item's index; -1 for none. */
  active: number;
  /** The field's name, for the list's. */
  field: string;
  onPick: (index: number) => void;
  onHover: (index: number) => void;
}

export function Suggestions(props: SuggestionsProps) {
  const [panel, setPanel] = createSignal<HTMLElement>();
  const open = () => props.open && props.items.length > 0 && props.anchor !== undefined;
  const pos = usePosition(open, panel, () => boxOf(props.anchor), () => "bottom-start", 2);
  const count = () => props.items.length;
  return (
    <>
      <Show when={open()}>
        <Portal mount={layerFor(props.anchor)}>
          <div
            ref={setPanel}
            id={props.id}
            class={LIST}
            role="listbox"
            aria-label={fill(EN.list, { field: props.field })}
            data-overlay="suggestions"
            // Placed under the field and at least as wide: geometry, as every overlay's (overlay.ts).
            style={{
              left: `${pos()?.left ?? 0}px`,
              top: `${pos()?.top ?? 0}px`,
              "min-inline-size": `${props.anchor?.offsetWidth ?? 0}px`,
              opacity: pos() ? 1 : 0,
            }}
          >
            <For each={props.items}>
              {(item, index) => (
                <div
                  id={suggestionId(props.id, index())}
                  class={ITEM}
                  role="option"
                  tabIndex={-1}
                  aria-selected={index() === props.active}
                  data-suggestion={item.value}
                  // The field keeps focus: a press chooses, it does not blur.
                  onPointerDown={(e) => { e.preventDefault(); }}
                  onPointerMove={() => { if (index() !== props.active) props.onHover(index()); }}
                  onClick={() => { props.onPick(index()); }}
                >
                  <span class={ITEM_LABEL}>{item.label}</span>
                  <Show when={item.detail}>{(d) => <span class={ITEM_DETAIL}>{d()}</span>}</Show>
                </div>
              )}
            </For>
          </div>
        </Portal>
      </Show>
      {/* Says how many came, as the field keeps focus; there from the start, as a live region must be. */}
      <span class="sr-only" role="status" aria-live="polite">
        {open() ? fill(EN[`count.${pluralForm(count())}`], { count: count() }) : ""}
      </span>
    </>
  );
}
