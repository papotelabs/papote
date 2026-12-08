// The WebView's spelling suggestions in the shell's right-click menu (wiki: UI component
// guidelines › Right-click menus; papote-app's native_menu.rs). Only the WebView knows a misspelled
// word's suggestions, and it tells them only to the desktop app, for a right-click the page did not
// stop. So, once the app said its hook is in place (`native_menu_ready`), a mouse right-click in a
// field or an editable region is let through (contextMenuListener.ts): the app holds the WebView's
// menu and sends its spelling items as the `native-menu` event; the shell's menu opens with them
// first, and the app is told what was chosen (`native_menu_pick`), which the WebView runs: it
// replaces the word, or adds it to the dictionary. When the event does not come in time, the menu
// opens without them. In a browser, or before the answer, nothing is let through.

import type { NativeItem } from "@bindings/NativeItem";
import type { NativeMenu } from "@bindings/NativeMenu";
import type { TauriBridge } from "../../state/tauriBridge";
import type { MenuEntry } from "./contextMenu";

export const NATIVE_MENU_EVENT = "native-menu";

/** How long a right-click let through waits for the app's items before the menu opens without. */
export const NATIVE_WAIT_MS = 400;

/**
 * How long an answer is still expected for a right-click whose menu opened without it: past this,
 * the app is taken never to answer it (an event lost), so a later answer is not counted as its.
 */
const OWED_MS = 5000;

/** What the shell's menu adds for a right-click let through: its entries, and `done` when it closes. */
export interface NativeSpelling {
  entries: MenuEntry[];
  /** The menu closed: the app is told the item chosen, or none. Once; later calls do nothing. */
  done: () => void;
}

/** The event's payload, read defensively: anything malformed is null. */
export function nativeMenuOf(value: unknown): NativeMenu | null {
  if (typeof value !== "object" || value === null) return null;
  const { id, items } = value as Record<string, unknown>;
  if (typeof id !== "number" || !Number.isInteger(id) || id < 0 || !Array.isArray(items)) return null;
  const read: NativeItem[] = [];
  for (const item of items as unknown[]) {
    if (typeof item !== "object" || item === null) continue;
    const { command, label, enabled } = item as Record<string, unknown>;
    if (typeof command !== "number" || typeof label !== "string" || label.trim() === "") continue;
    read.push({ command, label, enabled: enabled !== false });
  }
  return { id, items: read };
}

/** The spelling items as menu entries: choosing one calls `choose` with its command. */
export function spellingEntries(items: readonly NativeItem[], choose: (command: number) => void): MenuEntry[] {
  return items.map((item, i) => ({
    id: `spelling.${String(i)}`,
    label: item.label,
    disabled: !item.enabled,
    run: () => { choose(item.command); },
  }));
}

/** Whether a right-click on `target` lands in a field or an editable region, where spelling is checked. */
export function inEditableText(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  if (target instanceof HTMLElement && target.isContentEditable) return true;
  const field = target.closest("input, textarea");
  if (field instanceof HTMLTextAreaElement) return true;
  return field instanceof HTMLInputElement && (field.type === "text" || field.type === "search" || field.type === "");
}

/** What contextMenuListener.ts asks of the native menus. */
export interface NativeMenus {
  /** Whether a mouse right-click on `target` goes through to the WebView. */
  wants: (target: EventTarget | null) => boolean;
  /** After one went through: `open` runs once, with the app's items, or null when none came in time. */
  expect: (open: (spelling: NativeSpelling | null) => void) => void;
}

export interface NativeMenuDeps {
  bridge: () => Promise<TauriBridge>;
  /** Whether a target is editable text; `inEditableText` if left out. */
  editable?: (target: EventTarget | null) => boolean;
  wait?: number;
  setTimer?: (f: () => void, ms: number) => unknown;
  clearTimer?: (t: unknown) => void;
  now?: () => number;
}

/** A right-click let through, owed one answer of the app; `open` until its menu opened. */
interface Owed {
  open: ((s: NativeSpelling | null) => void) | null;
  timer: unknown;
  at: number;
}

/** The native menus' state: asks the app whether its hook is in place, and hears its event. */
export function createNativeMenus(deps: NativeMenuDeps): NativeMenus & { start: () => Promise<void> } {
  const wait = deps.wait ?? NATIVE_WAIT_MS;
  const setTimer = deps.setTimer ?? ((f: () => void, ms: number) => setTimeout(f, ms));
  const clearTimer = deps.clearTimer ?? ((t: unknown) => { clearTimeout(t as ReturnType<typeof setTimeout>); });
  let bridge: TauriBridge | null = null;
  let ready = false;
  const now = deps.now ?? Date.now;
  // The app answers each right-click let through once, in order: the first answer is the first
  // right-click's, even when a second one came before it and opened the first menu without it.
  const owed: Owed[] = [];

  const pick = (id: number, command: number | null) => {
    if (!bridge || id === 0) return;
    bridge.invoke<null>("native_menu_pick", { id, command }).catch((error: unknown) => {
      console.error("The spelling suggestion could not be applied:", error);
    });
  };

  /** The right-click an answer is for: the oldest owed, one whose menu opened long ago dropped. */
  const ownerOfAnswer = (): Owed | undefined => {
    while (owed.length > 1) {
      const first = owed[0];
      if (first?.open !== null || now() - first.at <= OWED_MS) break;
      owed.shift();
    }
    return owed.shift();
  };

  const arrive = (payload: unknown) => {
    const menu = nativeMenuOf(payload);
    const owner = ownerOfAnswer();
    const open = owner?.open ?? null;
    if (owner) {
      clearTimer(owner.timer);
      owner.open = null;
    }
    if (!menu) {
      open?.(null);
      return;
    }
    if (!open) {
      // Came too late: its menu opened without it already. The WebView is let go.
      pick(menu.id, null);
      return;
    }
    if (menu.id === 0) {
      open(null);
      return;
    }
    let chosen: number | null = null;
    let sent = false;
    open({
      entries: spellingEntries(menu.items, (command) => { chosen = command; }),
      done: () => {
        if (sent) return;
        sent = true;
        // After the menu gave the focus back to the field: the WebView edits the focused one.
        setTimer(() => { pick(menu.id, chosen); }, 0);
      },
    });
  };

  return {
    wants: (target) => ready && (deps.editable ?? inEditableText)(target),
    expect: (open) => {
      // A menu still waiting opens without its items: this right-click replaces it. Its answer
      // stays owed, so it is let go when it comes rather than filling this menu.
      for (const o of owed) {
        const late = o.open;
        if (!late) continue;
        clearTimer(o.timer);
        o.open = null;
        late(null);
      }
      const me: Owed = { open, timer: null, at: now() };
      me.timer = setTimer(() => {
        const late = me.open;
        me.open = null;
        late?.(null);
      }, wait);
      owed.push(me);
    },
    start: async () => {
      try {
        bridge = await deps.bridge();
        await bridge.listen(NATIVE_MENU_EVENT, arrive);
        ready = (await bridge.invoke<unknown>("native_menu_ready")) === true;
      } catch (error: unknown) {
        // An app without the hook (or a refused command): the menu has no spelling items.
        ready = false;
        console.warn("The spelling suggestions are not available in the right-click menu:", error);
      }
    },
  };
}
