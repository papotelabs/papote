// The shell's own items of a pane head's `shell.menu` (Panes.tsx), before the plugins' blocks:
// Collapse (a right pane, as its Collapse to the bar button) and Close pane (the tab's column
// closed, as a press on its open rail button; a right pane gives its place back to the
// conversations).

import type { ShellMenuItem } from "../../state/shellMenu";

const EN = {
  collapse: "Collapse to the bar",
  close: "Close pane",
} as const;

export function paneHeadItems(ops: { collapse: (() => void) | null; close: () => void }): ShellMenuItem[] {
  const items: ShellMenuItem[] = [];
  if (ops.collapse) items.push({ id: "pane-collapse", label: EN.collapse, icon: "arrow-right-to-line", run: ops.collapse });
  items.push({ id: "pane-close", label: EN.close, icon: "x", run: ops.close });
  return items;
}
