// The shell's right-click menu (contextMenu.ts says the rules): what contextMenuListener.ts
// hands it, a right-click, the Menu key or Shift+F10 that no component took, opens the menu that
// answers for it (menuResolve.ts), or nothing. One at a time, at the pointer or below the focused
// element; focus goes back where it was when it closes. Mounted once, by App.tsx.

import { Show, createSignal, onCleanup, untrack } from "solid-js";
import { SEPARATOR, tidy, type MenuEntry } from "./contextMenu";
import { setMenuOpener } from "./contextMenuListener";
import { Menu } from "./Menu";
import { MenuEntries } from "./MenuEntries";
import { mt } from "./menuStrings";
import { resolveMenu } from "./menuResolve";

interface Open {
  entries: MenuEntry[];
  at: { x: number; y: number };
  near: HTMLElement | undefined;
  /** Applies the spelling item chosen, once the menu closed (spelling.ts). */
  done?: (() => void);
}

export function ContextMenuHost() {
  /** The last menu opened: kept while it closes, so it gives the focus back. */
  const [last, setLast] = createSignal<Open | null>(null);
  const [open, setOpen] = createSignal(false);

  onCleanup(
    setMenuOpener((target, via, at, spelling) => {
      // A right-click on an open menu does nothing more.
      if (target.closest("[data-overlay='menu']")) {
        spelling?.done();
        return;
      }
      const found = resolveMenu(target, via, at);
      // The word's spelling items (spelling.ts) first, as the WebView's own menu has them.
      const entries = spelling && spelling.entries.length > 0 ? tidy([...spelling.entries, SEPARATOR, ...found]) : found;
      if (entries.length === 0) {
        spelling?.done();
        return;
      }
      // A menu still open is replaced: its held right-click is let go.
      untrack(last)?.done?.();
      setLast({ entries, at, near: target instanceof HTMLElement ? target : target.parentElement ?? undefined, done: spelling?.done });
      setOpen(true);
    }),
  );

  return (
    <Show when={last()}>
      {(o) => (
        <Menu open={open()} at={o().at} near={o().near} label={mt("menu.label")} id="context-menu" selectionCopy={false} onClose={() => { setOpen(false); o().done?.(); }}>
          <MenuEntries entries={o().entries} />
        </Menu>
      )}
    </Show>
  );
}
