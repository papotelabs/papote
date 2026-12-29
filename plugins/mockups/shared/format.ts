// What a mockup is, shared by the render frame, the views and the tests (wiki: Mockups plugin).
//
// A mockup is one file of `.papote/mockups/`, of one of three kinds, told by its extension:
//
// - `ui` (`.ui.json`): a tree of Papote's own `ui-*` components, as JSON. The Mockups tab draws it
//   live, with the real components; elsewhere it is drawn as a picture that looks like them.
// - `wireframe` (`.salt`): a wireframe in PlantUML Salt's notation, as the Diagrams plugin reads it.
// - `html` (`.html`): a page in HTML and CSS. No script runs and nothing is loaded.
//
// The file's text is exactly what a fenced block holds: a `mockup-ui`, `mockup-wireframe` or
// `mockup-html` block (or `mockup`, which tells the kind from the text) draws the same picture in
// any Markdown document Papote shows: a Wiki page, a reply, a Dashboard note.

export type Kind = "ui" | "wireframe" | "html";

export const KINDS: readonly Kind[] = ["ui", "wireframe", "html"];

/** The fence language that names a kind. */
export const FENCE_LANGS: Readonly<Record<Kind, string>> = { ui: "mockup-ui", wireframe: "mockup-wireframe", html: "mockup-html" };

/** The language whose kind is told from the text. */
export const AUTO_LANG = "mockup";

/** The largest source drawn, in characters (the shell sends at most 256 KiB). */
export const MAX_SOURCE = 200_000;

export function isKind(value: unknown): value is Kind {
  return value === "ui" || value === "wireframe" || value === "html";
}

/** The kind a fence language names, `null` for `mockup` (told from the text) or another language. */
export function kindOfLang(lang: string): Kind | null {
  for (const kind of KINDS) if (FENCE_LANGS[kind] === lang) return kind;
  return null;
}

/**
 * The kind of a text with no kind named: JSON is `ui`, a text opening with `<` is `html`, anything
 * else a wireframe (Salt opens with `{` too, but is not JSON).
 */
export function detectKind(source: string): Kind {
  const text = source.trim();
  if (text.startsWith("<")) return "html";
  if (text.startsWith("{") || text.startsWith("[")) {
    try {
      JSON.parse(text);
      return "ui";
    } catch {
      return "wireframe";
    }
  }
  return "wireframe";
}

/** `text` as a fenced block of language `lang`, its fence longer than any run of backticks inside. */
export function fence(lang: string, text: string): string {
  const longest = Math.max(2, ...[...text.matchAll(/`+/g)].map((m) => m[0].length));
  const marks = "`".repeat(longest + 1);
  const body = text.endsWith("\n") ? text : `${text}\n`;
  return `${marks}${lang}\n${body}${marks}`;
}

/** `source` as a fenced block of `kind`, which draws its picture. */
export function fenceOf(kind: Kind, source: string): string {
  return fence(FENCE_LANGS[kind], source);
}

/**
 * One segment of an id percent-encoded as the backend's `encoded` does (all but letters, digits
 * and `-._~`), so `(`, `)` and spaces cannot end a Markdown link's destination.
 */
function encodeSegment(segment: string): string {
  return encodeURIComponent(segment).replace(/[!'()*]/g, (c) => `%${(c.codePointAt(0) ?? 0).toString(16).toUpperCase()}`);
}

/** The `mockup:` link of a mockup's id: `mockup:auth/Sign%20in`. */
export function mockupLink(id: string): string {
  return `mockup:${id.split("/").map(encodeSegment).join("/")}`;
}

/** A Markdown link to a mockup, its name as the text (brackets and backslashes escaped). */
export function markdownLink(name: string, id: string): string {
  const text = name.replace(/[\\[\]]/g, String.raw`\$&`);
  return `[${text}](${mockupLink(id)})`;
}

// The `ui` kind: a tree of components.

/** One node of a `ui` mockup: text, or a component with its props and children. */
export type UiNode = string | UiElement;

export interface UiElement {
  tag: UiTag;
  props: Record<string, unknown>;
  children: UiNode[];
}

/**
 * The components a `ui` mockup may use, each with the props it keeps: a subset of `@papote/plugin`'s
 * `COMPONENTS` (a test holds it so). Left out: what opens over the page (menus, popovers, dialogs),
 * what loads or reaches anything (editors, logs, slots, the browser, file pickers), and the lists
 * the shell fills on demand. Props that act (keys, menus, links) are left out too.
 */
export const UI_PROPS = {
  "ui-stack": ["gap", "align", "pad", "padInline", "padBlock"],
  "ui-row": ["gap", "align", "justify", "wrap", "pad", "padInline", "padBlock"],
  "ui-divider": [],
  "ui-text": ["tone", "size", "emphasis"],
  "ui-heading": ["level", "tone", "size", "emphasis"],
  "ui-code": [],
  "ui-badge": ["icon", "tone"],
  "ui-chip": ["icon", "tone", "selected", "disabled", "caret", "size", "label", "mono", "dashed"],
  "ui-button": ["tone", "size", "emphasis", "icon", "disabled", "label"],
  "ui-icon-button": ["icon", "label", "tone", "size", "disabled"],
  "ui-link": ["tone", "emphasis", "truncate"],
  "ui-text-field": ["label", "labelHidden", "placeholder", "value", "disabled", "search", "keyHint"],
  "ui-text-area": ["label", "placeholder", "value", "disabled", "rows"],
  "ui-spinner": ["label"],
  "ui-segmented": ["value", "options", "label", "disabled"],
  "ui-select": ["value", "options", "label", "placeholder", "disabled"],
  "ui-checkbox": ["checked", "indeterminate", "label", "disabled", "detail", "badge", "done"],
  "ui-radio-group": ["value", "options", "label", "disabled"],
  "ui-switch": ["checked", "label", "disabled"],
  "ui-tabs": ["label"],
  "ui-tab": ["key", "label", "icon", "dot", "lock", "preview", "closable", "current"],
  "ui-rail": ["label", "side", "orientation"],
  "ui-rail-item": ["key", "label", "icon", "detail", "badge", "badgeTone", "pressed"],
  "ui-splitter": ["label", "value", "direction"],
  "ui-markdown": ["text"],
  "ui-grid": ["columns", "gap", "fold"],
  "ui-grid-cell": ["column", "row", "columns", "rows"],
  "ui-panel": ["label", "tone", "missing"],
  "ui-scroll": ["label"],
  "ui-table": ["label", "columns"],
  "ui-table-row": [],
  "ui-progress": ["label", "value", "max", "tone"],
  "ui-empty": ["title", "text", "icon"],
  "ui-avatar": ["name", "label", "shape", "size"],
} as const satisfies Record<string, readonly string[]>;

export type UiTag = keyof typeof UI_PROPS;

export const UI_TAGS = Object.keys(UI_PROPS) as UiTag[];

/** Tags that hold no children. */
const LEAVES: ReadonlySet<string> = new Set([
  "ui-divider", "ui-icon-button", "ui-text-field", "ui-text-area", "ui-spinner", "ui-segmented", "ui-select", "ui-checkbox",
  "ui-radio-group", "ui-switch", "ui-tab", "ui-rail-item", "ui-markdown", "ui-progress", "ui-avatar",
]);

/** Tags that hold only some tags, and tags that stand only in one. */
const ONLY: Readonly<Record<string, readonly string[]>> = { "ui-tabs": ["ui-tab"], "ui-rail": ["ui-rail-item", "ui-divider"], "ui-table": ["ui-table-row"] };
const WITHIN: Readonly<Record<string, readonly string[]>> = { "ui-tab": ["ui-tabs"], "ui-rail-item": ["ui-rail"], "ui-table-row": ["ui-table"], "ui-grid-cell": ["ui-grid"] };

/** Props that are required, with what stands in when the mockup leaves them out. */
const REQUIRED: Readonly<Record<string, Readonly<Record<string, unknown>>>> = {
  "ui-icon-button": { icon: "circle", label: "Button" },
  "ui-segmented": { label: "Choice", options: [] },
  "ui-select": { label: "Choice", options: [] },
  "ui-checkbox": { label: "" },
  "ui-radio-group": { label: "Choice", options: [] },
  "ui-switch": { label: "" },
  "ui-tabs": { label: "Tabs" },
  "ui-tab": { label: "Tab" },
  "ui-rail": { label: "Panes" },
  "ui-rail-item": { label: "Pane" },
  "ui-splitter": { label: "Resize" },
  "ui-scroll": { label: "Scrolled" },
  "ui-table": { label: "Table", columns: [] },
  "ui-progress": { label: "Progress" },
  "ui-empty": { title: "Nothing yet" },
  "ui-avatar": { name: "?" },
  "ui-markdown": { text: "" },
  "ui-grid": { columns: 2 },
};

export const MAX_UI_NODES = 5000;
export const MAX_UI_DEPTH = 40;
export const DEFAULT_UI_WIDTH = 960;
export const DEFAULT_HTML_WIDTH = 1024;
export const MIN_WIDTH = 240;
export const MAX_WIDTH = 2400;

export interface UiMockup {
  width: number;
  root: UiElement;
}

export type Parsed<T> = { ok: true; value: T } | { ok: false; message: string };

function tagOf(raw: unknown): UiTag | null {
  if (typeof raw !== "string") return null;
  const tag = raw.startsWith("ui-") ? raw : `ui-${raw}`;
  return Object.hasOwn(UI_PROPS, tag) ? (tag as UiTag) : null;
}

export function clampWidth(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, value))) : fallback;
}

/** An option's value: its `value`, else its `label`. */
function optionValue(r: Record<string, unknown>): string | null {
  if (typeof r.value === "string") return r.value;
  return typeof r.label === "string" ? r.label : null;
}

/**
 * A node's `children` as a list: none (absent or `null`, as the backend's check reads it), a list,
 * or one child alone. test/ui-cases.json holds the shapes both must read alike.
 */
function childList(children: unknown): unknown[] {
  if (children === undefined || children === null) return [];
  return Array.isArray(children) ? children : [children];
}

/** A prop's value kept only if it is plain data: text, a number, a yes or no, or the lists `options` and `columns` take. */
function cleanValue(name: string, value: unknown): unknown {
  if (typeof value === "string") return value.slice(0, 20_000);
  if (typeof value === "boolean") return value;
  if (typeof value === "number") return Number.isFinite(value) ? value : undefined;
  if (name === "value" && value === null) return null;
  if (name === "options" && Array.isArray(value)) {
    return value.slice(0, 200).flatMap((o: unknown) => {
      if (typeof o === "string") return [{ value: o, label: o }];
      if (typeof o !== "object" || o === null) return [];
      const r = o as Record<string, unknown>;
      const v = optionValue(r);
      if (v === null) return [];
      const option: Record<string, string> = { value: v, label: typeof r.label === "string" ? r.label : v };
      if (typeof r.detail === "string") option.detail = r.detail;
      if (typeof r.badge === "string") option.badge = r.badge;
      return [option];
    });
  }
  if (name === "columns" && Array.isArray(value)) {
    return value.slice(0, 64).flatMap((c: unknown) => {
      if (typeof c === "string") return [{ label: c }];
      if (typeof c !== "object" || c === null || typeof (c as { label?: unknown }).label !== "string") return [];
      const r = c as { label: string; align?: unknown };
      return [r.align === "end" ? { label: r.label, align: "end" } : { label: r.label }];
    });
  }
  return undefined;
}

/** The props a component keeps, from what the mockup gave; the required ones filled in. */
function readProps(tag: UiTag, raw: unknown): Record<string, unknown> {
  const props: Record<string, unknown> = { ...REQUIRED[tag] };
  const given = typeof raw === "object" && raw !== null && !Array.isArray(raw) ? (raw as Record<string, unknown>) : {};
  const allowed: readonly string[] = UI_PROPS[tag];
  for (const name of allowed) {
    const value = cleanValue(name, given[name]);
    if (value !== undefined) props[name] = value;
  }
  return props;
}

class UiReader {
  count = 0;

  node(raw: unknown, parent: string | null, depth: number, where: string): UiNode | null {
    if (typeof raw === "string" || typeof raw === "number") return String(raw);
    if (depth > MAX_UI_DEPTH) throw new Error(`${where}: nested deeper than ${MAX_UI_DEPTH} components`);
    if (++this.count > MAX_UI_NODES) throw new Error(`more than ${MAX_UI_NODES} components`);
    if (typeof raw !== "object" || raw === null || Array.isArray(raw)) throw new Error(`${where}: a node is text or an object with a "tag"`);
    const r = raw as Record<string, unknown>;
    const tag = tagOf(r.tag);
    if (tag === null) throw new Error(`${where}: ${JSON.stringify(r.tag)} is not a component a mockup may use; use one of ${UI_TAGS.join(", ")}`);
    const within = WITHIN[tag];
    if (within && (parent === null || !within.includes(parent))) throw new Error(`${where}: ${tag} stands only in ${within.join(" or ")}`);
    const props = readProps(tag, r.props);
    const children: UiNode[] = [];
    const rawChildren = childList(r.children);
    if (rawChildren.length > 0 && LEAVES.has(tag)) throw new Error(`${where}: ${tag} holds no children; give it props instead`);
    const only = ONLY[tag];
    rawChildren.forEach((child, i) => {
      const read = this.node(child, tag, depth + 1, `${where} › ${tag}[${i}]`);
      if (read === null) return;
      if (only && (typeof read === "string" || !only.includes(read.tag))) throw new Error(`${where} › ${tag}[${i}]: ${tag} holds only ${only.join(" and ")}`);
      children.push(read);
    });
    return { tag, props, children };
  }
}

/**
 * Reads a `ui` mockup: `{ "width": 960, "root": node }`, or a node alone. A node is text, or
 * `{ "tag": "ui-stack", "props": { … }, "children": [ … ] }` (`stack` is `ui-stack`). Props a
 * component does not keep are left out; an unknown component, or one in the wrong place, is refused.
 */
export function parseUi(source: string): Parsed<UiMockup> {
  if (source.length > MAX_SOURCE) return { ok: false, message: `The mockup is longer than ${MAX_SOURCE} characters.` };
  let json: unknown;
  try {
    json = JSON.parse(source);
  } catch (e) {
    return { ok: false, message: `The mockup is not JSON: ${e instanceof Error ? e.message : String(e)}` };
  }
  const wrapped = typeof json === "object" && json !== null && !Array.isArray(json) && "root" in json;
  const top = wrapped ? (json as Record<string, unknown>) : { root: json };
  try {
    const root = new UiReader().node(top.root, null, 0, "root");
    if (root === null || typeof root === "string") return { ok: false, message: "The mockup's root is a component, not text." };
    return { ok: true, value: { width: clampWidth(top.width, DEFAULT_UI_WIDTH), root } };
  } catch (e) {
    return { ok: false, message: e instanceof Error ? e.message : String(e) };
  }
}

// The `html` kind: its size.

/**
 * The `<meta …>` tags of a page, each from its `<meta` to the first `>`. Found with `indexOf` in one
 * pass: a pattern for them is quadratic on a text of many `<meta ` with no `>`.
 */
function metaTags(source: string): string[] {
  const tags: string[] = [];
  const open = /<meta\s/gi;
  for (;;) {
    const found = open.exec(source);
    if (found === null) return tags;
    const end = source.indexOf(">", found.index);
    if (end < 0) return tags;
    tags.push(source.slice(found.index, end + 1));
    open.lastIndex = end + 1;
  }
}

/**
 * The size an HTML mockup asks for: `<meta name="mockup-size" content="390x844">` (a width, and a
 * least height) or `content="1280"`; else 1024 wide, as tall as its content.
 */
export function htmlSize(source: string): { width: number; minHeight: number } {
  const meta = metaTags(source).find((tag) => /name\s*=\s*["']?mockup-size/i.test(tag)) ?? "";
  const content = /content\s*=\s*(?:["']\s*)?(\d{2,4})(?:\s*[x×]\s*(\d{2,5}))?/i.exec(meta);
  if (!content) return { width: DEFAULT_HTML_WIDTH, minHeight: 0 };
  const height = content[2] === undefined ? 0 : Math.min(8000, Number(content[2]));
  return { width: clampWidth(Number(content[1]), DEFAULT_HTML_WIDTH), minHeight: height };
}
