// How deep a lent view's headings start (a `ui-slot`'s `headingOffset`): the slot's owner says it
// on its own node, since it knows the heading its slot sits under (a Dashboard panel's title, an
// `h3`: with 2, the lent view's level 2 is an `h4`, and so are its empty and error states' titles).
// The lent view never reads or sets it: the shell reads the owner's tree only. Pure, so the rule
// is tested without a page.

import { SLOT_HEADING_OFFSET_MAX } from "@papote/plugin";

/** A `ui-slot`'s `headingOffset` as its node gave it: an integer, kept within 0 and the most; 0 for anything else. */
export function slotHeadingOffsetOf(value: unknown): number {
  if (typeof value !== "number" || !Number.isInteger(value)) return 0;
  return Math.min(SLOT_HEADING_OFFSET_MAX, Math.max(0, value));
}

/**
 * The offset of the view lent in a slot: what the owner's node says, on top of the owner's own
 * (a slot in a view that is itself shifted stays under it), at most the most.
 */
export function lentHeadingOffset(owner: number, value: unknown): number {
  return Math.min(SLOT_HEADING_OFFSET_MAX, slotHeadingOffsetOf(owner) + slotHeadingOffsetOf(value));
}

/** A view's own offset where no slot says one: 2 in a conversation card (under the card's title), 0 elsewhere. */
export function viewHeadingOffset(slot: string, given: number | undefined): number {
  if (given !== undefined) return slotHeadingOffsetOf(given);
  return slot === "conversation.card" ? 2 : 0;
}
