// Go to the top, to the latest message (ScrollEnds.tsx): their strip under the messages.

import { cx } from "../lib/native";

/** The messages, then the buttons' strip under them. */
export const MESSAGES_FRAME = "relative flex min-block-0 flex-1 flex-col";
/**
 * The two buttons, side by side at the end of a slim strip of their own between the messages and
 * the composer, so they cover nothing; the strip is there only while the messages scroll.
 */
export const ENDS: Record<"shown" | "hidden", string> = {
  shown: "flex flex-none justify-end gap-1 px-4 py-[2px] @max-[26rem]/dock:px-3",
  hidden: "hidden",
};
/**
 * A button: a round tile, faded out when there is nowhere to go (never focusable then), and out of
 * the row, so the other one keeps the end rather than a gap where this one was.
 */
const END_BUTTON = cx(
  "rounded-full! border-border! bg-surface! hover:bg-surface-2!",
  "transition-[opacity,visibility] duration-150 motion-reduce:transition-none",
);
export const END: Record<"shown" | "hidden", string> = {
  shown: cx(END_BUTTON, "visible opacity-100"),
  hidden: cx(END_BUTTON, "invisible absolute! opacity-0"),
};
