// The component list as data, which the shell checks every record against (see components.ts).

import type { Tone } from "./contract.js";
import type { Tag } from "./components.js";
import type { SharedProps } from "./componentShared.js";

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
  /**
   * When set, it may stand inside at most this many of its own tag, one in the other (a submenu
   * item in a submenu item): deeper is refused with `bad-node`.
   */
  readonly nest?: number;
}

/**
 * How many levels a `ui-menu` shows: the menu and its submenus, each opened from an item of the
 * level before. A `ui-menu-item` stands inside at most `MAX_MENU_DEPTH - 1` others.
 */
export const MAX_MENU_DEPTH = 3;

const KEY_EVENTS = ["key", "focus", "blur", "contextmenu"] as const;
/** What a menu, or a submenu item, holds. */
const MENU_ENTRIES = ["ui-menu-item", "ui-divider", "ui-menu-heading"] as const;
const LIST_PROPS = ["count", "label", "density", "selected", "focusKey", "scrollTo", "multiselect", "typeahead", "menu", "scope", "keys"] as const;
const LIST_EVENTS = ["range", "select", "activate", "toggle", "typeahead", ...KEY_EVENTS] as const;

/** The component list as data, the same as the types above (a test holds them equal). */
export const COMPONENTS = {
  "ui-stack": { props: ["gap", "align", "pad", "padInline", "padBlock", "keys", "menu", "menuContext", "wandSlot", "scope"], events: [...KEY_EVENTS], children: true },
  "ui-row": { props: ["gap", "align", "justify", "wrap", "grow", "pad", "padInline", "padBlock", "keys", "menu", "menuContext", "wandSlot", "scope"], events: [...KEY_EVENTS], children: true },
  "ui-divider": { props: [], events: [], children: false },
  "ui-text": { props: ["tone", "size", "emphasis", "truncate"], events: [], children: true },
  "ui-heading": { props: ["level", "tone", "size", "emphasis"], events: [], children: true },
  "ui-code": { props: [], events: [], children: true },
  "ui-badge": { props: ["icon", "tone", "mark"], events: [], children: true },
  "ui-chip": { props: ["icon", "tone", "selected", "disabled", "caret", "size", "label", "mono", "dashed", "join", "maxWidth", "minWidth"], events: ["press"], children: true },
  "ui-button": { props: ["tone", "size", "emphasis", "icon", "disabled", "label", "keys"], events: ["press", ...KEY_EVENTS], children: true },
  "ui-icon-button": { props: ["icon", "label", "tone", "size", "disabled", "autoFocus", "keys"], events: ["press", ...KEY_EVENTS], children: false },
  "ui-link": { props: ["href", "tone", "emphasis", "truncate"], events: [], children: true },
  "ui-text-field": { props: ["label", "labelHidden", "placeholder", "value", "disabled", "search", "keyHint", "autoFocus", "maxLength", "grow", "keys", "hint", "error"], events: ["input", "submit", "pick", ...KEY_EVENTS], children: false },
  "ui-spinner": { props: ["label"], events: [], children: false },
  "ui-text-area": { props: ["label", "placeholder", "value", "disabled", "rows", "keys", "hint", "error"], events: ["input", "submit", ...KEY_EVENTS], children: false },
  "ui-segmented": { props: ["value", "options", "label", "disabled", "collapse"], events: ["change"], children: false },
  "ui-select": { props: ["value", "options", "label", "placeholder", "disabled", "hint", "error"], events: ["change"], children: false },
  "ui-checkbox": { props: ["checked", "indeterminate", "label", "disabled", "detail", "badge", "done"], events: ["change"], children: false },
  "ui-radio-group": { props: ["value", "options", "label", "disabled"], events: ["change"], children: false },
  "ui-listbox": { props: ["value", "options", "label", "disabled", "mono", "check", "groups"], events: ["change", "toggle"], children: false },
  "ui-switch": { props: ["checked", "label", "disabled"], events: ["change"], children: false },
  "ui-tabs": { props: ["label", "reorderable", "collapse", "look", "addLabel", "keys", "scope"], events: ["select", "close", "reorder", "activate", "add", "rename", "renamecancel", ...KEY_EVENTS], children: true, only: ["ui-tab"] },
  "ui-tab": {
    props: ["key", "label", "icon", "dot", "lock", "preview", "closable", "current", "menu", "menuContext", "editing", "maxLength", "mark"],
    events: [],
    children: false,
    within: ["ui-tabs"],
  },
  "ui-menu": { props: ["open", "anchor", "at", "label"], events: ["close"], children: true, only: [...MENU_ENTRIES] },
  "ui-menu-item": {
    props: ["label", "icon", "keys", "danger", "disabled", "checked", "open", "copyText"],
    events: ["select"],
    // Items of its own: a submenu.
    children: true,
    only: [...MENU_ENTRIES],
    within: ["ui-menu", "ui-menu-item"],
    nest: MAX_MENU_DEPTH - 1,
  },
  "ui-menu-heading": { props: ["label"], events: [], children: false, within: ["ui-menu", "ui-menu-item"] },
  "ui-popover": { props: ["open", "anchor", "placement", "label", "width", "compactWidth"], events: ["close"], children: true },
  "ui-dialog": { props: ["open", "title", "size"], events: ["close"], children: true },
  "ui-rail": { props: ["label", "side", "orientation"], events: ["select"], children: true, only: ["ui-rail-item", "ui-divider"] },
  "ui-rail-item": {
    props: ["key", "label", "icon", "detail", "badge", "badgeTone", "pressed", "lent"],
    events: [],
    children: false,
    within: ["ui-rail"],
  },
  "ui-splitter": { props: ["label", "value", "min", "max", "direction", "narrow"], events: ["change", "narrow"], children: true },
  "ui-tooltip": { props: ["for", "text"], events: [], children: false },
  "ui-slot": { props: ["slot", "contribution", "context", "layout", "fallback", "headingOffset"], events: ["config"], children: false },
  "ui-code-editor": {
    props: ["doc", "path", "source", "language", "readOnly", "mode", "options", "ring", "extensions", "menu"],
    events: ["ready", "dirty", "change", "selection", "save", "saved", "scroll", "find", "conflict", "merged", "resolved", "proposal", "error", "navigate", "action", "references", "edits", "symbols", "history"],
    children: false,
  },
  "ui-diff": { props: ["path", "language", "layout", "a", "b", "mode", "whitespace", "wrap", "controls", "fill"], events: ["hunks", "current", "hunk", "error", "navigate", "references", "action", "edits"], children: false },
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
  "ui-markdown": { props: ["text", "path", "wikiLinks", "httpLinks", "scrollTo"], events: ["link", "scroll"], children: false },
  "ui-svg": { props: ["svg", "label", "fit", "zoom"], events: [], children: false },
  "ui-image": { props: ["label", "source", "args", "rev", "fit", "backdrop", "zoom"], events: ["load", "error", "click", "drag", "dragend", "wheel"], children: false },
  "ui-pdf": { props: ["label", "source", "args", "rev"], events: ["load", "error"], children: false },
  "ui-video": { props: ["label", "source", "args", "rev", "loop", "muted", "autoplay", "controls", "maxHeight"], events: ["load", "error"], children: false },
  "ui-graph": { props: ["label", "nodes", "edges", "groups", "direction", "selected", "fit", "empty", "edgeLabels", "focus", "minimap", "legend"], events: ["select", "contextmenu", "toggle"], children: false },
  "ui-list": { props: [...LIST_PROPS, "reorderable"], events: [...LIST_EVENTS, "reorder"], children: true, only: ["ui-list-item"] },
  "ui-tree": { props: [...LIST_PROPS], events: [...LIST_EVENTS], children: true, only: ["ui-list-item"] },
  "ui-list-item": {
    props: ["index", "key", "depth", "expandable", "expanded", "icon", "label", "marks", "detail", "sortKeys", "dim", "tone", "decoration", "menuContext"],
    events: [],
    children: true,
    // At most two trailing icon buttons (a script's Start or Stop): they never select the row.
    // `ui-link`: only a `ui-item-list` row draws one (a virtual row has one line and is a click target).
    only: ["ui-badge", "ui-status", "ui-status-dot", "ui-time", "ui-text", "ui-text-field", "ui-icon-button", "ui-link"],
    within: ["ui-list", "ui-tree", "ui-item-list"],
    most: { "ui-icon-button": 2 },
  },
  "ui-path-field": { props: ["label", "mode", "value", "placeholder", "disabled", "extensions", "writable", "start"], events: ["change"], children: false },
  "ui-file-dialog": { props: ["open", "title", "mode", "value", "extensions", "writable", "start", "confirm"], events: ["change", "close"], children: false },
  "ui-capture": { props: ["open", "source", "handle"], events: ["done", "cancel", "error"], children: false },
  "ui-copy-button": { props: ["text", "label", "copyLabel", "copiedLabel", "size", "tone", "disabled"], events: ["copied", "error"], children: false },
  "ui-code-block": { props: ["text", "language", "label", "wrap", "copyLabel", "copiedLabel"], events: ["copied", "error"], children: false },
  "ui-browser": { props: ["page", "label", "quality", "takeOver"], events: ["live", "held", "error"], children: false },
  "ui-frame": { props: ["src", "title", "height", "allow", "sandbox"], events: [], children: false },
  "ui-grid": { props: ["columns", "gap", "fixedRows", "fold", "editable", "maxRows", "label", "roving", "rovingKey"], events: ["move", "resize", "page"], children: true },
  "ui-grid-cell": { props: ["column", "row", "columns", "rows", "key", "label"], events: [], children: true, within: ["ui-grid"] },
  "ui-grid-handle": { props: [], events: [], children: true },
  "ui-panel": { props: ["label", "lent", "missing", "tone"], events: [], children: true },
  "ui-scroll": { props: ["label", "contentWidth"], events: [], children: true },
  "ui-table": {
    props: ["label", "columns", "sort", "selectable", "selected", "virtual", "reorderable", "menu"],
    events: ["sort", "select", "activate", "toggle", "rowclick", "rowcontextmenu", "reorder"],
    children: true,
    only: ["ui-table-row"],
  },
  "ui-table-row": { props: ["key", "depth", "expandable", "expanded", "kind", "span", "detailOf", "menuContext"], events: [], children: true, within: ["ui-table"] },
  "ui-kv": { props: ["label", "layout"], events: [], children: true, only: ["ui-kv-item"] },
  "ui-kv-item": { props: ["label", "mono"], events: [], children: true, within: ["ui-kv"] },
  "ui-stat": { props: ["label", "value", "delta", "trend", "deltaTone", "hint", "tone"], events: [], children: false },
  "ui-card": { props: ["title", "subtitle", "icon", "level", "label"], events: [], children: true, most: { "ui-card-header": 1 } },
  "ui-card-actions": { props: [], events: [], children: true, within: ["ui-card"] },
  "ui-card-header": { props: [], events: [], children: true, within: ["ui-card"] },
  "ui-findings": { props: ["label", "groups", "empty"], events: ["open"], children: false },
  "ui-file-icon": { props: ["path", "dir"], events: [], children: false },
  "ui-item-list": {
    props: ["label", "density", "selected", "multiselect", "sortOptions", "sort", "pageSize", "page", "reorderable", "empty"],
    events: ["select", "activate", "sort", "page", "reorder"],
    children: true,
    only: ["ui-list-item"],
  },
  "ui-progress": { props: ["label", "value", "max", "tone", "threshold", "segments", "valueText"], events: [], children: false },
  "ui-meter": { props: ["label", "value", "max", "tone", "threshold", "segments", "text", "size"], events: [], children: false },
  "ui-gauge": { props: ["label", "value", "max", "tone", "threshold", "text", "showLabel", "size"], events: [], children: false },
  "ui-status-dot": { props: ["label", "state", "tone"], events: [], children: false },
  "ui-status": { props: ["state", "detail", "icon"], events: [], children: true },
  "ui-time": { props: ["at", "mode", "until", "done", "precision"], events: [], children: false },
  "ui-empty": { props: ["title", "text", "icon", "compact"], events: [], children: true },
  "ui-avatar": { props: ["name", "label", "shape", "size"], events: [], children: false },
  "ui-callout": { props: ["tone", "title", "icon", "dismissible", "details", "detailsOpen", "dismissLabel", "detailsLabel", "hideDetailsLabel"], events: ["dismiss", "toggle"], children: true },
  "ui-confirm": { props: ["open", "title", "text", "confirmLabel", "cancelLabel", "tone", "busy"], events: ["confirm", "close"], children: true },
  "ui-form-dialog": { props: ["open", "title", "size", "error", "cause", "submitLabel", "cancelLabel", "tone", "busy", "submitDisabled"], events: ["submit", "close"], children: true },
  "ui-disclosure": { props: ["label", "open", "icon", "detail"], events: ["toggle"], children: true },
  "ui-chart": {
    props: [
      "kind", "label", "series", "x", "from", "to", "time", "categories", "rows", "grid", "levels", "min", "max", "stacked", "horizontal",
      "threshold", "thresholdTone", "peak", "axis", "legend", "tooltip", "format", "unit", "center", "height",
    ],
    events: [],
    children: false,
  },
  "ui-legend": { props: ["label", "items", "vertical"], events: [], children: false },
  "ui-breadcrumb": { props: ["label", "items", "current", "moreLabel"], events: ["select"], children: false },
  "ui-toolbar": { props: ["label", "items", "overflowLabel"], events: ["press"], children: false },
  "ui-page-header": { props: ["title", "icon", "badge", "meta", "truncate", "lead", "menu", "menuContext", "wandSlot"], events: [], children: true, most: { "ui-page-meta": 1 } },
  "ui-page-meta": { props: [], events: [], children: true, within: ["ui-page-header"] },
  "ui-page-toolbar": { props: ["label", "items", "overflowLabel", "nowrap"], events: ["press"], children: true },
  "ui-split-button": { props: ["text", "icon", "tone", "disabled", "options", "menuLabel", "label"], events: ["press", "select"], children: false },
  "ui-picker": {
    props: ["value", "options", "label", "icon", "placeholder", "tone", "disabled", "mono", "dashed", "check", "groups", "filter", "filterLabel", "width"],
    events: ["change"],
    children: false,
  },
  "ui-slider": { props: ["label", "value", "min", "max", "step", "disabled", "valueText", "hint", "error"], events: ["input", "change"], children: false },
  "ui-range-slider": {
    props: ["label", "low", "high", "min", "max", "step", "disabled", "valueText", "lowLabel", "highLabel", "hint", "error"],
    events: ["input", "change"],
    children: false,
  },
  "ui-number-field": {
    props: ["label", "labelHidden", "value", "min", "max", "step", "placeholder", "unit", "disabled", "hint", "error"],
    events: ["change"],
    children: false,
  },
  "ui-combobox": {
    props: ["label", "labelHidden", "value", "options", "placeholder", "disabled", "maxLength", "autoFocus", "hint", "error"],
    events: ["input", "submit", "change"],
    children: false,
  },
  "ui-multi-picker": {
    props: ["label", "value", "options", "placeholder", "filterLabel", "summary", "disabled", "width", "hint", "error"],
    events: ["change"],
    children: false,
  },
  "ui-tag-input": {
    props: ["label", "value", "placeholder", "removeLabel", "maxTags", "maxLength", "disabled", "hint", "error"],
    events: ["change"],
    children: false,
  },
  "ui-kv-editor": {
    props: ["label", "entries", "nameLabel", "valueLabel", "addLabel", "removeLabel", "removeUnnamedLabel", "disabled", "hint", "error"],
    events: ["change"],
    children: false,
  },
  "ui-date-field": { props: ["label", "labelHidden", "value", "min", "max", "disabled", "hint", "error"], events: ["change"], children: false },
  "ui-time-field": { props: ["label", "labelHidden", "value", "min", "max", "disabled", "hint", "error"], events: ["change"], children: false },
  "ui-icon-picker": { props: ["label", "value", "icons", "labels", "disabled", "hint", "error"], events: ["change"], children: false },
  "ui-agent-chip": { props: ["value", "label"], events: ["change"], children: false },
  "ui-commit-list": { props: ["label", "commits", "graph", "selected", "empty"], events: ["select", "activate"], children: false },
  "ui-blame": { props: ["label", "text", "rows", "selected"], events: ["select"], children: false },
  "ui-conflict": { props: ["label", "path", "text", "oursLabel", "theirsLabel", "useLabels"], events: ["change"], children: false },
} as const satisfies Record<Tag, ComponentSpec>;

/** The spec of `tag`; `undefined` for a tag that is not a component (`"constructor"` included). */
export function componentSpec(tag: string): ComponentSpec | undefined {
  return Object.hasOwn(COMPONENTS, tag) ? COMPONENTS[tag as Tag] : undefined;
}

/** The props every component takes besides its own (`SharedProps`): listed once here, not in each entry above. */
export const SHARED_PROPS = ["anchor", "keep"] as const satisfies readonly (keyof SharedProps)[];

/** An `anchor` prop: letters, digits, `_` and `-`, 1 to 64 characters (wiki: Show links). */
export const ANCHOR_PATTERN = /^[A-Za-z0-9_-]{1,64}$/;

/** The longest `keep` name, in UTF-16 code units (JavaScript's `length`). */
export const KEEP_NAME_MAX = 200;

/** A `keep` prop: 1 to {@link KEEP_NAME_MAX} characters, none a control character (`"scroll:" + path` is one). */
export function isKeepName(value: unknown): value is string {
  return typeof value === "string" && value.length >= 1 && value.length <= KEEP_NAME_MAX && !/\p{Cc}/u.test(value);
}

/** Whether a component of `spec` takes prop `name`: one of its own, or a shared one. */
export function takesProp(spec: ComponentSpec, name: string): boolean {
  return spec.props.includes(name) || (SHARED_PROPS as readonly string[]).includes(name);
}

/**
 * Whether prop `name` of a node of `spec` is the shared one. A tag's own prop of that name keeps
 * its meaning: a `ui-popover`'s and a `ui-menu`'s `anchor` is the node they open at, and an
 * overlay, drawn only while open, is not a place to show anyway.
 */
export function isSharedProp(spec: ComponentSpec, name: string): boolean {
  return !spec.props.includes(name) && (SHARED_PROPS as readonly string[]).includes(name);
}

/** Why `value` is refused for prop `name` of a node of `spec` when it is a shared one, or null (`null` removes it; any other prop: null). */
export function sharedPropFault(spec: ComponentSpec, name: string, value: unknown): string | null {
  if (!isSharedProp(spec, name) || value === null || value === undefined) return null;
  if (name === "keep") return isKeepName(value) ? null : `keep is 1 to ${KEEP_NAME_MAX} characters, none a control character.`;
  return typeof value === "string" && ANCHOR_PATTERN.test(value) ? null : "anchor is 1 to 64 letters, digits, _ or -.";
}

/** The tones, in the order of the `Tone` type. */
export const TONES = ["neutral", "primary", "success", "warning", "danger"] as const satisfies readonly Tone[];
