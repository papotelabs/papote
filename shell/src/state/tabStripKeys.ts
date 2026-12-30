// The workspace's tabs lend their moves to the keymap (wiki: App shell and workspace, the tabs).
// The commands are the shell's own (shellCommands.ts: Move up / down, left / right), in the
// `tab-strip` focus scope; the tabs rail (ui/frame/TabsRail.tsx), or at compact width the top
// bar's strip (HeaderTabs.tsx), lends the move while it is drawn, and a command moves the tab
// that has the focus.

/** The focus scope of the tabs' list, the rail's or the strip's (`data-key-scope`); its id predates the rail. */
export const TAB_STRIP_SCOPE = "tab-strip";

type Mover = (segment: string, by: -1 | 1) => void;
let mover: Mover | null = null;

/** The strip lends its move; the returned function takes it back. */
export function lendTabMove(move: Mover): () => void {
  mover = move;
  return () => { if (mover === move) mover = null; };
}

/** Moves the focused header tab one place; nothing when no tab of the strip has the focus. */
export function moveFocusedTab(by: -1 | 1): void {
  const focused = document.activeElement;
  const tab = focused instanceof HTMLElement ? focused.closest<HTMLElement>(`[data-key-scope="${TAB_STRIP_SCOPE}"] [data-key]`) : null;
  const segment = tab?.dataset.key;
  if (segment !== undefined && mover !== null) mover(segment, by);
}
