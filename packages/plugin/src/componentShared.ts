// The types the components share: spacing, design props, keyed nodes and their events (see components.ts).

/* eslint-disable @typescript-eslint/no-generated-empty-object-type -- `Record<never, never>`: a node
   without events takes none, which is what `{}` means here. */

import type { Tone } from "./contract.js";

/** A step of the spacing scale. */
export type Gap = 0 | 1 | 2 | 3 | 4 | 5 | 6;
/**
 * The inset of a `ui-stack` or `ui-row`, in steps of the spacing scale (as `gap`): `pad` on all
 * sides, `padInline` (start and end) and `padBlock` (top and bottom) each overriding it on their
 * axis. None by default; any other value is none.
 */
export interface Inset { pad?: Gap; padInline?: Gap; padBlock?: Gap }
export type Align = "start" | "center" | "end";
/**
 * Where a row puts its items along its line: `start` (the default), `end`, or `between` (the first
 * at the start, the last at the end, the room left shared between them).
 */
export type Justify = "start" | "between" | "end";
export type Size = "small" | "large";
export type Emphasis = "low" | "high";

/** Design props most components share: no CSS crosses from a view. */
export interface Look {
  tone?: Tone;
  size?: Size;
  emphasis?: Emphasis;
}

/**
 * Keys a node asks for: `F2`, `Delete`, `Mod+Enter`, `Shift+F3` (`Mod` is Ctrl, ⌘ on macOS).
 * Only these, pressed with focus in the node or below, are sent as its `key` event; the shell
 * then keeps them from the page (the browser's own action does not run).
 */
export interface Keyed {
  keys?: string[];
}

/** The modifiers held, in a `key` event. */
export interface Mods {
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  meta: boolean;
}

/** `key`: one of the node's `keys`, as the view wrote it, and the modifiers held. */
export interface KeyPayload {
  name: string;
  mods: Mods;
}

/**
 * `key` on a `ui-tabs`: as on any node, with `key` the focused tab's own `key` (the tab the
 * keys were pressed on, which is not always the `current` one: arrows move focus without
 * selecting). Absent when focus is in the strip but on no tab.
 */
export interface TabsKeyPayload extends KeyPayload {
  key?: string;
}

/**
 * `contextmenu`: a right-click (`mouse`), or the Menu key or Shift+F10 (`key`). `x` and `y` are
 * CSS pixels from the view's top-left corner: give them to a `ui-menu`'s `at`. `key` is the
 * tab's on a `ui-tabs`.
 */
export interface ContextMenuPayload {
  key?: string;
  x: number;
  y: number;
  via: "mouse" | "key";
}

/** The events of a node that takes {@link Keyed}: each sent only if the view listens to it. */
export interface KeyEvents {
  key: KeyPayload;
  /** Focus came into the node (from outside it). */
  focus: Record<never, never>;
  /** Focus left the node. */
  blur: Record<never, never>;
  contextmenu: ContextMenuPayload;
}

/** Where a popover opens, against its anchor. */
export type Placement = "bottom-start" | "bottom-end" | "top-start" | "top-end" | "right-start" | "left-start";

/** Why an overlay closed: Escape, a press outside it, an item chosen, its close button. */
export interface ClosePayload {
  /** `navigate`: the address moved while it was open in a status item (the shell closes it). */
  reason: "escape" | "outside" | "select" | "button" | "navigate";
}

/** A `shell.menu` place opened on a node, with the facts of the item (`{ path, dir }`). `wandSlot`: the
 * wand the shell adds for the nearest enclosing `menu` (`ui-stack`, `ui-row`, list row) is drawn at the end
 * of this node, not of that one, whose right-click still covers all of it; on a `ui-page-header`, at the
 * end of its title row. Within one view; none: ignored. */
export interface MenuProps {
  menu?: string;
  menuContext?: Record<string, unknown>;
  wandSlot?: boolean;
}

/**
 * The props every component takes besides its own, listed once (componentSpecs.ts's
 * `SHARED_PROPS`), never in each component's entry.
 *
 * `anchor`: a place a person can be shown (wiki: Show links), letters, digits, `_` and `-`, 1 to
 * 64 characters (`ANCHOR_PATTERN`); anything else is refused with `bad-prop`. The shell marks the
 * component's root element `data-anchor="<plugin>.<anchor>"`, so a `show:` link that
 * `papote.find_place` gives for a place the plugin declares rings it; the plugin's own id comes
 * first, so a view can only mark under its own name. A rich widget or a `ui-frame` carries the
 * mark on its host element only. Unique within the view: the first drawn is the one rung. A tag
 * with its own `anchor` (`ui-popover`, `ui-menu`: the node they open at) keeps that meaning: an
 * overlay is drawn only while open, so it is shown by its opener.
 */
export interface SharedProps {
  anchor?: string;
}

/**
 * `scope`: marks the node as a focus scope, `<plugin>.<name>` (`files.explorer`), that the
 * plugin's `shell.command` keys may name; a scope with another plugin's prefix is ignored.
 */
export interface Scoped {
  scope?: string;
}
