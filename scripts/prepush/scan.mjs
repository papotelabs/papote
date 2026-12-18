// The scan of the added lines of the diff, for what Semgrep, CodeQL and Gitleaks flag in CI.
// Patterns are built from parts so this file does not match its own rules.

/** @typedef {{ file: string, line: number, text: string }} Added */
/** @typedef {{ file: string, line: number, rule: string, level: "fail" | "warn" }} Finding */

/**
 * The lines a unified diff (`git diff -U0`) adds, with their path and line number in the new file.
 * @param {string} diff
 * @returns {Added[]}
 */
export function addedLines(diff) {
  /** @type {Added[]} */
  const out = [];
  let file = "";
  let line = 0;
  for (const raw of diff.split("\n")) {
    const text = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
    if (text.startsWith("+++ ")) {
      file = diffPath(text.slice(4));
      continue;
    }
    if (text.startsWith("--- ") || text.startsWith("diff --git")) continue;
    const hunk = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@/u.exec(text);
    if (hunk) {
      line = Number.parseInt(hunk[1], 10);
      continue;
    }
    if (text.startsWith("+") && file !== "") out.push({ file, line: line++, text: text.slice(1) });
  }
  return out;
}

/**
 * The path of a `+++` line: `b/` prefix, trailing tab and C-style quotes removed; "" for /dev/null.
 * @param {string} header
 */
function diffPath(header) {
  let p = header.replace(/\t.*$/u, "");
  if (p.startsWith('"') && p.endsWith('"')) {
    p = p.slice(1, -1).replace(/\\(["\\])/gu, "$1");
  }
  return p === "/dev/null" ? "" : p.replace(/^b\//u, "");
}

/**
 * The lines of whole files, as added lines (untracked files are not in `git diff`).
 * @param {string} file
 * @param {string} text
 * @returns {Added[]}
 */
export function wholeFileAsAdded(file, text) {
  const lines = text.split(/\r?\n/u);
  if (lines.at(-1) === "") lines.pop();
  return lines.map((t, i) => ({ file, line: i + 1, text: t }));
}

const word = (/** @type {string[]} */ ...parts) => parts.join("");
const SECRET_WORDS = word("(?:tok", "en|sec", "ret|pass", "word|api_?", "key|priv", "ate_?key)");

const SPAWN_SHELL = new RegExp(word("\\bshe", "ll\\s*:\\s*tr", "ue\\b"), "u");
const BIDI = /[\u202A-\u202E\u2066-\u2069]/u;
const TOKEN_SHAPES = [
  ["Google OAuth token", new RegExp(word("\\bya", "29\\.[\\w-]{20,}"), "u")],
  ["Anthropic API key", new RegExp(word("\\bsk-", "ant-[\\w-]{20,}"), "u")],
  ["GitHub token", new RegExp(word("\\bgh[pousr]", "_[A-Za-z0-9]{30,}"), "u")],
  ["GitHub fine-grained token", new RegExp(word("\\bgithub_", "pat_\\w{22,}"), "u")],
  ["AWS access key id", new RegExp(word("\\bAK", "IA[0-9A-Z]{16}\\b"), "u")],
  ["JSON web token", new RegExp(word("\\bey", "J[\\w-]{8,}\\.ey", "J[\\w-]{8,}\\.[\\w-]*"), "u")],
];
const NAMED_LITERAL = new RegExp(`${SECRET_WORDS}\\w*["']?\\s*[:=]\\s*["']([A-Za-z0-9+/_=-]{32,})["']`, "iu");
const LOG_CALL = /\b(?:assert\w*!?|panic!|println!|eprintln!|format!|write!|writeln!|(?:trace|debug|info|warn|error)!|console\.\w+|logger?\.\w+|print|printf)\s*\(/iu;
const SECRET_IN_MESSAGE = [
  new RegExp(`\\{\\w*${SECRET_WORDS}\\w*(?::[^}]*)?\\}`, "iu"), // Rust `{token}`, `{token:?}`
  new RegExp(`\\$\\{[^}]*${SECRET_WORDS}[^}]*\\}`, "iu"), // JavaScript `${token}`
  new RegExp(`,\\s*&?[\\w.]*${SECRET_WORDS}\\w*\\s*[,)]`, "iu"), // an argument
];

/**
 * Shannon entropy of `s`, in bits per character.
 * @param {string} s
 */
export function entropy(s) {
  const counts = new Map();
  for (const c of s) counts.set(c, (counts.get(c) ?? 0) + 1);
  let h = 0;
  for (const n of counts.values()) h -= (n / s.length) * Math.log2(n / s.length);
  return h;
}

/**
 * Judges added lines. Fail: a process started through a shell, a bidirectional control character,
 * a token-shaped literal. Warn: a long high-entropy string next to a key, token or secret name; a
 * secret-looking variable formatted into an assert, panic, print or log message.
 * @param {Added[]} added
 * @returns {Finding[]}
 */
export function scanAdded(added) {
  /** @type {Finding[]} */
  const findings = [];
  for (const { file, line, text } of added) {
    /** @param {string} rule @param {"fail" | "warn"} level */
    const add = (rule, level) => findings.push({ file, line, rule, level });
    if (SPAWN_SHELL.test(text)) add("a process started through a shell (Semgrep: spawn with shell)", "fail");
    if (BIDI.test(text)) add("bidirectional control character (CodeQL: trojan source)", "fail");
    for (const [name, re] of TOKEN_SHAPES) {
      if (re instanceof RegExp && re.test(text)) add(`${String(name)} shape (Gitleaks)`, "fail");
    }
    const literal = NAMED_LITERAL.exec(text);
    if (literal && entropy(literal[1]) >= 3.5) add("long high-entropy string beside a key, token or secret name", "warn");
    if (LOG_CALL.test(text) && SECRET_IN_MESSAGE.some((re) => re.test(text))) {
      add("a secret-looking variable formatted into a message", "warn");
    }
  }
  return findings;
}

const CFG = /#!?\[cfg(?:_attr)?\((?:windows|unix|target_os|not\()|\bcfg!?\((?:windows|unix|target_os|not\()/u;

/**
 * Added Rust lines that gate code on the OS: CI's other OS then runs clippy on different code
 * (dead code and unused imports behind a cfg).
 * @param {Added[]} added
 * @returns {string[]} `file:line` of each
 */
export function cfgLines(added) {
  return added.filter((a) => a.file.endsWith(".rs") && CFG.test(a.text)).map((a) => `${a.file}:${a.line}`);
}
