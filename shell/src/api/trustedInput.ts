// The person's own input, as the browser really dispatched it: recorded from boot (guard.ts imports
// this module before any plugin code can run in the window), with the browser's functions taken here,
// so page code of a power plugin can neither fake a record nor read it falsely.
//
// - Every event of the kinds below that reaches the window with `isTrusted` goes into a private set:
//   a handler handed an object that is not in it (`btn.$$click({ isTrusted: true, ... })`, a
//   script's `dispatchEvent`) was not handed the person's press.
// - The person's gestures (a pointer, a key, a click) note when and where they landed. Events a
//   script can make the browser fire as trusted (a `change` after `checkbox.click()`, a `submit` after
//   `requestSubmit()`, an `input` after `execCommand`) count only after such a gesture, in the same
//   place; and nothing the browser fires while a script's own event is being dispatched (a label's
//   forwarded click) is recorded at all.
// - `personPressedFor` is what the connection asks before it sends what widens approval
//   (approvalSends.ts): a press it did not see refuses the request, whoever calls the handlers.
//
// A guard, not a wall: code that shares the window can still wait for the person's own press in the
// same place and act in its wake. It cannot act without one.

import { apply } from "./bootNative";
import { pluginCodeRan } from "../state/pageViews";

/**
 * Where the person's presses answer for them: Settings, dialogs, cards, menus, the palette, toasts,
 * the bell, the agent panel, and the consent layer's host (ui/consent/ConsentLayer.tsx): the window
 * sees a press inside its closed root as one on the host, so the host itself is the zone.
 */
export const PRESS_ZONES =
  '#settings, [data-dialog], [data-card], [data-palette], [role="menu"], [data-toasts], [data-review-setup], [data-press-zone], [data-papote-consent]';
/** A plugin's page view in the window: what is pressed there is the plugin's, not the shell's. */
export const PLUGIN_VIEW = '[data-view-runtime="page"]';
/** How long a gesture stands for what follows it: an `input`, a `change`, a request it leads to. */
export const PRESS_WINDOW_MS = 5000;

/** Made by the person only: the browser never fires one of these as trusted for a script. */
const GESTURES: ReadonlySet<string> = new Set(["pointerdown", "pointerup", "mousedown", "mouseup", "click", "auxclick", "contextmenu", "keydown", "keyup"]);
/** Trusted when the browser fires them, but a script can make it fire them. */
const FOLLOWERS: ReadonlySet<string> = new Set(["beforeinput", "input", "change", "submit"]);

const hasDom = typeof window !== "undefined" && typeof Element !== "undefined" && typeof Event !== "undefined";

/* eslint-disable @typescript-eslint/unbound-method -- each is called below with `apply`, on its own kind of object. */
const weakAdd = WeakSet.prototype.add;
const weakHas = WeakSet.prototype.has;
const listen = typeof EventTarget === "undefined" ? null : EventTarget.prototype.addEventListener;
const dispatch = typeof EventTarget === "undefined" ? null : EventTarget.prototype.dispatchEvent;
const closest = hasDom ? Element.prototype.closest : null;
const getAttr = hasDom ? Element.prototype.getAttribute : null;
const nodeContains = typeof Node === "undefined" ? null : Node.prototype.contains;
const targetGetter = hasDom ? (Object.getOwnPropertyDescriptor(Event.prototype, "target")?.get ?? null) : null;
const typeGetter = hasDom ? (Object.getOwnPropertyDescriptor(Event.prototype, "type")?.get ?? null) : null;
const preventDefault = hasDom ? Event.prototype.preventDefault : null;
const stopImmediate = hasDom ? Event.prototype.stopImmediatePropagation : null;
/* eslint-enable @typescript-eslint/unbound-method */
// Bound now: a function later code cannot change, whatever it does to `Performance.prototype`.
const perfNow = typeof performance === "undefined" ? null : performance.now.bind(performance);
const later = typeof setTimeout === "function" ? setTimeout : null;
const microtask = typeof queueMicrotask === "function" ? queueMicrotask : null;
const NodeClass = typeof Node === "undefined" ? null : Node;
const ElementClass = typeof Element === "undefined" ? null : Element;

const trusted = new WeakSet<Event>();
/** Events the shell dispatched itself for a press it saw (`dispatchOwn`). */
const own = new WeakSet<Event>();
/** The person's last gesture. */
let last: { at: number; target: Element } | null = null;
/** The gesture of the task running now: the shell's own `click()` or `requestSubmit()` in its handler counts as it. */
let current: Element | null = null;
/** A script's own event is being dispatched: what the browser fires in its wake is not the person's. */
let scripted = false;
/** The field the shell is editing for the person's press now (`asOwnEdit`). */
let editing: Element | null = null;
/** Tests only (jsdom makes no trusted event): which dispatched events stand for the person's. */
let testTrust: ((event: Event) => boolean) | null = null;
/** Tests only: the time. */
let testClock: (() => number) | null = null;

function now(): number {
  if (testClock !== null) return testClock();
  return perfNow === null ? Date.now() : perfNow();
}

/** The event's real target through the getter taken at boot; null for anything that is no real event. */
function targetOf(event: unknown): Node | null {
  if (targetGetter === null || NodeClass === null) return null;
  try {
    const target: unknown = apply(targetGetter, event, []);
    return target instanceof NodeClass ? target : null;
  } catch {
    return null; // not an Event: a script's plain object
  }
}

function typeOf(event: Event): string {
  return typeGetter === null ? "" : apply<string>(typeGetter, event, []);
}

function elementOf(node: Node | null): Element | null {
  if (node === null || ElementClass === null) return null;
  return node instanceof ElementClass ? node : node.parentElement;
}

function closestOf(el: Element, selector: string): Element | null {
  return closest === null ? null : apply<Element | null>(closest, el, [selector]);
}

/** The zone `node` is in (PRESS_ZONES), or null. */
function zoneOf(node: Node | null): Element | null {
  const el = elementOf(node);
  return el === null ? null : closestOf(el, PRESS_ZONES);
}

function inPluginView(node: Node | null): boolean {
  const el = elementOf(node);
  return el !== null && closestOf(el, PLUGIN_VIEW) !== null;
}

function contains(outer: Node, inner: Node): boolean {
  return nodeContains !== null && apply<boolean>(nodeContains, outer, [inner]);
}

function has(set: WeakSet<Event>, event: unknown): boolean {
  return typeof event === "object" && event !== null && apply<boolean>(weakHas, set, [event]);
}

function isTrustedEvent(event: Event): boolean {
  return testTrust === null ? event.isTrusted : testTrust(event);
}

/** Seen first, in the window's capture phase, before any other listener can stop it. */
function record(event: Event): void {
  if (!isTrustedEvent(event)) {
    // A script's event: what the browser fires while it is dispatched (a forwarded click, a checkbox's change) is the script's.
    scripted = true;
    microtask?.(() => { scripted = false; });
    return;
  }
  if (scripted) return;
  apply(weakAdd, trusted, [event]);
  const target = elementOf(targetOf(event));
  if (!GESTURES.has(typeOf(event))) {
    // The `input` of the shell's own edit for the person (`asOwnEdit`): theirs, wherever their press was.
    if (editing !== null && target !== null && contains(editing, target)) apply(weakAdd, own, [event]);
    return;
  }
  if (target === null) return;
  last = { at: now(), target };
  current = target;
  later?.(() => { if (current === target) current = null; }, 0);
}

/**
 * Starts recording, when this module is evaluated (guard.ts imports it at boot): on the window, in
 * the capture phase, first of all. Where the window is no real event target (a test's jsdom, whose
 * `window` is Node's global), on the document.
 */
function installPressRecorder(): void {
  if (!hasDom || listen === null) return;
  for (const type of [...GESTURES, ...FOLLOWERS]) {
    try {
      apply(listen, window, [type, record, { capture: true }]);
    } catch {
      apply(listen, document, [type, record, { capture: true }]);
    }
  }
}

/** Cancels `event` and stops it before any other listener, with the functions taken at boot. */
export function dropEvent(event: Event): void {
  if (preventDefault !== null) apply(preventDefault, event, []);
  if (stopImmediate !== null) apply(stopImmediate, event, []);
}

/** Whether `node` is in a press zone (through the functions taken at boot). */
export function inPressZone(node: Node): boolean {
  return zoneOf(node) !== null;
}

/** Whether `event` is aimed at a press zone, outside every plugin view (whose own script may press its own controls). */
export function aimedAtZone(event: Event): boolean {
  const target = targetOf(event);
  return zoneOf(target) !== null && !inPluginView(target);
}

/** Whether a gesture of the person's, outside every plugin view, landed in `zone` (null: anywhere) within the window. */
function recentIn(zone: Element | null | undefined): boolean {
  const g = last;
  if (g === null || now() - g.at > PRESS_WINDOW_MS || inPluginView(g.target)) return false;
  return zone === undefined || zoneOf(g.target) === zone;
}

/**
 * Whether `event`, handed to a handler, is the person's press, while plugin code shares the window
 * (always, before any ran). `on`: the element the handler belongs to, which the event must be aimed
 * at, so a real press elsewhere passed to it does not count.
 *
 * - A gesture the browser dispatched with `isTrusted`: yes.
 * - An `input`, `change` or `beforeinput` it dispatched: after a gesture in the same zone, within the window.
 * - A `submit` it dispatched, or an event the shell dispatched itself: during the person's gesture in the same zone.
 * - Anything else (a script's event, a plain object): no.
 */
export function pressCounts(event: unknown, on?: Element | null): boolean {
  if (!pluginCodeRan()) return true;
  const target = targetOf(event);
  if (target === null || (on !== undefined && on !== null && !contains(on, target))) return false;
  const zone = zoneOf(target);
  if (has(own, event)) return true;
  if (has(trusted, event)) {
    const type = typeOf(event as Event);
    if (GESTURES.has(type)) return true;
    if (type !== "submit") return recentIn(zone);
  }
  const during = current;
  return during !== null && !inPluginView(during) && zoneOf(during) === zone;
}

/** Where the press a request needs may have landed (approvalSends.ts). */
export type PressNeed =
  /** In a press zone, outside every plugin view. */
  | { kind: "zone" }
  /** Anywhere outside the plugin views but `plugin`'s own (a keyboard shortcut runs that plugin's command). */
  | { kind: "anywhere"; plugin: string | null };

/**
 * Whether the person pressed within the window where `need` says: what a request that widens
 * approval needs before it is sent (approvalSends.ts). Always true before any plugin code ran.
 */
export function personPressedFor(need: PressNeed): boolean {
  return !pluginCodeRan() || gestureFits(need, PRESS_WINDOW_MS);
}

/**
 * Whether the person made a gesture within `withinMs` anywhere outside the plugin views but
 * `plugin`'s own, whether plugin code ran or not: what lets a command the shell runs for them count
 * as an input of that plugin's views (capture/grant.ts).
 */
export function personActedFor(plugin: string, withinMs: number): boolean {
  return gestureFits({ kind: "anywhere", plugin }, withinMs);
}

function gestureFits(need: PressNeed, withinMs: number): boolean {
  const g = last;
  if (g === null || now() - g.at > withinMs) return false;
  const view = closestOf(g.target, PLUGIN_VIEW);
  if (need.kind === "zone") return view === null && zoneOf(g.target) !== null;
  return view === null || (need.plugin !== null && getAttr !== null && apply<string | null>(getAttr, view, ["data-plugin"]) === need.plugin);
}

/**
 * Dispatches the shell's own event on `target` for a press the person just made (a paste or a
 * spelling fix from the shell's menu, read after an await): it counts as theirs. Without a recent
 * gesture of theirs outside the plugin views, it is dispatched as any script's is, and the guards
 * drop it. Answers what `dispatchEvent` answers.
 */
export function dispatchOwn(target: EventTarget, event: Event): boolean {
  if (recentIn(undefined)) apply(weakAdd, own, [event]);
  return dispatch === null ? false : apply<boolean>(dispatch, target, [event]);
}

/**
 * Runs `edit`, the shell's own edit of `field` for a press the person just made (a paste or a
 * spelling fix from the shell's menu, through `execCommand`): the `input` events the browser fires
 * in it count as theirs, though their press was on the menu. Without a recent gesture of theirs
 * outside the plugin views, the edit runs as any script's does.
 */
export function asOwnEdit<T>(field: Element, edit: () => T): T {
  const before = editing;
  if (recentIn(undefined)) editing = field;
  try {
    return edit();
  } finally {
    editing = before;
  }
}

/**
 * Called as the shell opens the system's own picker for the person's gesture (a file chooser, whose
 * `<input>` is never on the page): answers what to call with the picker's `change`. Choosing in the
 * system's dialog is the person's act, which no page code can make, and the dialog may stay open
 * longer than PRESS_WINDOW_MS: when the browser dispatched that `change` (trusted), it counts as a
 * gesture where the opening one landed, so a request it leads to (a Settings avatar) is not refused.
 * Without a recent gesture of theirs outside the plugin views at the opening, it counts as nothing.
 */
export function pickerOpened(): (answer: Event) => void {
  const g = last;
  const opener = g !== null && recentIn(undefined) ? g.target : null;
  return (answer) => {
    if (opener !== null && isTrustedEvent(answer)) last = { at: now(), target: opener };
  };
}

/**
 * Tests only (a no-op in a build): `trust` decides which dispatched events stand for the person's,
 * `clock` replaces the time; null forgets every gesture and goes back to the browser's word.
 */
export function trustEventsForTests(trust: ((event: Event) => boolean) | null, clock: (() => number) | null = null): void {
  if (import.meta.env.MODE !== "test") return;
  testTrust = trust;
  testClock = clock;
  if (trust === null) {
    last = null;
    current = null;
    scripted = false;
  }
}

installPressRecorder();
