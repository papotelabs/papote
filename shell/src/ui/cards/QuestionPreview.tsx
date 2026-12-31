// An option's preview on the question card (`papote.ask`'s `preview`): an ASCII sketch or a code
// excerpt, drawn as it is written (monospace, preformatted, scrolled sideways when wide; never
// Markdown) under its own option. It shows for the option hovered, else the one focused, else the
// one chosen. Each stays in the page while hidden, so its option's radio or box is described by it
// (aria-describedby): a screen reader reads it with the focused option.

import { createSignal, type Accessor, type JSX } from "solid-js";
import { SCROLL_FOCUS } from "../lib/scrollFocus";
import { cw } from "./cardWords";

/** The sketch: the card's small text in mono, in a quiet frame, scrolling sideways rather than wrapping. */
export const PREVIEW = "m-0 min-inline-0 max-inline-full overflow-x-auto rounded-sm border border-border bg-surface-2 px-3 py-2 font-mono text-xs leading-[1.45] font-normal whitespace-pre text-text";

/** One option's preview; `shown` false keeps it in the page, hidden, for the description. */
export function OptionPreview(props: { id: string; option: string; text: string; shown: boolean }) {
  // Focusable so the keys scroll a wide sketch (hidden, it takes no focus); a named group, so the
  // focus landing on it says what it is (a bare `pre` may carry no name).
  return (
    <pre
      id={props.id}
      class={PREVIEW}
      hidden={!props.shown}
      role="group"
      aria-label={cw("question.preview", { option: props.option })}
      {...SCROLL_FOCUS}
      data-question-preview=""
      data-shown={props.shown ? "" : undefined}
    >
      {props.text}
    </pre>
  );
}

/** The value of the option an event happened in (its `data-value` frame inside `container`), or null. */
function valueIn(container: Element, target: EventTarget | null): string | null {
  if (!(target instanceof Element)) return null;
  const frame = target.closest<HTMLElement>("[data-value]");
  return frame !== null && container.contains(frame) ? (frame.dataset.value ?? null) : null;
}

export interface PreviewPointer {
  /** The option whose preview shows: hovered, else focused, else `chosen`. */
  showing: (chosen: string | null) => string | null;
  hovered: Accessor<string | null>;
  focused: Accessor<string | null>;
  /** The handlers for the element holding the options. */
  on: {
    onPointerMove: JSX.EventHandler<HTMLElement, PointerEvent>;
    onPointerLeave: JSX.EventHandler<HTMLElement, PointerEvent>;
    onFocusIn: JSX.EventHandler<HTMLElement, FocusEvent>;
    onFocusOut: JSX.EventHandler<HTMLElement, FocusEvent>;
  };
}

/**
 * Which option the pointer and the focus are on. Only a pointer that moves picks an option: a
 * preview opening moves the options under a still pointer, which must not open another one.
 */
export function createPreviewPointer(): PreviewPointer {
  const [hovered, setHovered] = createSignal<string | null>(null);
  const [focused, setFocused] = createSignal<string | null>(null);
  return {
    showing: (chosen) => hovered() ?? focused() ?? chosen,
    hovered,
    focused,
    on: {
      onPointerMove: (e) => {
        if (e.movementX === 0 && e.movementY === 0) return;
        setHovered(valueIn(e.currentTarget, e.target));
      },
      onPointerLeave: () => setHovered(null),
      onFocusIn: (e) => setFocused(valueIn(e.currentTarget, e.target)),
      onFocusOut: (e) => {
        const next = e.relatedTarget;
        if (!(next instanceof Node) || !e.currentTarget.contains(next)) setFocused(null);
      },
    },
  };
}
