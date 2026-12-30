// What the shell may add to a library component beyond its contract props (packages/plugin/src/
// components.ts): the DOM attributes that name, label or describe it (`id`, `aria-*`, `data-*`,
// `title`, `name`), a `ref`, and a `class` that only places it in its parent. Never its look: a
// component's classes, tones and sizes are the library's, so the shell and plugin views look the
// same. A plugin view never reaches these; the remote bridge passes its node's id as `data-node`.

import type { JSX } from "solid-js";
import type { Tone } from "@papote/plugin";

/** Attributes the library spreads onto the component's main element. */
export type Native<E extends HTMLElement, A extends JSX.HTMLAttributes<E> = JSX.HTMLAttributes<E>> = Omit<
  A,
  "class" | "classList" | "style" | "children" | "disabled" | "onClick" | "onInput" | "onChange" | "onSubmit" | "onClose" | "onSelect" | "onContextMenu" | "value" | "placeholder" | "label" | "type"
> & {
  /** Placement in the parent (a flex rule, a margin, a context hook): never colour or size. */
  class?: string;
  [data: `data-${string}`]: string | number | boolean | undefined;
};

/** `class` joined: the library's own classes, then the caller's placement class. */
export function classes(own: string, extra: string | undefined): string {
  return extra ? `${own} ${extra}` : own;
}

/** Class lists joined, the empty and absent ones left out (each list written whole: look.ts). */
export function cx(...lists: (string | false | null | undefined)[]): string {
  return lists.filter((l): l is string => typeof l === "string" && l !== "").join(" ");
}

/** A tone, `neutral` when absent. */
export function toneAttr(tone: Tone | undefined): Tone {
  return tone ?? "neutral";
}

/**
 * Whether a right-click began in an element inside the row that declares a menu of its own
 * (`contextMenu`, a pill or a tag): that menu answers, the row's does not.
 */
export function inOwnMenu(e: Event & { currentTarget: EventTarget | null }): boolean {
  const row = e.currentTarget;
  if (!(e.target instanceof Element) || !(row instanceof Element)) return false;
  const own = e.target.closest("[data-context-menu]");
  return own !== null && own !== row && row.contains(own);
}

/**
 * Whether an event began in a control of its own inside a row (a field, a button, a link, or a
 * pointer-only control marked `data-control`): the control's, not the row's.
 */
export function inControl(e: Event): boolean {
  return e.target instanceof Element && e.target.closest("input, textarea, select, button, a, [data-control]") !== null;
}
