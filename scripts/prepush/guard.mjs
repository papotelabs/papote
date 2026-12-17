// The 500-line rules, as CI applies them: crates/papote-guards/tests/guards.rs counts the `.rs`
// files of crates/ and of plugins/*/backend (target folders left out) with `str::lines`, and
// eslint's `max-lines` (shell, packages/plugin and the plugins configure `{ max: 500 }`) counts the
// TypeScript and JavaScript the configs lint, as `text.split(linebreaks).length`.

export const MAX_LINES = 500;
/** eslint's line breaks: CRLF, CR, LF, U+2028 and U+2029 (built from code points, so none sits in this file). */
const LINE_BREAK = new RegExp(`\\r\\n|[\\r\\n${String.fromCharCode(0x2028, 0x2029)}]`, "u");

/**
 * The file names guards.rs lists in KNOWN_LONG (over the cap when it was written, never to grow).
 * @param {string} guardsSource the text of guards.rs
 * @returns {string[]}
 */
export function knownLong(guardsSource) {
  const m = /const\s+KNOWN_LONG[^=]*=\s*&\[([\s\S]*?)\];/u.exec(guardsSource);
  return m ? [...m[1].matchAll(/"([^"]+)"/gu)].map((x) => x[1]) : [];
}

/**
 * Whether guards.rs's `workspace_sources` holds `path` (posix, from the repository root).
 * @param {string} path
 */
export function isGuardedRust(path) {
  if (!path.endsWith(".rs") || path.split("/").includes("target")) return false;
  return path.startsWith("crates/") || /^plugins\/[^/]+\/backend\//u.test(path);
}

/**
 * Whether an eslint config of the repository lints `path` with `max-lines`.
 * @param {string} path
 */
export function isEslintLimited(path) {
  if (!/\.(?:[cm]?[jt]s|[jt]sx)$/u.test(path)) return false;
  if (!/^(?:shell|packages|plugins)\//u.test(path) && !path.startsWith("scripts/")) return false;
  return !path.split("/").some((s) => s === "node_modules" || s === "dist" || s === "coverage" || s === "target");
}

/**
 * The lines of Rust text, as `str::lines`: a final newline adds none.
 * @param {string} text
 */
export function rustLineCount(text) {
  if (text === "") return 0;
  const n = text.split("\n").length;
  return text.endsWith("\n") ? n - 1 : n;
}

/**
 * The lines of a script, as eslint counts them: a final newline adds an empty line.
 * @param {string} text
 */
export function eslintLineCount(text) {
  return text.split(LINE_BREAK).length;
}

/**
 * Judges the changed files on the 500-line rules.
 * @param {{ path: string, text: string }[]} files existing changed files with their text
 * @param {string[]} known guards.rs's KNOWN_LONG
 * @returns {{ failures: string[], warnings: string[] }}
 */
export function checkLineLimits(files, known) {
  /** @type {string[]} */
  const failures = [];
  /** @type {string[]} */
  const warnings = [];
  for (const { path, text } of files) {
    const lines = isGuardedRust(path) ? rustLineCount(text) : isEslintLimited(path) ? eslintLineCount(text) : 0;
    if (lines <= MAX_LINES) {
      if (known.includes(path)) warnings.push(`${path} is now ${lines} lines: take it out of KNOWN_LONG in guards.rs`);
      continue;
    }
    if (isGuardedRust(path) && known.includes(path)) {
      warnings.push(`${path} (${lines} lines) is in KNOWN_LONG: do not grow it`);
      continue;
    }
    failures.push(`${path} has ${lines} lines (over ${MAX_LINES}): split it, never raise the limit`);
  }
  return { failures, warnings };
}
