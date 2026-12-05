// A `ui` mockup's tree as HTML: one small renderer per component, in the look `uiCss` gives them.
// Pure: every piece of the mockup's text is escaped.

import type { UiElement, UiNode, UiTag } from "../shared/format.ts";
import type { Theme } from "./theme.ts";
import { ALIGN, JUSTIFY, escapeHtml, glyph, hue, initials, inset, look, miniMarkdown, off, optionsOf, pick, step, str, tone, valueOrPlaceholder, when } from "./uiParts.ts";

type Props = Record<string, unknown>;
type Render = (el: UiElement, w: Writer) => string;

const kids = (el: UiElement, w: Writer): string => w.children(el.children);
const label = (p: Props): string => escapeHtml(str(p.label));

function stack(el: UiElement, w: Writer): string {
  const p = el.props;
  const align = p.align ? `align-items:${pick(ALIGN, str(p.align)) ?? "stretch"};` : "";
  return `<div class="p-stack" style="gap:${step(p.gap)}px;${inset(p)}${align}">${kids(el, w)}</div>`;
}

function row(el: UiElement, w: Writer): string {
  const p = el.props;
  const align = pick(ALIGN, str(p.align)) ?? "center";
  const justify = pick(JUSTIFY, str(p.justify)) ?? "flex-start";
  const wrap = when(p.wrap === true, "flex-wrap:wrap;");
  return `<div class="p-row" style="gap:${step(p.gap)}px;${inset(p)}align-items:${align};justify-content:${justify};${wrap}">${kids(el, w)}</div>`;
}

function heading(el: UiElement, w: Writer): string {
  const p = el.props;
  const level = typeof p.level === "number" && p.level >= 1 && p.level <= 6 ? p.level : 2;
  return `<div class="p-h p-h${Math.min(level, 4)}${look(p)}">${kids(el, w)}</div>`;
}

function badge(el: UiElement, w: Writer): string {
  return `<span class="p-badge${tone(el.props.tone)}">${glyph(el.props.icon)}${kids(el, w)}</span>`;
}

function chip(el: UiElement, w: Writer): string {
  const p = el.props;
  const classes = [
    tone(p.tone),
    when(p.selected === true, " p-on"),
    when(p.dashed === true, " p-dashed"),
    when(p.mono === true, " p-mono"),
    when(p.size === "large", " s-large"),
    off(p),
  ].join("");
  const caret = when(p.caret === true, '<span class="p-caret">▾</span>');
  return `<span class="p-chip${classes}">${glyph(p.icon)}${label(p)}${kids(el, w)}${caret}</span>`;
}

function button(el: UiElement, w: Writer): string {
  const p = el.props;
  const text = el.children.length > 0 ? kids(el, w) : label(p);
  return `<span class="p-btn${look(p)}${off(p)}">${glyph(p.icon)}${text}</span>`;
}

function iconButton(el: UiElement): string {
  const p = el.props;
  const small = when(p.size === "small", " s-small");
  return `<span class="p-btn p-icon-btn e-low${tone(p.tone)}${small}${off(p)}" title="${label(p)}">${glyph(p.icon) || "◦"}</span>`;
}

/** A labelled field around its box, the label hidden when `labelHidden` says so. */
function field(p: Props, box: string): string {
  const text = str(p.label);
  const head = text !== "" && p.labelHidden !== true ? `<div class="p-label">${escapeHtml(text)}</div>` : "";
  return `<div class="p-field${off(p)}">${head}${box}</div>`;
}

function textField(el: UiElement): string {
  const p = el.props;
  const hint = str(p.keyHint) === "" ? "" : `<span class="p-kbd">${escapeHtml(str(p.keyHint))}</span>`;
  const search = p.search === true ? glyph("search") : "";
  return field(p, `<div class="p-box">${search}<span class="p-grow">${valueOrPlaceholder(p)}</span>${hint}</div>`);
}

function textArea(el: UiElement): string {
  const p = el.props;
  const rows = typeof p.rows === "number" ? Math.min(20, Math.max(1, Math.round(p.rows))) : 3;
  return field(p, `<div class="p-box p-area" style="min-height:${rows * 20 + 12}px">${valueOrPlaceholder(p)}</div>`);
}

function spinner(el: UiElement): string {
  const text = el.props.label ? `<span class="e-low">${label(el.props)}</span>` : "";
  return `<span class="p-row" style="gap:8px;align-items:center"><span class="p-spin"></span>${text}</span>`;
}

function segmented(el: UiElement): string {
  const p = el.props;
  const options = optionsOf(p.options).map((o) => `<span class="${o.value === p.value ? "p-on" : ""}">${escapeHtml(o.label)}</span>`);
  return `<span class="p-seg${off(p)}">${options.join("")}</span>`;
}

function select(el: UiElement): string {
  const p = el.props;
  const chosen = optionsOf(p.options).find((o) => o.value === p.value);
  const shown = chosen ? escapeHtml(chosen.label) : `<span class="p-ph">${escapeHtml(str(p.placeholder))}</span>`;
  return field(p, `<div class="p-box"><span class="p-grow">${shown}</span><span class="p-caret">▾</span></div>`);
}

/** A checkbox, a radio button or a switch with its label, detail and badge. */
function choice(mark: string, p: Props): string {
  const badgeHtml = p.badge ? `<span class="p-badge">${escapeHtml(str(p.badge))}</span>` : "";
  const detail = p.detail ? `<div class="e-low s-small">${escapeHtml(str(p.detail))}</div>` : "";
  return `<div class="p-choice${off(p)}">${mark}<div><div class="p-row" style="gap:6px">${label(p)}${badgeHtml}</div>${detail}</div></div>`;
}

function checkbox(el: UiElement): string {
  const p = el.props;
  let mark = "";
  if (p.indeterminate === true) mark = "−";
  else if (p.checked === true) mark = "✓";
  return choice(`<span class="p-check${when(mark !== "", " p-on")}">${mark}</span>`, p);
}

function radioGroup(el: UiElement): string {
  const p = el.props;
  const head = p.label ? `<div class="p-label">${label(p)}</div>` : "";
  const radios = optionsOf(p.options).map((o) =>
    choice(`<span class="p-radio${when(o.value === p.value, " p-on")}"></span>`, { label: o.label, detail: o.detail, badge: o.badge, disabled: p.disabled }),
  );
  return `<div class="p-stack" style="gap:6px">${head}${radios.join("")}</div>`;
}

function switchHtml(el: UiElement): string {
  return choice(`<span class="p-switch${when(el.props.checked === true, " p-on")}"><span></span></span>`, el.props);
}

function tab(el: UiElement): string {
  const p = el.props;
  const classes = `${when(p.current === true, " p-on")}${when(p.preview === true, " p-preview")}`;
  const dot = when(p.dot === true, '<span class="p-dot">●</span>');
  const lock = when(p.lock === true, glyph("lock"));
  const close = when(p.closable === true, '<span class="p-x">×</span>');
  return `<span class="p-tab${classes}">${glyph(p.icon)}${label(p)}${dot}${lock}${close}</span>`;
}

function railItem(el: UiElement): string {
  const p = el.props;
  const symbol = glyph(p.icon) || escapeHtml(str(p.label).slice(0, 1));
  const badgeHtml = p.badge ? `<span class="p-rail-badge${tone(p.badgeTone)}">${escapeHtml(str(p.badge).slice(0, 4))}</span>` : "";
  return `<span class="p-rail-item${when(p.pressed === true, " p-on")}" title="${label(p)}">${symbol}<span class="p-rail-label">${label(p)}</span>${badgeHtml}</span>`;
}

function splitter(el: UiElement, w: Writer): string {
  const p = el.props;
  const share = typeof p.value === "number" ? Math.min(90, Math.max(10, p.value)) : 50;
  const [a, b] = el.children;
  const column = p.direction === "column";
  const pane = "min-width:0;min-height:0;overflow:hidden";
  const first = a === undefined ? "" : w.node(a);
  const second = b === undefined ? "" : w.node(b);
  const bar = `<div class="p-split-bar${when(column, " p-split-col")}"></div>`;
  return `<div class="p-split" style="flex-direction:${column ? "column" : "row"}"><div style="flex:0 0 ${share}%;${pane}">${first}</div>${bar}<div style="flex:1 1 0;${pane}">${second}</div></div>`;
}

function grid(el: UiElement, w: Writer): string {
  const p = el.props;
  const columns = typeof p.columns === "number" ? Math.min(12, Math.max(1, Math.round(p.columns))) : 2;
  return `<div class="p-grid" style="grid-template-columns:repeat(${columns},minmax(0,1fr));gap:${step(p.gap, 8)}px">${kids(el, w)}</div>`;
}

/** A grid line and span: `start / span n`, the start `auto` when it is not a number. */
function place(start: unknown, span: unknown): string {
  const from = typeof start === "number" ? Math.max(1, Math.round(start)) : "auto";
  const width = typeof span === "number" ? Math.max(1, Math.round(span)) : 1;
  return `${from} / span ${width}`;
}

function gridCell(el: UiElement, w: Writer): string {
  const p = el.props;
  return `<div style="grid-column:${place(p.column, p.columns)};grid-row:${place(p.row, p.rows)};min-width:0">${kids(el, w)}</div>`;
}

function panel(el: UiElement, w: Writer): string {
  const p = el.props;
  const notice = when(Boolean(p.tone) && p.tone !== "neutral", " p-notice");
  return `<div class="p-panel${tone(p.tone)}${notice}${when(p.missing === true, " p-missing")}">${kids(el, w)}</div>`;
}

function table(el: UiElement, w: Writer): string {
  const columns = Array.isArray(el.props.columns) ? (el.props.columns as { label: string; align?: string }[]) : [];
  const end = (align?: string) => when(align === "end", ' class="p-end"');
  const head = columns.map((c) => `<th${end(c.align)}>${escapeHtml(c.label)}</th>`).join("");
  const cells = (cellNodes: UiNode[]) => cellNodes.map((cell, i) => `<td${end(columns[i]?.align)}>${w.node(cell)}</td>`).join("");
  const rows = el.children.map((r) => (typeof r === "string" ? "" : `<tr>${cells(r.children)}</tr>`)).join("");
  return `<table class="p-table"><thead><tr>${head}</tr></thead><tbody>${rows}</tbody></table>`;
}

function progress(el: UiElement): string {
  const p = el.props;
  const max = typeof p.max === "number" && p.max > 0 ? p.max : 100;
  const value = typeof p.value === "number" ? p.value : null;
  const share = value === null ? 30 : Math.min(100, Math.max(0, (value / max) * 100));
  return `<div class="p-progress${tone(p.tone)}"><span style="width:${share}%;${when(value === null, "opacity:0.5;")}"></span></div>`;
}

function empty(el: UiElement, w: Writer): string {
  const p = el.props;
  const icon = p.icon ? glyph(p.icon, "p-ic p-big") : "";
  const text = p.text ? `<div class="e-low">${escapeHtml(str(p.text))}</div>` : "";
  return `<div class="p-empty">${icon}<div class="p-h p-h3">${escapeHtml(str(p.title))}</div>${text}<div class="p-row" style="gap:8px;justify-content:center">${kids(el, w)}</div></div>`;
}

function avatarSize(size: unknown): number {
  if (size === "small") return 20;
  return size === "large" ? 40 : 28;
}

function avatar(el: UiElement, w: Writer): string {
  const p = el.props;
  const name = str(p.name);
  const size = avatarSize(p.size);
  const fill = `hsl(${hue(name)} 45% ${w.theme.dark ? 35 : 82}%)`;
  const radius = p.shape === "square" ? "6px" : "50%";
  return `<span class="p-avatar" style="width:${size}px;height:${size}px;font-size:${Math.round(size * 0.42)}px;background:${fill};border-radius:${radius}">${escapeHtml(initials(name))}</span>`;
}

const RENDER: Record<UiTag, Render> = {
  "ui-stack": stack,
  "ui-row": row,
  "ui-divider": () => `<div class="p-divider"></div>`,
  "ui-text": (el, w) => `<div class="p-text${look(el.props)}">${kids(el, w)}</div>`,
  "ui-heading": heading,
  "ui-code": (el, w) => `<code class="p-code">${kids(el, w)}</code>`,
  "ui-badge": badge,
  "ui-chip": chip,
  "ui-button": button,
  "ui-icon-button": iconButton,
  "ui-link": (el, w) => `<span class="p-link${tone(el.props.tone)}">${kids(el, w)}</span>`,
  "ui-text-field": textField,
  "ui-text-area": textArea,
  "ui-spinner": spinner,
  "ui-segmented": segmented,
  "ui-select": select,
  "ui-checkbox": checkbox,
  "ui-radio-group": radioGroup,
  "ui-switch": switchHtml,
  "ui-tabs": (el, w) => `<div class="p-tabs">${kids(el, w)}</div>`,
  "ui-tab": tab,
  "ui-rail": (el, w) => `<div class="p-rail${when(el.props.orientation === "horizontal", " p-rail-h")}">${kids(el, w)}</div>`,
  "ui-rail-item": railItem,
  "ui-splitter": splitter,
  "ui-markdown": (el) => miniMarkdown(str(el.props.text)),
  "ui-grid": grid,
  "ui-grid-cell": gridCell,
  "ui-panel": panel,
  "ui-scroll": (el, w) => `<div class="p-scroll">${kids(el, w)}</div>`,
  "ui-table": table,
  "ui-table-row": () => "",
  "ui-progress": progress,
  "ui-empty": empty,
  "ui-avatar": avatar,
};

export class Writer {
  readonly theme: Theme;

  constructor(theme: Theme) {
    this.theme = theme;
  }

  children(nodes: readonly UiNode[]): string {
    return nodes.map((n) => this.node(n)).join("");
  }

  node(node: UiNode): string {
    return typeof node === "string" ? escapeHtml(node) : this.element(node);
  }

  element(el: UiElement): string {
    return RENDER[el.tag](el, this);
  }
}
