// The look of a link chip (LinkChip.tsx), as Tailwind class lists, every class written whole; apart
// from the component, so a look that only names a place's chips (dock/look.ts) loads no resolver.
// A chip is one box in a line of text and leaves the line its height (1.5 to 1.6): no block
// padding, a line height of 1.3, and it stands on the line by its words (`self-baseline`), never by
// its icon's bottom edge, a third of a line too high.

/** The chip's box, never wider than its line less the punctuation drawn with it (`--chip-glue`, state/chipGlue.ts). No size, weight or colour: `CHIP_TEXT` or `CHIP_LINK_TEXT`, then a state's. */
export const CHIP_BOX =
  "link-chip inline-flex max-inline-[calc(100%_-_var(--chip-glue,0px))] items-center gap-1 rounded-[4px] border px-[0.4rem] align-baseline no-underline leading-[1.3] whitespace-nowrap " +
  "focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent";
/** A chip among words (a message, a document, a card): a little smaller than them, a little heavier. */
export const CHIP_TEXT = "text-[0.92em] font-medium";
/** A chip a view placed as its `ui-link`: a link's weight, and its size there (ui/lib/Link.tsx's `sized`). */
export const CHIP_LINK_TEXT = {
  inherit: "font-normal text-[length:inherit]",
  standalone: "font-normal text-sm in-[.ui-text]:text-[length:inherit] in-[.ui-heading]:text-[length:inherit]",
} as const;

/** Resolved, or the shell's own (`show:`, `conversation:`): the accent's tint. */
export const CHIP_LIVE = "cursor-pointer border-accent-line bg-accent-soft text-accent-text hover:border-accent";
/** Resolved and quiet (a `ui-link`'s `emphasis: "low"`): muted, no fill or border until hovered. */
export const CHIP_QUIET = "cursor-pointer border-transparent bg-transparent text-muted hover:text-text hover:border-accent-line focus-visible:text-text";
/** Not resolved: waiting for its owner, or failed. Dashed and muted. */
export const CHIP_DEAD = "border-dashed border-border-strong bg-surface-2 text-muted";
/** A failed chip still leads somewhere (its owner's tab, the store): a link's pointer and hover. */
export const CHIP_DEAD_LINK = "cursor-pointer hover:border-accent";
/** A waiting chip leads nowhere yet. */
export const CHIP_WAITING = "cursor-default";

/** The chip's words: cut with an ellipsis where the chip ends, and what the chip stands on its line by. */
export const CHIP_TITLE = "min-inline-0 self-baseline truncate";
/** The chip's icon: a little under its text's size, so it never makes the chip taller than its words. */
export const CHIP_ICON = "block flex-none inline-[0.95em] block-[0.95em] fill-none stroke-current stroke-[1.75] [stroke-linecap:round] [stroke-linejoin:round]";

/** A chip and the punctuation written against it (state/chipGlue.ts): one run a line does not break. */
export const CHIP_GLUED = "whitespace-nowrap";

/**
 * The chips of a box filled with the accent (the person's bubble, dock/look.ts's MSG_USER), where
 * the accent's tint does not read: no fill; text, border and focus ring in the colour that reads on
 * the accent. Each rule names `.link-chip` under the box, so it outweighs the chip's own classes
 * in every state.
 */
export const CHIPS_ON_ACCENT =
  "[&_.link-chip]:border-on-accent/60 [&_.link-chip]:bg-transparent [&_.link-chip]:text-on-accent " +
  "[&_a.link-chip:hover]:border-on-accent [&_a.link-chip:hover]:bg-on-accent/15 [&_a.link-chip:hover]:text-on-accent " +
  "[&_.link-chip:focus-visible]:outline-on-accent";
