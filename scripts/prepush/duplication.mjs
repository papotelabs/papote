// Duplication of the new code, as SonarQube's CPD measures it for TypeScript and JavaScript: a block
// of at least 100 identical tokens spread over at least 10 lines, found anywhere in the sources.
// A small token-window matcher, so no dependency is needed (jscpd tokenises differently from Sonar).
import { isCoverageSource } from "./coverage.mjs";

export const MIN_TOKENS = 100;
export const MIN_LINES = 10;

const TOKEN = /\s+|\/\/[^\n]*|\/\*[\s\S]*?\*\/|"(?:\\[\s\S]|[^"\\\n])*"|'(?:\\[\s\S]|[^'\\\n])*'|`(?:\\[\s\S]|[^`\\])*`|[A-Za-z_$][\w$]*|\d[\w.]*|[\s\S]/gy;
const BASE = 1_000_003;

/**
 * A glob of sonar properties as a regular expression (`**` crosses folders, `*` and `?` do not).
 * @param {string} glob
 */
export function globToRegExp(glob) {
  let re = "";
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i];
    if (c === "*" && glob[i + 1] === "*") {
      i++;
      if (glob[i + 1] === "/") {
        i++;
        re += "(?:.*/)?";
      } else re += ".*";
    } else if (c === "*") re += "[^/]*";
    else if (c === "?") re += "[^/]";
    else re += c.replace(/[.+^${}()|[\]\\]/gu, "\\$&");
  }
  return new RegExp(`^${re}$`, "u");
}

/**
 * The patterns of `sonar.cpd.exclusions` in a sonar-project.properties text, [] when unset.
 * @param {string} properties
 * @returns {RegExp[]}
 */
export function cpdExclusions(properties) {
  const m = /^sonar\.cpd\.exclusions\s*=\s*(.*)$/mu.exec(properties);
  return m === null ? [] : m[1].split(",").map((g) => g.trim()).filter((g) => g !== "").map(globToRegExp);
}

/**
 * The code tokens of a text with the line each starts on; comments and blanks are dropped.
 * @param {string} text
 * @returns {{ text: string, line: number }[]}
 */
export function tokenize(text) {
  /** @type {{ text: string, line: number }[]} */
  const tokens = [];
  let line = 1;
  TOKEN.lastIndex = 0;
  for (let m = TOKEN.exec(text); m !== null; m = TOKEN.exec(text)) {
    const t = m[0];
    if (!/^(?:\s|\/\/|\/\*)/u.test(t)) tokens.push({ text: t, line });
    for (const ch of t) if (ch === "\n") line++;
  }
  return tokens;
}

/** @param {string} s */
function hashToken(s) {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return h >>> 0;
}

/**
 * Hash of each window of `size` tokens, by position.
 * @param {{ text: string }[]} tokens
 * @param {number} size
 * @returns {number[]}
 */
function windowHashes(tokens, size) {
  if (tokens.length < size) return [];
  const hs = tokens.map((t) => hashToken(t.text));
  let top = 1;
  for (let i = 1; i < size; i++) top = Math.imul(top, BASE);
  let h = 0;
  for (let i = 0; i < size; i++) h = (Math.imul(h, BASE) + hs[i]) | 0;
  const out = [h];
  for (let i = size; i < tokens.length; i++) {
    h = (Math.imul(h - Math.imul(hs[i - size], top), BASE) + hs[i]) | 0;
    out.push(h);
  }
  return out;
}

/**
 * @typedef {{ file: string, from: number, to: number }} Span
 * @typedef {{ file: string, from: number, to: number, twin: Span }} Block
 */

/**
 * Finds the blocks of `changed` files duplicated elsewhere in `files`, and how many of their lines
 * are new.
 * @param {Map<string, string>} files every source file: path to text
 * @param {string[]} changed the changed files among them
 * @param {{ file: string, line: number }[]} added the added lines
 * @param {{ minTokens?: number, minLines?: number }} [limits]
 * @returns {{ duplicated: number, total: number, percent: number, blocks: Block[] }}
 */
export function measureDuplication(files, changed, added, limits = {}) {
  const size = limits.minTokens ?? MIN_TOKENS;
  const minLines = limits.minLines ?? MIN_LINES;
  const tokens = new Map([...files].map(([path, text]) => [path, tokenize(text)]));
  /** @type {Map<number, { file: string, at: number }[]>} */
  const index = new Map();
  const hashes = new Map();
  for (const [file, toks] of tokens) {
    const hs = windowHashes(toks, size);
    hashes.set(file, hs);
    hs.forEach((h, at) => {
      const list = index.get(h);
      if (list) list.push({ file, at });
      else index.set(h, [{ file, at }]);
    });
  }
  const same = (/** @type {string} */ a, /** @type {number} */ i, /** @type {string} */ b, /** @type {number} */ j) => {
    const x = tokens.get(a);
    const y = tokens.get(b);
    for (let k = 0; k < size; k++) if (x?.[i + k]?.text !== y?.[j + k]?.text) return false;
    return true;
  };
  /** @type {Block[]} */
  const blocks = [];
  /** @type {Map<string, Set<number>>} */
  const lines = new Map();
  for (const file of changed) {
    const toks = tokens.get(file) ?? [];
    /** @type {{ start: number, end: number, twin: string, twinAt: number } | null} */
    let cur = null;
    const close = () => {
      if (cur === null) return;
      const first = toks[cur.start].line;
      const last = toks[cur.end].line;
      const twinToks = tokens.get(cur.twin) ?? [];
      if (last - first + 1 >= minLines) {
        const len = cur.end - cur.start;
        blocks.push({ file, from: first, to: last, twin: { file: cur.twin, from: twinToks[cur.twinAt].line, to: twinToks[cur.twinAt + len].line } });
        const set = lines.get(file) ?? new Set();
        for (let l = first; l <= last; l++) set.add(l);
        lines.set(file, set);
      }
      cur = null;
    };
    (hashes.get(file) ?? []).forEach((h, i) => {
      const twins = (index.get(h) ?? []).filter((c) => (c.file !== file || Math.abs(c.at - i) >= size) && same(file, i, c.file, c.at));
      if (twins.length === 0) return close();
      if (cur !== null && i <= cur.end + 1) {
        const { twin, twinAt, start } = cur;
        if (twins.some((c) => c.file === twin && c.at === twinAt + (i - start))) {
          cur.end = i + size - 1;
          return;
        }
      }
      close();
      cur = { start: i, end: i + size - 1, twin: twins[0].file, twinAt: twins[0].at };
    });
    close();
  }
  const mine = added.filter((a) => changed.includes(a.file));
  const duplicated = mine.filter((a) => lines.get(a.file)?.has(a.line)).length;
  return { duplicated, total: mine.length, percent: mine.length === 0 ? 0 : (duplicated / mine.length) * 100, blocks };
}

/**
 * Whether `path` is a file the duplication check reads: a coverage source Sonar's CPD does not exclude.
 * @param {string} path
 * @param {RegExp[]} exclusions from {@link cpdExclusions}
 */
export const isDuplicationSource = (path, exclusions) => isCoverageSource(path) && !exclusions.some((re) => re.test(path));
