// Checks and cleans an access key or a session without a RegExp or a String method: `exec`, `test`,
// `trim` and `toLowerCase` are looked up on a prototype when they are called, so page code that
// replaces them later would receive the credential. Indexing and comparing strings read no prototype.
// No imports.

const WHITESPACE = " \t\n\v\f\r\u00a0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000\ufeff";
const UPPER = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER = "abcdefghijklmnopqrstuvwxyz";
/** Text longer than this is never a key: it is left as it is, for the caller's length check. */
const LONGEST = 4096;

function isSpace(c: string): boolean {
  for (let i = 0; i < WHITESPACE.length; i += 1) {
    if (WHITESPACE[i] === c) return true;
  }
  return false;
}

/** Whether `text` is 32 to 128 lowercase hexadecimal characters. */
export function isHexToken(text: string): boolean {
  if (text.length < 32 || text.length > 128) return false;
  for (let i = 0; i < text.length; i += 1) {
    const c = text[i] ?? "";
    if (!((c >= "0" && c <= "9") || (c >= "a" && c <= "f"))) return false;
  }
  return true;
}

/** `text` without its leading and trailing white space, its A to Z in lowercase when `lower`. */
function cleaned(text: string, lower: boolean): string {
  if (text.length > LONGEST) return text;
  let from = 0;
  let to = text.length;
  while (from < to && isSpace(text[from] ?? "")) from += 1;
  while (to > from && isSpace(text[to - 1] ?? "")) to -= 1;
  let out = "";
  for (let i = from; i < to; i += 1) {
    const c = text[i] ?? "";
    let mapped = c;
    for (let j = 0; lower && j < UPPER.length; j += 1) {
      if (UPPER[j] === c) {
        mapped = LOWER[j] ?? c;
        break;
      }
    }
    out += mapped;
  }
  return out;
}

/** `text` without its leading and trailing white space, its A to Z in lowercase: what `trim().toLowerCase()` gives a key. */
export function trimmedLower(text: string): string {
  return cleaned(text, true);
}

/** `text` without its leading and trailing white space: what `trim()` gives a key. */
export function trimmedText(text: string): string {
  return cleaned(text, false);
}
