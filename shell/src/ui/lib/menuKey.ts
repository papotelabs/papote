// The keys that open a focused element's right-click menu, as a right-click would: the Menu key
// and Shift+F10 (wiki: Remote rendering, "Menus, keys and focus").

export function isMenuKey(e: KeyboardEvent): boolean {
  return e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey);
}
