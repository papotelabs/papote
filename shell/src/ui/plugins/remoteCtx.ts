// What every drawn part of a view shares: its runtime, the elements drawn for its nodes (the
// anchors of menus, popovers and tooltips), and `bind`, which gives an element the opt-in
// events of "Menus, keys and focus" (wiki: Remote rendering): `key` for the node's `keys`,
// `focus` and `blur`, and `contextmenu`. Each is sent only when the view listens to it, so no
// key and no focus change crosses to the worker unless asked.

import { createStore } from "solid-js/store";
import { createContext, onCleanup, type Accessor, type JSX } from "solid-js";
import type { ClosePayload } from "@papote/plugin";
import { ANCHOR_PATTERN, componentSpec, isKeepName, isSharedProp, textOf } from "../../plugins/components";
import { normalizePlace } from "../../plugins/contributions";
import { matchKeys, modsOf, onMac } from "../../plugins/keys";
import { menuContextOf, openShellMenu } from "../../state/shellMenu";
import type { ViewRuntime } from "../../plugins/runtime";
import type { ElementNode } from "../../plugins/tree";
import { isMenuKey } from "../lib/menuKey";
import { isTextField } from "../lib/textMenu";

/**
 * Whether a labelled `ui-panel` of this view frames what is drawn here: a lent view in a `ui-slot`
 * under it is then not a region of its own (plugins/viewLabel.ts). Each view starts unframed.
 */
export const FramedContext = createContext<Accessor<boolean>>(() => false);

/** The drawing of one `ui-*` tag. */
export type Part = (props: { node: ElementNode; ctx: Ctx }) => JSX.Element;

export interface Ctx {
  rt: ViewRuntime;
  /**
   * Added to a `ui-heading`'s level: 0 in a tab (level 1 is the page's h1), 2 in a card, what its
   * owner's node says in a `ui-slot` (plugins/slotHeading.ts). Read where it is drawn: it may change.
   */
  readonly headingOffset: number;
  /** The view's root element: `contextmenu` and a menu's `at` count from its top-left corner. */
  root: () => HTMLElement | undefined;
  /** The element drawn for a node, by its id; reactive. */
  el: (id: string) => HTMLElement | undefined;
  setEl: (id: string, el: HTMLElement | undefined) => void;
  /** A unique prefix for the DOM ids this view's parts make (`aria-describedby`…). */
  domId: string;
  /** Whose view it is: a node's `menu` opens that plugin's place, its block first. */
  workspace: string;
  plugin: string;
  /** `"<slot>:<id>"` of where the view is mounted, from the shell's props, never the worker: what `ui-browser` streams for. */
  view: string;
}

let views = 0;

export function createCtx(
  rt: ViewRuntime,
  headingOffset: number | Accessor<number>,
  root: () => HTMLElement | undefined,
  owner: { workspace: string; plugin: string; view?: string },
): Ctx {
  const [els, setEls] = createStore<Record<string, HTMLElement | undefined>>({});
  views += 1;
  return {
    rt,
    // An accessor is read at each drawing, so a slot whose owner changes the offset draws again.
    get headingOffset() { return typeof headingOffset === "number" ? headingOffset : headingOffset(); },
    root,
    el: (id) => els[id],
    setEl: (id, el) => { setEls(id, el); },
    domId: `view${views}`,
    workspace: owner.workspace,
    plugin: owner.plugin,
    view: owner.view ?? "",
  };
}

/**
 * Opens the shell's `shell.menu` for a node whose props name a `menu` place (with its
 * `menuContext`), at a point of the window; answers false when the node names none, so the
 * caller tells the view (`contextmenu`) instead.
 */
export function openNodeMenu(ctx: Ctx, props: Record<string, unknown>, at: { x: number; y: number }, from: HTMLElement | null): boolean {
  const place = textOf(props.menu);
  if (place === "") return false;
  openShellMenu({
    workspace: ctx.workspace,
    place: normalizePlace(ctx.plugin, place),
    context: menuContextOf(props.menuContext),
    owner: ctx.plugin,
    at,
    returnFocus: from,
  });
  return true;
}

/** Where a menu opened by the Menu key or Shift+F10 goes: below the focused element, in window pixels. */
export function belowOf(target: EventTarget | null): { x: number; y: number } {
  const r = target instanceof Element ? target.getBoundingClientRect() : null;
  return { x: r?.left ?? 0, y: r?.bottom ?? 0 };
}

/**
 * A node's `scope` prop as the keymap's `data-key-scope`: `<plugin>.<name>` with the view's own
 * plugin as prefix (`files.explorer`), so a view never claims the core's scopes or another
 * plugin's; undefined for anything else.
 */
export function scopeOf(ctx: Ctx, value: unknown): string | undefined {
  const scope = textOf(value);
  const prefix = `${ctx.plugin}.`;
  return scope.startsWith(prefix) && /^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/.test(scope.slice(prefix.length)) ? scope : undefined;
}

/**
 * A node's shared `anchor` prop as the element's `data-anchor`: `<plugin>.<anchor>`, the view's
 * own plugin first, so a view never marks a place under another's name (wiki: Show links);
 * undefined for none, one the contract refuses (`ANCHOR_PATTERN`), or a tag whose own `anchor`
 * means something else (`ui-popover`, `ui-menu`).
 */
export function anchorOf(plugin: string, tag: string, value: unknown): string | undefined {
  const spec = componentSpec(tag);
  if (!spec || !isSharedProp(spec, "anchor")) return undefined;
  return typeof value === "string" && ANCHOR_PATTERN.test(value) ? `${plugin}.${value}` : undefined;
}

/**
 * A node's shared `keep` prop, for the part that honours it (ui/lib/useKept.ts): its name, or
 * undefined for none or one the contract refuses. Each part passes it to its own component only,
 * never as a context: what is drawn inside a kept element must not inherit its name.
 */
export function keepOf(node: ElementNode): string | undefined {
  const spec = componentSpec(node.tag);
  const value = node.props.keep;
  return spec && isSharedProp(spec, "keep") && isKeepName(value) ? value : undefined;
}

/** A boolean prop: `true` (or the text `"true"`). */
export const flag = (value: unknown): boolean => value === true || value === "true";

/** A point of the window as the view counts it: from its root's top-left corner. */
export function viewPoint(ctx: Ctx, x: number, y: number): { x: number; y: number } {
  const r = ctx.root()?.getBoundingClientRect();
  return { x: Math.round(x - (r?.left ?? 0)), y: Math.round(y - (r?.top ?? 0)) };
}

/** Sends `contextmenu` for a press of the Menu key or Shift+F10 on `target`: below it. */
export function keyMenuPoint(ctx: Ctx, target: EventTarget | null): { x: number; y: number } {
  const r = target instanceof Element ? target.getBoundingClientRect() : null;
  return viewPoint(ctx, r?.left ?? 0, r?.bottom ?? 0);
}

/**
 * Whether a right-click or the Menu key on `target` is in a text field or an editable region
 * inside `el` but not `el` itself: a node around a field (a `ui-stack` listening to
 * `contextmenu`, or naming a `menu`) leaves it to the shell's edit menu; a `ui-text-field`
 * that listens still gets its own.
 */
export function inInnerField(el: HTMLElement, target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  const field = target.closest("input, textarea, [contenteditable]");
  if (field === null || field === el || !el.contains(field)) return false;
  return isTextField(field) || (field instanceof HTMLElement && field.isContentEditable);
}

/** Closes overlay `id` in the tree at once and tells the view why. */
export function closeOverlay(ctx: Ctx, id: string, reason: ClosePayload["reason"]): void {
  ctx.rt.tree.local(id, "open", false);
  ctx.rt.event(id, "close", { reason });
}

/**
 * Registers `el` as node `id`'s element (until it goes) and gives it the node's opt-in events.
 * Call it from the element's `ref`. Whether the view listens is read at each event, so a node
 * that starts listening later is heard. `keyDetail` adds to a `key` event's payload what the
 * keys were pressed on (a tab strip: the focused tab's `key`).
 */
export function bind(el: HTMLElement, id: string, ctx: Ctx, keyDetail?: (target: EventTarget | null) => Record<string, unknown>): void {
  ctx.setEl(id, el);
  onCleanup(() => { if (ctx.el(id) === el) ctx.setEl(id, undefined); });
  const listens = (name: string) => ctx.rt.tree.listens(id, name);
  const mac = onMac();

  const props = () => {
    const node = ctx.rt.tree.nodes[id];
    return node?.kind === "element" ? node.props : {};
  };
  el.addEventListener("keydown", (e) => {
    if (e.defaultPrevented) return;
    if (isMenuKey(e) && inInnerField(el, e.target)) return;
    if (isMenuKey(e) && openNodeMenu(ctx, props(), belowOf(e.target), e.target instanceof HTMLElement ? e.target : null)) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (isMenuKey(e) && listens("contextmenu")) {
      e.preventDefault();
      e.stopPropagation();
      ctx.rt.event(id, "contextmenu", { ...keyMenuPoint(ctx, e.target), via: "key" });
      return;
    }
    if (!listens("key")) return;
    // A button disabled while it kept focus (heldDisabled.ts): its shortcuts are a press too.
    if (el.getAttribute("aria-disabled") === "true") return;
    const node = ctx.rt.tree.nodes[id];
    const name = node?.kind === "element" ? matchKeys(node.props.keys, e, mac) : null;
    if (name === null) return;
    e.preventDefault();
    e.stopPropagation();
    ctx.rt.event(id, "key", { ...keyDetail?.(e.target), name, mods: modsOf(e) });
  });
  el.addEventListener("contextmenu", (e) => {
    if (e.defaultPrevented || inInnerField(el, e.target)) return;
    const from = e.target instanceof HTMLElement ? e.target : null;
    if (openNodeMenu(ctx, props(), { x: e.clientX, y: e.clientY }, from)) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (!listens("contextmenu")) return;
    e.preventDefault();
    e.stopPropagation();
    ctx.rt.event(id, "contextmenu", { ...viewPoint(ctx, e.clientX, e.clientY), via: "mouse" });
  });
  // Sent when focus crosses the node's edge, not on each move inside it.
  el.addEventListener("focusin", (e) => {
    if (e.relatedTarget instanceof Node && el.contains(e.relatedTarget)) return;
    if (listens("focus")) ctx.rt.event(id, "focus", {});
  });
  el.addEventListener("focusout", (e) => {
    if (e.relatedTarget instanceof Node && el.contains(e.relatedTarget)) return;
    if (listens("blur")) ctx.rt.event(id, "blur", {});
  });
}
