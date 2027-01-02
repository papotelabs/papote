// Explain's button: a small "?" drawn inside the row of the card or tool call it explains (a
// settled card's line, a card's title row, a step), muted until hovered, focused or open. Its
// block (ExplainBlock.tsx) opens under the card or step, so the button and the block share one
// control, made by the card or step. A card hands the control to its parts through a context:
// the first part that draws `ExplainHere` holds the button; when none does (a plugin's card), the
// frame draws it beside the card (CardView.tsx).

import { Show, createContext, createSignal, createUniqueId, onCleanup, untrack, useContext } from "solid-js";
import { explains } from "../state/explain";
import { keptRead, keptStore } from "../state/kept";
import { exs } from "../state/explainStrings";
import { IconButton } from "./lib";
import { cx } from "./lib/native";

/** One card's or call's Explain: whether its block is open, and who draws its button. */
export interface ExplainControl {
  /** The block's id, for the button's `aria-controls`. */
  readonly blockId: string;
  open: () => boolean;
  /** Opens the block and asks (the cache answers again without asking), or closes it. */
  press: () => void;
  hide: () => void;
  /** No part of the card draws the button: the frame draws it. */
  unplaced: () => boolean;
  /** Takes the button's place, for the owner's life; the first taker draws it. Answers whether it is this one. */
  claim: () => () => boolean;
}

/** The blocks left open, by `<conversation>/<cache key>` (a secret conversation's stay in memory). */
const EXPLAIN_OPEN = keptStore("frame.explain.open", false, keptRead.boolean, { scope: "conversation", max: 100 });

/**
 * The control of one Explain. `id` is the cache key (state/explain.ts `cardKey`, `toolCallKey`);
 * `text` builds the Markdown sent, only when the server is asked.
 */
export function createExplain(conversation: () => string, id: () => string, text: () => string): ExplainControl {
  const keptKey = () => `${conversation()}/${id()}`;
  // Open again as left only when its answer is kept too: a reload never asks the server by itself.
  const [open, setOpenNow] = createSignal(untrack(() => EXPLAIN_OPEN.get(keptKey()) && explains.get(conversation(), id())?.state === "done"));
  const setOpen = (value: boolean) => {
    setOpenNow(value);
    EXPLAIN_OPEN.set(keptKey(), value);
  };
  const [claims, setClaims] = createSignal<readonly number[]>([]);
  let next = 0;
  return {
    blockId: `explain-${createUniqueId()}`,
    open,
    press: () => {
      if (open()) {
        setOpen(false);
        return;
      }
      setOpen(true);
      void explains.explain(conversation(), id(), text);
    },
    hide: () => { setOpen(false); },
    unplaced: () => claims().length === 0,
    claim: () => {
      const mine = ++next;
      setClaims((all) => [...all, mine]);
      onCleanup(() => setClaims((all) => all.filter((c) => c !== mine)));
      return () => claims()[0] === mine;
    },
  };
}

/** Its placement in a thin line (a settled card's, a step's): as tall as the line's text, so the line keeps its height. */
export const EXPLAIN_IN_LINE = "-my-[0.3rem]";
/** Its placement in a card's title row. */
export const EXPLAIN_IN_ROW = "-my-1";

/** The "?" button. `class` places it in its row (a negative margin keeps a thin line thin). */
export function ExplainButton(props: { control: ExplainControl; class?: string }) {
  const name = () => (props.control.open() ? exs("button.hide") : exs("button.title"));
  return (
    <span
      class={cx("inline-flex flex-none opacity-55 hover:opacity-100 focus-within:opacity-100 has-[[aria-expanded=true]]:opacity-100", props.class)}
      data-explain=""
    >
      <IconButton
        size="small"
        icon="circle-help"
        label={name()}
        aria-expanded={props.control.open()}
        aria-controls={props.control.open() ? props.control.blockId : undefined}
        data-action="explain"
        onPress={() => { props.control.press(); }}
      />
    </span>
  );
}

/** The control of the card being drawn, for its parts (CardView.tsx provides it). */
export const ExplainContext = createContext<ExplainControl>();

/** Where a card's part puts the button: drawn when this is the card's first such place, nothing outside a card. */
export function ExplainHere(props: { class?: string }) {
  const control = useContext(ExplainContext);
  const mine = control?.claim();
  return (
    <Show when={mine?.() === true ? control : undefined}>
      {(c) => <ExplainButton control={c()} class={props.class} />}
    </Show>
  );
}
