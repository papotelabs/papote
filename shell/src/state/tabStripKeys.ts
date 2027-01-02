// The workspace's tabs lend their moves to the keymap (wiki: App shell and workspace, the tabs).
// The commands are the shell's own (shellCommands.ts: Move up / down, left / right), in the
// `tab-strip` focus scope; the tabs rail (ui/frame/TabsRail.tsx) and the top bar's strip
// (HeaderTabs.tsx) each lend a move, with the list it moves, and both can be lent at once (the
// strip stays alive off the page at regular width). A command moves the tab that has the focus,
// through the move whose list holds that tab.

/** The focus scope of the tabs' list, the rail's or the strip's (`data-key-scope`); its id predates the rail. */
export const TAB_STRIP_SCOPE = "tab-strip";

type Mover = (segment: string, by: -1 | 1) => void;
interface Lent { move: Mover; list: () => HTMLElement | undefined }
const lent = new Set<Lent>();

/** A list lends its move, with the list element it moves; the returned function takes back that move only. */
export function lendTabMove(move: Mover, list: () => HTMLElement | undefined): () => void {
  const entry: Lent = { move, list };
  lent.add(entry);
  return () => { lent.delete(entry); };
}

/** Moves the focused tab one place; nothing when no lent list holds the focused tab. */
export function moveFocusedTab(by: -1 | 1): void {
  const focused = document.activeElement;
  const tab = focused instanceof HTMLElement ? focused.closest<HTMLElement>(`[data-key-scope="${TAB_STRIP_SCOPE}"] [data-key]`) : null;
  const segment = tab?.dataset.key;
  if (tab === null || segment === undefined) return;
  for (const entry of lent) {
    if (entry.list()?.contains(tab)) {
      entry.move(segment, by);
      return;
    }
  }
}
