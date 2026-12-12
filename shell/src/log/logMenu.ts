// The log's right-click menu (wiki: Log widget, "Selection and copy"; UI component guidelines,
// "6. Right-click menus"; mockup generic/log-runner.html `#lg-ctx`): Copy, Copy all (Copy 44 lines
// while filtered), Select all, Copy line, and over a link Open link and Copy link. Declared on the
// scroller with `contextMenu`; it opts out of the selection's default Copy, which would read the
// few rows drawn rather than the lines selected.

import { keyLabel, onMac } from "../plugins/keys";
import { SEPARATOR, type MenuEntry } from "../ui/lib/contextMenu";
import { t, tn } from "./strings";

export interface LogMenuFacts {
  /** Something is selected (the browser's selection in the log, Ctrl A, `select`). */
  selection: boolean;
  /** Lines shown while filtered, null without a filter. */
  shown: number | null;
  held: number;
  /** The line under the pointer (or the current line, for the Menu key), if any. */
  line: number | null;
  /** The link under the pointer, if any. */
  link: boolean;
  locale: string;
}

export interface LogMenuActions {
  copy: () => void;
  copyAll: () => void;
  selectAll: () => void;
  copyLine: () => void;
  openLink: () => void;
  copyLink: () => void;
}

export function logMenuEntries(f: LogMenuFacts, run: LogMenuActions, mac = onMac()): MenuEntry[] {
  const entries: MenuEntry[] = [
    { id: "log-copy", label: t("menu.copy"), icon: "copy", keys: keyLabel("Mod+C", mac), disabled: !f.selection, run: run.copy },
    { id: "log-copy-all", label: f.shown === null ? t("menu.copyAll") : tn("menu.copyShown", f.shown, f.locale), disabled: f.held === 0, run: run.copyAll },
    { id: "log-select-all", label: t("menu.selectAll"), keys: keyLabel("Mod+A", mac), disabled: f.held === 0, run: run.selectAll },
    { id: "log-copy-line", label: t("menu.copyLine"), disabled: f.line === null, run: run.copyLine },
  ];
  if (f.link) {
    entries.push(
      SEPARATOR,
      { id: "log-open-link", label: t("menu.openLink"), icon: "link", run: run.openLink },
      { id: "log-copy-link", label: t("menu.copyLink"), run: run.copyLink },
    );
  }
  return entries;
}
