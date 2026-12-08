// What a plugin's render frame may answer to a fenced block, beyond SVG text (wiki: Diagrams plugin ›
// The core: render frames). The frame is sandboxed and untrusted, so each answer is read strictly
// here before anything is drawn:
//
// - **SVG text**: as before; the shell cleans it (svgClean.ts).
// - **`{ "papoteUi": 1, "width": n, "root": { tag, props, children } }`**: a tree of components the
//   shell draws itself with the real components, apart and inert (UiPicture.tsx), so a plugin need
//   not re-draw each component as HTML. Only the static components below, only plain props; at
//   most MAX_PICTURE_NODES nodes, MAX_PICTURE_DEPTH deep. What opens over the page, loads or reaches
//   anything (menus, dialogs, editors, logs, slots, the browser) is not in the list, and a prop that
//   acts (a key, a menu, a link's target) is dropped.
// - **`{ "papoteFence": 1, "lang": "salt", "source": "…" }`**: draw this text as another language's
//   block, by the plugin that draws it in this workspace (the Diagrams plugin's `salt`), once: what
//   that frame answers must be SVG or a tree, never another hand-over.
//
// Pure: no DOM, no Solid. Objects are built without a prototype, so a `__proto__` key (which
// `JSON.parse` keeps) is a plain prop, never the object's prototype.

import { ROOT_ID, type WireNode } from "@papote/plugin";
import { diagramWords } from "./diagramStrings";

/** The widest and narrowest picture a tree may ask for, in pixels. */
export const MIN_PICTURE_WIDTH = 240;
export const MAX_PICTURE_WIDTH = 2400;
/** The most nodes and the deepest nesting of a drawn tree. */
export const MAX_PICTURE_NODES = 5000;
export const MAX_PICTURE_DEPTH = 40;
/** The longest text a node holds; the rest is cut. */
const MAX_TEXT = 20_000;

/** The components a drawn tree may use: the static ones. Anything else is refused whole. */
export const PICTURE_TAGS: ReadonlySet<string> = new Set([
  "ui-stack", "ui-row", "ui-divider", "ui-text", "ui-heading", "ui-code", "ui-badge", "ui-chip", "ui-button", "ui-icon-button",
  "ui-link", "ui-text-field", "ui-text-area", "ui-spinner", "ui-segmented", "ui-select", "ui-checkbox", "ui-radio-group",
  "ui-switch", "ui-tabs", "ui-tab", "ui-rail", "ui-rail-item", "ui-splitter", "ui-markdown", "ui-grid", "ui-grid-cell",
  "ui-panel", "ui-scroll", "ui-table", "ui-table-row", "ui-progress", "ui-empty", "ui-avatar",
]);

/** Props dropped from every node: they act, or name a place to load from. */
const ACTING = new Set(["menu", "menuContext", "keys", "scope", "autoFocus", "src", "href", "link", "route", "source", "feed", "page", "handle"]);

/** A tree to draw, as a wire node ready for a tree's `insert`, and the width to draw it at. */
export interface UiPictureAnswer {
  kind: "ui";
  width: number;
  node: WireNode;
}

/** An SVG answer, not yet cleaned. */
export interface SvgAnswer {
  kind: "svg";
  text: string;
}

/** A hand-over to the plugin that draws `lang`. */
export interface FenceAnswer {
  kind: "fence";
  lang: string;
  source: string;
}

export type FrameAnswer = SvgAnswer | UiPictureAnswer | FenceAnswer;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Plain JSON only: a prop of any other kind is dropped, a string cut, a deep value cut off. */
function plain(value: unknown, depth = 0): unknown {
  if (value === null || typeof value === "boolean") return value;
  if (typeof value === "number") return Number.isFinite(value) ? value : null;
  if (typeof value === "string") return value.slice(0, MAX_TEXT);
  if (depth >= 4) return null;
  if (Array.isArray(value)) return (value as unknown[]).slice(0, 200).map((v) => plain(v, depth + 1));
  if (isRecord(value)) {
    const out = Object.create(null) as Record<string, unknown>;
    for (const [k, v] of Object.entries(value).slice(0, 50)) if (!ACTING.has(k)) out[k] = plain(v, depth + 1);
    return out;
  }
  return null;
}

/** What building one tree has counted: the nodes made, for the ids and the cap. */
class Builder {
  count = 0;

  next(): string {
    if (++this.count > MAX_PICTURE_NODES) throw new Error(diagramWords.t("answer.tooMany", { max: MAX_PICTURE_NODES }));
    return `pic${this.count}`;
  }

  node(raw: unknown, depth: number, path: string): WireNode {
    if (depth > MAX_PICTURE_DEPTH) throw new Error(diagramWords.t("answer.tooDeep", { max: MAX_PICTURE_DEPTH }));
    if (typeof raw === "string") return { id: this.next(), kind: "text", data: raw.slice(0, MAX_TEXT) };
    if (!isRecord(raw) || typeof raw.tag !== "string") throw new Error(diagramWords.t("answer.noTag"));
    const tag = raw.tag;
    if (!PICTURE_TAGS.has(tag)) throw new Error(diagramWords.t("answer.refusedTag", { tag }));
    const props = Object.create(null) as Record<string, unknown>;
    if (isRecord(raw.props)) {
      for (const [name, value] of Object.entries(raw.props)) if (!ACTING.has(name)) props[name] = plain(value);
    }
    // What the shell needs that a picture does not say: a key for each tab and rail item, and a link that goes nowhere.
    if ((tag === "ui-tab" || tag === "ui-rail-item") && typeof props.key !== "string") props.key = path;
    if (tag === "ui-link") props.href = "#";
    const list = Array.isArray(raw.children) ? (raw.children as unknown[]) : [];
    const id = this.next();
    const children = list.map((c, i) => this.node(c, depth + 1, `${path}.${String(i)}`));
    return { id, kind: "element", tag, props, events: [], children };
  }
}

/** The tree `raw` as a wire node; throws the reason when it is not a drawable tree. */
export function pictureNode(raw: unknown): WireNode {
  return new Builder().node(raw, 0, "p");
}

/**
 * Reads a frame's answer: SVG text as it is, a `{ papoteUi }` or `{ papoteFence }` object as what it
 * says. Throws the reason (one sentence, shown under the block) when a JSON answer is malformed.
 */
export function readFrameAnswer(text: string): FrameAnswer {
  if (!text.trimStart().startsWith("{")) return { kind: "svg", text };
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new Error(diagramWords.t("answer.neither"));
  }
  if (!isRecord(parsed)) throw new Error(diagramWords.t("answer.neither"));
  if (parsed.papoteUi === 1) {
    if (!isRecord(parsed.root)) throw new Error(diagramWords.t("answer.rootNotComponent"));
    const width = typeof parsed.width === "number" && Number.isFinite(parsed.width) ? parsed.width : 960;
    return { kind: "ui", width: Math.round(Math.min(MAX_PICTURE_WIDTH, Math.max(MIN_PICTURE_WIDTH, width))), node: pictureNode(parsed.root) };
  }
  if (parsed.papoteFence === 1) {
    const { lang, source } = parsed;
    if (typeof lang !== "string" || !/^[A-Za-z][A-Za-z0-9_-]{0,31}$/.test(lang) || typeof source !== "string") {
      throw new Error(diagramWords.t("answer.noLang"));
    }
    return { kind: "fence", lang, source };
  }
  throw new Error(diagramWords.t("answer.neither"));
}

/** The record that puts a tree in an empty `ViewTree`: its one root child. */
export function pictureRecords(node: WireNode): unknown[] {
  return [{ op: "insert", parent: ROOT_ID, index: 0, node }];
}
