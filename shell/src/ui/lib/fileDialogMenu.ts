// The file dialog's right-click items (FileDialog.tsx): Open on an entry or a crumb, Go to this
// path on the path field | Copy path | Show hidden files, checkable. Every item is an action the
// dialog already has (a double click, Enter in the path field, the switch).

import { SEPARATOR, type MenuEntry } from "./contextMenu";
import { ft } from "./fileStrings";
import { copyText } from "./textMenu";

export interface FileMenuFacts {
  /** What Open opens: an entry (a folder entered, a file chosen) or a crumb; null for none. */
  open: { disabled: boolean } | null;
  /** The path field's text, for Go to this path; null off the field. */
  typed: string | null;
  /** The path Copy path copies: the entry's, the crumb's, else the folder listed; "" for none (the top). */
  path: string;
  hidden: boolean;
}

export interface FileMenuOps {
  open: () => void;
  go: () => void;
  setHidden: (on: boolean) => void;
}

export function fileDialogEntries(f: FileMenuFacts, ops: FileMenuOps): MenuEntry[] {
  const own: MenuEntry[] = [];
  if (f.open) own.push({ id: "file-dialog.open", label: ft("menu.open"), disabled: f.open.disabled, run: ops.open });
  if (f.typed !== null) own.push({ id: "file-dialog.go", label: ft("dialog.go"), disabled: f.typed.trim() === "", run: ops.go });
  return [
    ...own,
    SEPARATOR,
    ...(f.path === "" ? [] : [{ id: "file-dialog.copy-path", label: ft("menu.copyPath"), icon: "copy", run: () => { void copyText(f.path); } }]),
    SEPARATOR,
    { id: "file-dialog.hidden", label: ft("dialog.hidden"), checked: f.hidden, run: () => { ops.setHidden(!f.hidden); } },
  ];
}
