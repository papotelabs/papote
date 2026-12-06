// The component list as data, which the shell checks every record against (see components.ts).

import type { Tone } from "./contract.js";
import type { Tag } from "./components.js";

/** What the shell checks a node against. */
export interface ComponentSpec {
  /** Props it accepts; any other is refused with `bad-prop`. */
  readonly props: readonly string[];
  /** Events it can send; a view listening to another is ignored. */
  readonly events: readonly string[];
  /** Whether it holds children (text or elements). */
  readonly children: boolean;
  /** When set, its children may only be elements of these tags. */
  readonly only?: readonly string[];
  /** When set, it may only be a child of these tags. */
  readonly within?: readonly string[];
  /** When set, it holds at most this many children of each tag named. */
  readonly most?: Readonly<Record<string, number>>;
}

const KEY_EVENTS = ["key", "focus", "blur", "contextmenu"] as const;
const LIST_PROPS = ["count", "label", "density", "selected", "focusKey", "scrollTo", "multiselect", "typeahead", "menu", "scope", "keys"] as const;
const LIST_EVENTS = ["range", "select", "activate", "toggle", "typeahead", ...KEY_EVENTS] as const;

/** The component list as data, the same as the types above (a test holds them equal). */
export const COMPONENTS = {
  "ui-stack": { props: ["gap", "align", "pad", "padInline", "padBlock", "keys", "menu", "menuContext", "wandSlot", "scope"], events: [...KEY_EVENTS], children: true },
  "ui-row": { props: ["gap", "align", "justify", "wrap", "pad", "padInline", "padBlock", "keys", "menu", "menuContext", "wandSlot", "scope"], events: [...KEY_EVENTS], children: true },
  "ui-divider": { props: [], events: [], children: false },
  "ui-text": { props: ["tone", "size", "emphasis"], events: [], children: true },
  "ui-heading": { props: ["level", "tone", "size", "emphasis"], events: [], children: true },
  "ui-code": { props: [], events: [], children: true },
  "ui-badge": { props: ["icon", "tone"], events: [], children: true },
  "ui-chip": { props: ["icon", "tone", "selected", "disabled", "caret", "size", "label", "mono", "dashed", "maxWidth"], events: ["press"], children: true },
  "ui-button": { props: ["tone", "size", "emphasis", "icon", "disabled", "label", "keys"], events: ["press", ...KEY_EVENTS], children: true },
  "ui-icon-button": { props: ["icon", "label", "tone", "size", "disabled", "keys"], events: ["press", ...KEY_EVENTS], children: false },
  "ui-link": { props: ["href", "tone"], events: [], children: true },
  "ui-text-field": { props: ["label", "labelHidden", "placeholder", "value", "disabled", "search", "keyHint", "autoFocus", "maxLength", "keys"], events: ["input", "submit", "pick", ...KEY_EVENTS], children: false },
  "ui-spinner": { props: ["label"], events: [], children: false },
  "ui-text-area": { props: ["label", "placeholder", "value", "disabled", "rows", "keys"], events: ["input", "submit", ...KEY_EVENTS], children: false },
  "ui-segmented": { props: ["value", "options", "label", "disabled"], events: ["change"], children: false },
  "ui-select": { props: ["value", "options", "label", "placeholder", "disabled"], events: ["change"], children: false },
  "ui-checkbox": { props: ["checked", "indeterminate", "label", "disabled", "detail", "badge"], events: ["change"], children: false },
  "ui-radio-group": { props: ["value", "options", "label", "disabled"], events: ["change"], children: false },
  "ui-listbox": { props: ["value", "options", "label", "disabled", "mono", "check", "groups"], events: ["change"], children: false },
  "ui-switch": { props: ["checked", "label", "disabled"], events: ["change"], children: false },
  "ui-tabs": { props: ["label", "reorderable", "keys", "scope"], events: ["select", "close", "reorder", "activate", "rename", "renamecancel", ...KEY_EVENTS], children: true, only: ["ui-tab"] },
  "ui-tab": {
    props: ["key", "label", "icon", "dot", "lock", "preview", "closable", "current", "menu", "menuContext", "editing", "maxLength", "mark"],
    events: [],
    children: false,
    within: ["ui-tabs"],
  },
  "ui-menu": { props: ["open", "anchor", "at", "label"], events: ["close"], children: true, only: ["ui-menu-item", "ui-divider"] },
  "ui-menu-item": { props: ["label", "icon", "keys", "danger", "disabled", "checked"], events: ["select"], children: false, within: ["ui-menu"] },
  "ui-popover": { props: ["open", "anchor", "placement", "label", "width", "compactWidth"], events: ["close"], children: true },
  "ui-dialog": { props: ["open", "title", "size"], events: ["close"], children: true },
  "ui-rail": { props: ["label", "side", "orientation"], events: ["select"], children: true, only: ["ui-rail-item", "ui-divider"] },
  "ui-rail-item": {
    props: ["key", "label", "icon", "detail", "badge", "badgeTone", "pressed", "lent"],
    events: [],
    children: false,
    within: ["ui-rail"],
  },
  "ui-splitter": { props: ["label", "value", "min", "max", "direction"], events: ["change"], children: true },
  "ui-tooltip": { props: ["for", "text"], events: [], children: false },
  "ui-slot": { props: ["slot", "contribution", "context", "layout", "fallback"], events: ["config"], children: false },
  "ui-code-editor": {
    props: ["doc", "path", "source", "language", "readOnly", "mode", "options", "ring", "extensions", "menu"],
    events: ["ready", "dirty", "change", "selection", "save", "saved", "scroll", "find", "conflict", "merged", "resolved", "proposal", "error", "navigate", "references"],
    children: false,
  },
  "ui-diff": { props: ["path", "language", "layout", "a", "b", "mode"], events: ["hunks", "hunk", "error"], children: false },
  "ui-log": {
    props: ["log", "label", "feed", "timestamps", "wrap", "lineNumbers", "follow", "ansi", "detectLevel", "maxLines", "density", "toolbar", "cwd", "placeholder", "announce"],
    events: ["ready", "follow", "scroll", "dropped", "cleared", "error", "link", "find", "filter", "options", "selection"],
    children: false,
  },
  "ui-terminal": {
    props: ["session", "label", "readOnly", "fontSize", "fontFamily", "cursorStyle", "cursorBlink", "scrollback", "bell", "copyOnSelect", "warnMultilinePaste", "links", "cwd", "toolbar", "placeholder", "autoFocus"],
    events: ["ready", "state", "title", "bell", "exit", "resize", "holder", "focus", "link", "selection", "find", "options", "error"],
    children: false,
  },
  "ui-markdown": { props: ["text", "path", "wikiLinks", "scrollTo"], events: ["link", "scroll"], children: false },
  "ui-svg": { props: ["svg", "label", "fit", "zoom"], events: [], children: false },
  "ui-graph": { props: ["label", "nodes", "edges", "groups", "direction", "selected", "fit", "empty"], events: ["select"], children: false },
  "ui-list": { props: [...LIST_PROPS], events: [...LIST_EVENTS], children: true, only: ["ui-list-item"] },
  "ui-tree": { props: [...LIST_PROPS], events: [...LIST_EVENTS], children: true, only: ["ui-list-item"] },
  "ui-list-item": {
    props: ["index", "key", "depth", "expandable", "expanded", "icon", "label", "dim", "menuContext"],
    events: [],
    children: true,
    // At most two trailing icon buttons (a script's Start or Stop): they never select the row.
    only: ["ui-badge", "ui-text", "ui-text-field", "ui-icon-button"],
    within: ["ui-list", "ui-tree"],
    most: { "ui-icon-button": 2 },
  },
  "ui-path-field": { props: ["label", "mode", "value", "placeholder", "disabled", "extensions", "writable", "start"], events: ["change"], children: false },
  "ui-file-dialog": { props: ["open", "title", "mode", "value", "extensions", "writable", "start", "confirm"], events: ["change", "close"], children: false },
  "ui-capture": { props: ["open", "source", "handle"], events: ["done", "cancel", "error"], children: false },
  "ui-browser": { props: ["page", "label", "quality", "takeOver"], events: ["live", "held", "error"], children: false },
  "ui-grid": { props: ["columns", "gap", "fixedRows", "fold", "editable", "maxRows", "label"], events: ["move", "resize"], children: true },
  "ui-grid-cell": { props: ["column", "row", "columns", "rows", "key", "label"], events: [], children: true, within: ["ui-grid"] },
  "ui-grid-handle": { props: [], events: [], children: true },
  "ui-panel": { props: ["label", "lent", "missing", "tone"], events: [], children: true },
  "ui-scroll": { props: ["label"], events: [], children: true },
  "ui-table": { props: ["label", "columns"], events: [], children: true, only: ["ui-table-row"] },
  "ui-table-row": { props: [], events: [], children: true, within: ["ui-table"] },
  "ui-progress": { props: ["label", "value", "max", "tone"], events: [], children: false },
  "ui-empty": { props: ["title", "text", "icon"], events: [], children: true },
  "ui-avatar": { props: ["name", "label", "shape", "size"], events: [], children: false },
} as const satisfies Record<Tag, ComponentSpec>;

/** The spec of `tag`; `undefined` for a tag that is not a component (`"constructor"` included). */
export function componentSpec(tag: string): ComponentSpec | undefined {
  return Object.hasOwn(COMPONENTS, tag) ? COMPONENTS[tag as Tag] : undefined;
}

/** The tones, in the order of the `Tone` type. */
export const TONES = ["neutral", "primary", "success", "warning", "danger"] as const satisfies readonly Tone[];
