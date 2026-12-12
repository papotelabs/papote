// What the inline rename of a tab does with a key or a leave (TabRename.tsx), kept apart from the
// drawing so it can be tested without a page.

/** The longest name a rename field takes when the caller gives no `maxLength`. */
export const RENAME_MAX = 256;

/** How a rename ends: the new name, or a cancel (Escape, an empty or unchanged name). */
export type RenameEnd = { kind: "commit"; value: string } | { kind: "cancel" };

/** The end of a rename from the text typed: trimmed, and a cancel when empty or unchanged. */
export function renameEnd(typed: string, was: string): RenameEnd {
  const value = typed.trim();
  return value === "" || value === was ? { kind: "cancel" } : { kind: "commit", value };
}

/**
 * Whether a key pressed in the rename field stays in it: every key without Ctrl, Alt or Meta
 * (letters, Delete, arrows, Home, End, Enter, Escape) but the function keys, so the strip's own
 * keys and a view's `keys` are not pressed while typing, and the app's shortcuts still are.
 */
export function fieldKeepsKey(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey">): boolean {
  return !e.ctrlKey && !e.altKey && !e.metaKey && !/^F\d{1,2}$/.test(e.key);
}
