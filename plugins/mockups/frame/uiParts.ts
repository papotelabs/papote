// The small pieces `uiTags.ts` builds a `ui` mockup's HTML from: escaping, the spacing scale, the
// symbols that stand for icons, and the reading of loosely typed props. Pure: text in, text out.

export function escapeHtml(text: string): string {
  return text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

/** The spacing scale, in pixels, by step. */
const STEP = [0, 4, 8, 12, 16, 24, 32];
export const step = (value: unknown, fallback = 0): number =>
  typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 6 ? (STEP[value] ?? fallback) : fallback;

/** A few Lucide names as plain symbols, drawn in the text's colour (`︎` asks for text, not emoji). */
const GLYPHS: Readonly<Record<string, string>> = {
  plus: "+", minus: "−", x: "×", check: "✓", "chevron-down": "⌄", "chevron-up": "⌃", "chevron-right": "›", "chevron-left": "‹",
  "arrow-right": "→", "arrow-left": "←", "arrow-up": "↑", "arrow-down": "↓", search: "⌕", settings: "⚙︎", "refresh-cw": "↻",
  "rotate-cw": "↻", "external-link": "↗", ellipsis: "⋯", "more-horizontal": "⋯", "more-vertical": "⋮", menu: "☰", star: "☆",
  heart: "♡", info: "ⓘ", "alert-triangle": "⚠︎", "triangle-alert": "⚠︎", "circle-alert": "ⓘ", home: "⌂", house: "⌂",
  play: "▶︎", square: "□", circle: "○", "circle-check": "✓", "file-text": "▤", file: "▯", folder: "▭", copy: "⧉", pencil: "✎",
  "trash-2": "⌫", trash: "⌫", send: "➤", "message-square": "▢", user: "◍", users: "◍", bell: "◔", lock: "⚿", calendar: "▦",
  clock: "◷", filter: "⧩", download: "⤓", upload: "⤒", link: "⛓︎", sparkles: "✦", "wand-sparkles": "✦", eye: "◉",
};

/** An own entry of a lookup table: a key such as `constructor` is not one. */
export function pick(table: Readonly<Record<string, string>>, key: string): string | undefined {
  return Object.hasOwn(table, key) ? table[key] : undefined;
}

export function glyph(icon: unknown, cls = "p-ic"): string {
  if (typeof icon !== "string" || icon === "") return "";
  return `<span class="${cls}" aria-hidden="true">${escapeHtml(pick(GLYPHS, icon) ?? "◦")}</span>`;
}

export function str(value: unknown): string {
  if (typeof value === "string") return value;
  return typeof value === "number" ? String(value) : "";
}

/** `text` when `on` holds, else nothing: for the optional pieces of a class list or a tag. */
export const when = (on: boolean, text: string): string => (on ? text : "");

export const off = (p: Record<string, unknown>): string => when(p.disabled === true, " p-off");

export const tone = (value: unknown): string => (typeof value === "string" && ["primary", "success", "warning", "danger"].includes(value) ? ` t-${value}` : "");

export function look(p: Record<string, unknown>): string {
  const emphasis = p.emphasis === "low" || p.emphasis === "high" ? ` e-${p.emphasis}` : "";
  const size = p.size === "small" || p.size === "large" ? ` s-${p.size}` : "";
  return `${tone(p.tone)}${emphasis}${size}`;
}

export const ALIGN: Readonly<Record<string, string>> = { start: "flex-start", center: "center", end: "flex-end" };
export const JUSTIFY: Readonly<Record<string, string>> = { start: "flex-start", between: "space-between", end: "flex-end" };

export function inset(p: Record<string, unknown>): string {
  const all = step(p.pad);
  const inline = p.padInline === undefined ? all : step(p.padInline);
  const block = p.padBlock === undefined ? all : step(p.padBlock);
  return `padding:${block}px ${inline}px;`;
}

export interface Option {
  value: string;
  label: string;
  detail?: string;
  badge?: string;
}
export const optionsOf = (value: unknown): Option[] => (Array.isArray(value) ? (value as Option[]) : []);

/** A value's text, or the placeholder in the muted colour when there is none. */
export function valueOrPlaceholder(p: Record<string, unknown>): string {
  const value = str(p.value);
  return value === "" ? `<span class="p-ph">${escapeHtml(str(p.placeholder))}</span>` : escapeHtml(value);
}

const inlineMarkdown = (s: string): string =>
  escapeHtml(s)
    .replaceAll(/`([^`]+)`/g, '<code class="p-code">$1</code>')
    .replaceAll(/\*\*([^*]+)\*\*/g, "<b>$1</b>")
    .replaceAll(/\*([^*]+)\*/g, "<i>$1</i>")
    // Bounded, so a line of `[` with no `]` costs a few hundred steps a character, not the whole line.
    .replaceAll(/\[([^\]]{1,300})\]\([^)]{0,300}\)/g, '<span class="p-link">$1</span>');

/** A few lines of Markdown, enough for a mockup: headings, paragraphs, lists, `code`, **bold**, *italics*. */
export function miniMarkdown(text: string): string {
  const out: string[] = [];
  let list: string[] = [];
  const flush = () => {
    if (list.length > 0) out.push(`<ul>${list.map(listItemHtml).join("")}</ul>`);
    list = [];
  };
  for (const block of text.split(/\n{2,}/)) {
    for (const line of block.split("\n")) {
      const item = /^\s*[-*+]\s+(\S.*)?$/.exec(line);
      if (item) {
        list.push(item[1] ?? "");
        continue;
      }
      flush();
      const html = lineHtml(line);
      if (html !== "") out.push(html);
    }
    flush();
  }
  return `<div class="p-md">${out.join("")}</div>`;
}

const listItemHtml = (li: string): string => `<li>${inlineMarkdown(li)}</li>`;

/** A heading or a paragraph for a line that is not a list item; nothing for a blank line. */
function lineHtml(line: string): string {
  const heading = /^(#{1,6})\s+(\S.*)?$/.exec(line);
  if (heading) return `<div class="p-h p-h${Math.min((heading[1] ?? "#").length + 1, 4)}">${inlineMarkdown(heading[2] ?? "")}</div>`;
  return line.trim() === "" ? "" : `<p>${inlineMarkdown(line)}</p>`;
}

export function initials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const last = words.length > 1 ? (words.at(-1)?.[0] ?? "") : "";
  return ((words[0]?.[0] ?? "?") + last).toUpperCase();
}

export function hue(name: string): number {
  let h = 0;
  for (const ch of name) h = (h * 31 + (ch.codePointAt(0) ?? 0)) % 360;
  return h;
}
