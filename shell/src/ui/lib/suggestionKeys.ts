// The keys of a text field's suggestion popup (Suggestions.tsx), apart from its drawing so tests
// read them without a DOM.

/** What a key pressed in the field does to its open suggestions. */
export type SuggestionKeyAction = { kind: "move"; to: number } | { kind: "pick"; index: number } | { kind: "close" } | null;

/**
 * What `key` does with `count` suggestions shown and item `active` active (-1: none): the arrows
 * move, wrapping; Enter chooses the active item (none: the field's own Enter, its submit);
 * Escape closes. Anything else is the field's.
 */
export function suggestionKey(key: string, count: number, active: number): SuggestionKeyAction {
  if (count === 0) return null;
  switch (key) {
    case "ArrowDown":
      return { kind: "move", to: active < 0 || active >= count - 1 ? 0 : active + 1 };
    case "ArrowUp":
      return { kind: "move", to: active <= 0 || active >= count ? count - 1 : active - 1 };
    case "Enter":
      return active >= 0 && active < count ? { kind: "pick", index: active } : null;
    case "Escape":
      return { kind: "close" };
    default:
      return null;
  }
}

/**
 * Whether Escape in a text field is the field's own rather than its overlay's: its suggestions are
 * open (Escape closes them), or it is a `search` field with text (Escape empties it).
 */
export function fieldTakesEscape(field: { suggestions: boolean; search: boolean; value: string }): boolean {
  return field.suggestions || (field.search && field.value !== "");
}

/** The id of item `index` of the list `listId`. */
export const suggestionId = (listId: string, index: number) => `${listId}-${index}`;
