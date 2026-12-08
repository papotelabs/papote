// ANSI escapes in a log's lines (wiki: Log widget, "ANSI colours"). Lines are stored raw; a row
// is parsed when it is drawn, from the SGR state its line starts in (`entry`, kept per line by
// the buffer as text arrives, so a colour set on one line stays on the next until reset). Every
// sequence the widget does not draw, and every control character but tab, is dropped: never shown
// as `U+FFFD` or `[0m` debris. Pure: no DOM.

/** A colour: one of the sixteen palette entries (0 to 15), or red, green, blue (0 to 255). */
export type AnsiColor = number | readonly [number, number, number];

/** The SGR state: what the text is drawn with. Frozen; {@link PLAIN} when nothing is set. */
export interface Sgr {
  readonly fg?: AnsiColor;
  readonly bg?: AnsiColor;
  readonly bold?: true;
  readonly dim?: true;
  readonly italic?: true;
  readonly underline?: true;
  readonly reverse?: true;
  readonly strike?: true;
}

export const PLAIN: Sgr = Object.freeze({});

/** A run of text drawn in one style; `link` is the address of a program's OSC 8 hyperlink around it, as written. */
export interface Segment {
  text: string;
  style: Sgr;
  link?: string;
}

const ESC = "\x1b";

/**
 * The transitions already worked out, by state and codes: a program repeats a few sequences
 * (`ESC [ 32 m`, `ESC [ 0 m`) on every line, and states are shared frozen objects, so a flood of
 * coloured output parses each distinct one once. A few per state; past that, the newest replace.
 */
const transitions = new WeakMap<Sgr, Map<string, Sgr>>();
const TRANSITIONS_PER_STATE = 64;

/** The state after the SGR codes `params` (`"1;31"`, `"38;5;208"`, `""` for a reset). */
export function applySgr(state: Sgr, params: string): Sgr {
  if (params === "" || params === "0") return PLAIN;
  let known = transitions.get(state);
  const hit = known?.get(params);
  if (hit) return hit;
  const next = computeSgr(state, params);
  if (!known) {
    known = new Map();
    transitions.set(state, known);
  }
  if (known.size >= TRANSITIONS_PER_STATE) known.clear();
  known.set(params, next);
  return next;
}

type MutableSgr = { -readonly [K in keyof Sgr]: Sgr[K] };
type FlagKey = "bold" | "dim" | "italic" | "underline" | "reverse" | "strike";

/** The codes that turn one attribute on. */
const FLAG_ON = new Map<number, FlagKey>([
  [1, "bold"],
  [2, "dim"],
  [3, "italic"],
  [4, "underline"],
  [7, "reverse"],
  [9, "strike"],
]);

/** SGR 22, 23, 24, 27 and 29: the attributes they turn off; answers whether `c` is one of them. */
function clearFlag(next: MutableSgr, c: number): boolean {
  switch (c) {
    case 22:
      delete next.bold;
      delete next.dim;
      return true;
    case 23:
      delete next.italic;
      return true;
    case 24:
      delete next.underline;
      return true;
    case 27:
      delete next.reverse;
      return true;
    case 29:
      delete next.strike;
      return true;
    default:
      return false;
  }
}

const codeOf = (p: string | undefined): number => (p === undefined || p === "" ? 0 : Number.parseInt(p, 10));

/**
 * One colon group (`38:2::255:0:0`, `4:3`): its sub-parameters belong to its first code. A colour's
 * colour-space slot (`38:2:<cs>:r:g:b`, five sub-parameters after 38) is skipped.
 */
function applyColonGroup(next: MutableSgr, group: readonly string[]): void {
  const c = codeOf(group[0]);
  if (c === 38 || c === 48) {
    const sub = group.slice(1).map(codeOf);
    const values = sub[0] === 2 && sub.length >= 5 ? [2, ...sub.slice(2)] : sub;
    applyExtended(next, c === 38 ? "fg" : "bg", values, 0);
  } else if (c === 4 && codeOf(group[1]) === 0) delete next.underline; // 4:0, no underline
  else if (c === 0) clear(next);
  else if (Number.isFinite(c)) applyCode(next, c);
}

function computeSgr(state: Sgr, params: string): Sgr {
  const parts = params === "" ? ["0"] : params.split(";");
  const codes = parts.map(codeOf);
  const next: MutableSgr = { ...state };
  for (let i = 0; i < parts.length; i += 1) {
    const part = parts[i] ?? "";
    if (part.includes(":")) {
      applyColonGroup(next, part.split(":"));
      continue;
    }
    const c = codes[i] ?? 0;
    if (!Number.isFinite(c)) continue;
    if (c === 0) clear(next);
    else if (c === 38 || c === 48) i += applyExtended(next, c === 38 ? "fg" : "bg", codes, i + 1);
    else applyCode(next, c);
  }
  return Object.keys(next).length === 0 ? PLAIN : intern(next);
}

/** One code other than 0, 38 and 48. */
function applyCode(next: MutableSgr, c: number): void {
  const on = FLAG_ON.get(c);
  if (on) {
    next[on] = true;
    return;
  }
  if (clearFlag(next, c)) return;
  if (c === 39) delete next.fg;
  else if (c === 49) delete next.bg;
  else applyBasicColor(next, c);
}

/** The sixteen palette colours: 30 to 37 and 90 to 97 for the text, 40 to 47 and 100 to 107 behind it. */
function applyBasicColor(next: MutableSgr, c: number): void {
  if (c >= 30 && c <= 37) next.fg = c - 30;
  else if (c >= 90 && c <= 97) next.fg = c - 90 + 8;
  else if (c >= 40 && c <= 47) next.bg = c - 40;
  else if (c >= 100 && c <= 107) next.bg = c - 100 + 8;
}

/** A 38 or 48 and the codes after it: sets the colour when it is valid; answers how many codes it used. */
function applyExtended(next: MutableSgr, layer: "fg" | "bg", codes: readonly number[], at: number): number {
  const [color, used] = extendedColor(codes, at);
  if (color !== null) next[layer] = color;
  return used;
}

/** One object per distinct state (the transitions' cache is keyed by it), a bounded table. */
const interned = new Map<string, Sgr>();

function intern(state: Sgr): Sgr {
  const key = JSON.stringify(state);
  const known = interned.get(key);
  if (known) return known;
  if (interned.size >= 1024) interned.clear();
  const frozen = Object.freeze(state);
  interned.set(key, frozen);
  return frozen;
}

/** Every attribute off (SGR 0). */
function clear(s: MutableSgr): void {
  delete s.fg;
  delete s.bg;
  delete s.bold;
  delete s.dim;
  delete s.italic;
  delete s.underline;
  delete s.reverse;
  delete s.strike;
}

/** `5;n` or `2;r;g;b` after a 38 or 48: the colour, and how many codes it took. */
function extendedColor(codes: readonly number[], at: number): [AnsiColor | null, number] {
  const mode = codes[at];
  if (mode === 5) {
    const n = codes[at + 1];
    return [n === undefined ? null : color256(n), 2];
  }
  if (mode === 2) {
    const rgb = [codes[at + 1], codes[at + 2], codes[at + 3]];
    if (rgb.some((v) => v === undefined || !Number.isFinite(v))) return [null, 4];
    const [r, g, b] = rgb.map((v) => clampByte(v ?? 0));
    return [[r ?? 0, g ?? 0, b ?? 0], 4];
  }
  return [null, 0];
}

const clampByte = (v: number): number => Math.max(0, Math.min(255, Math.round(v)));

/** A 256-colour index: 0 to 15 the palette, 16 to 231 the cube, 232 to 255 the greys. */
export function color256(n: number): AnsiColor | null {
  if (!Number.isInteger(n) || n < 0 || n > 255) return null;
  if (n < 16) return n;
  if (n >= 232) {
    const v = 8 + (n - 232) * 10;
    return [v, v, v];
  }
  const i = n - 16;
  const level = (x: number) => (x === 0 ? 0 : 55 + x * 40);
  return [level(Math.floor(i / 36)), level(Math.floor(i / 6) % 6), level(i % 6)];
}

interface Escape {
  end: number;
  sgr?: string;
  erase?: boolean;
  osc8?: string;
}

/**
 * One escape at `at` (text[at] is ESC or a C1 CSI): its end (excluded), and what it does. An
 * escape cut short by the end of the text answers `end: text.length` and does nothing.
 */
function escapeAt(text: string, at: number): Escape {
  if (text[at] === "\x9b") return csiFrom(text, at + 1);
  const kind = text[at + 1];
  if (kind === undefined) return { end: text.length };
  if (kind === "]") return oscAt(text, at + 2);
  if (kind === "[") return csiFrom(text, at + 2);
  // DCS, SOS, PM and APC strings (sixel, kitty graphics, tmux passthrough) run to ST or BEL, as an OSC.
  if (kind === "P" || kind === "X" || kind === "^" || kind === "_") return { end: oscEnd(text, at + 2) };
  return otherEscape(text, at + 1);
}

/** An OSC whose body starts at `from`. */
function oscAt(text: string, from: number): Escape {
  const end = oscEnd(text, from);
  // OSC 8 ; params ; address: a hyperlink starts (an empty address ends it).
  const body = text.slice(from, end).replace(/(?:\x07|\x1b\\?)$/, ""); // eslint-disable-line no-control-regex -- BEL and ST end an OSC
  const params = body.indexOf(";", 2);
  return body.startsWith("8;") && params > 0 ? { end, osc8: body.slice(params + 1) } : { end };
}

const isIntermediate = (code: number): boolean => code >= 0x20 && code <= 0x2f;

/** Another escape: intermediate bytes (`ESC ( B`), then one final byte. */
function otherEscape(text: string, from: number): Escape {
  let i = from;
  while (i < text.length && isIntermediate(text.codePointAt(i) ?? 0)) i += 1;
  return { end: Math.min(text.length, i + 1) };
}

/** A CSI whose parameters start at `start`. */
function csiFrom(text: string, start: number): Escape {
  let i = start;
  while (i < text.length) {
    const code = text.codePointAt(i) ?? 0;
    if (code >= 0x40 && code <= 0x7e) return csiFinal(text.slice(start, i), text[i], i + 1);
    if (code < 0x20 || code > 0x3f) return { end: i };
    i += 1;
  }
  return { end: text.length };
}

function csiFinal(params: string, final: string | undefined, end: number): Escape {
  if (final === "m" && /^[\d;:]*$/.test(params)) return { end, sgr: params };
  if (final === "K" && (params === "2" || params === "1")) return { end, erase: true };
  return { end };
}

/** The end of an OSC or another string (`ESC ]`, `ESC P` … BEL or ST); the text's end when it is not terminated. */
function oscEnd(text: string, from: number): number {
  for (let i = from; i < text.length; i += 1) {
    const ch = text[i];
    if (ch === "\x07") return i + 1;
    if (ch === ESC) return text[i + 1] === "\\" ? i + 2 : i;
  }
  return text.length;
}

/** Whether `code` is a control character the widget drops (all but tab; newline and CR are the buffer's). */
function dropped(code: number): boolean {
  return (code < 0x20 && code !== 0x09) || code === 0x7f || (code >= 0x80 && code <= 0x9f);
}

/** Whether `text` holds anything to parse (an escape or a control character). */
function plainText(text: string): boolean {
  for (let i = 0; i < text.length; i += 1) if (dropped(text.codePointAt(i) ?? 0)) return false;
  return true;
}

/** The segments being built: the style and link in force, the run of text not yet pushed. */
class LineBuilder {
  out: Segment[] = [];
  style: Sgr;
  link = "";
  run = "";

  constructor(style: Sgr) {
    this.style = style;
  }

  flush(): void {
    if (this.run === "") return;
    const last = this.out.at(-1);
    if (last?.style === this.style && (last.link ?? "") === this.link) last.text += this.run;
    else this.out.push(this.link === "" ? { text: this.run, style: this.style } : { text: this.run, style: this.style, link: this.link });
    this.run = "";
  }

  apply(e: Escape): void {
    if (e.sgr !== undefined) {
      this.flush();
      this.style = applySgr(this.style, e.sgr);
    } else if (e.erase) {
      this.run = "";
      this.out = [];
    } else if (e.osc8 !== undefined) {
      this.flush();
      this.link = e.osc8;
    }
  }
}

const isEscapeStart = (code: number): boolean => code === 0x1b || code === 0x9b;

/**
 * The segments of a line drawn from `entry`: SGR codes change the style, `ESC [ 2 K` (and `1 K`)
 * erase what came before on the line (the cursor is always at its end here), every other escape
 * and control character is dropped. With `ansi` false, the text without any of them, plain.
 */
export function parseLine(text: string, entry: Sgr, ansi = true): Segment[] {
  const start = ansi ? entry : PLAIN;
  if (plainText(text)) return text === "" ? [] : [{ text, style: start }];
  const line = new LineBuilder(start);
  let i = 0;
  while (i < text.length) {
    const code = text.codePointAt(i) ?? 0;
    if (isEscapeStart(code)) {
      const e = escapeAt(text, i);
      if (ansi) line.apply(e);
      i = Math.max(e.end, i + 1);
      continue;
    }
    if (!dropped(code)) line.run += text.charAt(i);
    i += 1;
  }
  line.flush();
  return line.out;
}

/** The state at the end of `text`, from `entry`: the next line of the stream starts in it. */
export function endState(text: string, entry: Sgr): Sgr {
  if (!text.includes(ESC) && !text.includes("\x9b")) return entry;
  let style = entry;
  let i = 0;
  while (i < text.length) {
    if (!isEscapeStart(text.codePointAt(i) ?? 0)) {
      i += 1;
      continue;
    }
    const e = escapeAt(text, i);
    if (e.sgr !== undefined) style = applySgr(style, e.sgr);
    i = Math.max(e.end, i + 1);
  }
  return style;
}

/** The text a line shows, without escapes or control characters (what is copied). */
export function plainOf(text: string, ansi = true): string {
  return parseLine(text, PLAIN, ansi).map((s) => s.text).join("");
}

/** An SGR sequence that sets `state` from a reset (a line rewritten by `\r` keeps its colours). */
export function sgrOf(state: Sgr): string {
  if (state === PLAIN) return "";
  const codes: string[] = ["0"];
  if (state.bold) codes.push("1");
  if (state.dim) codes.push("2");
  if (state.italic) codes.push("3");
  if (state.underline) codes.push("4");
  if (state.reverse) codes.push("7");
  if (state.strike) codes.push("9");
  if (state.fg !== undefined) codes.push(colorCodes(state.fg, 38, 30, 90));
  if (state.bg !== undefined) codes.push(colorCodes(state.bg, 48, 40, 100));
  return `${ESC}[${codes.join(";")}m`;
}

function colorCodes(c: AnsiColor, extended: number, base: number, bright: number): string {
  if (typeof c === "number") return String(c < 8 ? base + c : bright + c - 8);
  return `${extended};2;${c[0]};${c[1]};${c[2]}`;
}
