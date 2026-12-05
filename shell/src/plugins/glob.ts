// The globs of `when.file`, `when.context` and `shell.viewer`'s `match.glob`, on `/`-separated
// paths: `**` any number of whole segments (none included), `*` any run of characters but `/`,
// `?` one character but `/`, `{a,b}` either (not nested), `[abc]` and `[!abc]` one of a set.
// A pattern without a `/` is matched against the last segment (the name), as `.gitignore` does:
// `*.csv` matches `data/x.csv`. Compiled patterns are kept, so a menu or a rail asks cheaply.
//
// The patterns come from plugin manifests and run on the UI thread, so a pattern is compiled to
// a small automaton (Thompson's construction) and run over the path by keeping the set of states
// it can be in: no backtracking, at most O(states × code points of the path) per match, with
// states at most about 3 × the pattern's length.

/** What a consuming state accepts, as a code point. */
type Test =
  | { kind: "char"; cp: number }
  | { kind: "notSlash" }
  | { kind: "notNewline" }
  | { kind: "set"; ranges: number[]; negate: boolean };

/** A state that consumes one code point and goes to `next`, or one that goes on to `next` for free. */
type State = { test: Test; next: number } | { test: null; next: number[] };

/** The compiled pattern: its states, the first one, and state 0 as the accepting one. */
interface Automaton {
  states: State[];
  start: number;
}

const cache = new Map<string, Automaton | null>();
const MAX_CACHE = 500;
/** Longer patterns are refused: no plugin needs them, and they cost to compile. */
const MAX_PATTERN = 512;

const SLASH = 0x2f;
const NOT_SLASH: Test = { kind: "notSlash" };
/** `**` stops at a line break, as the regular expression's `.` it replaces did. */
const NOT_NEWLINE: Test = { kind: "notNewline" };

/** One step of the pattern: a code point test, a star (`*`, `**`, or `**` then `/`), or a brace group. */
type Item = Test | { kind: "star" | "globstar" | "globstarSlash" } | { kind: "group"; alternatives: Item[][] };

function accepts(test: Test, cp: number): boolean {
  switch (test.kind) {
    case "char":
      return cp === test.cp;
    case "notSlash":
      return cp !== SLASH;
    case "notNewline":
      return cp !== 0x0a && cp !== 0x0d && cp !== 0x2028 && cp !== 0x2029;
    case "set": {
      let inside = false;
      for (let r = 0; r < test.ranges.length && !inside; r += 2) {
        inside = cp >= (test.ranges[r] ?? 0) && cp <= (test.ranges[r + 1] ?? -1);
      }
      return inside !== test.negate;
    }
  }
}

/**
 * The members of `[…]` as `[low, high, …]` ranges; `null` for a range written high to low.
 * A `-` between two members makes a range, elsewhere it is itself. A negated set also leaves out
 * `/`, which is read as its first member, so `[!-a]` leaves out `/` to `a`, as it always has.
 */
function setRanges(body: string): number[] | null {
  const cps = Array.from(body, (c) => c.codePointAt(0) ?? 0);
  const ranges: number[] = [];
  for (let i = 0; i < cps.length; i++) {
    const low = cps[i] ?? 0;
    if (cps[i + 1] === 0x2d && i + 2 < cps.length) {
      const high = cps[i + 2] ?? 0;
      if (high < low) return null;
      ranges.push(low, high);
      i += 2;
    } else ranges.push(low, low);
  }
  return ranges;
}

/** Where the parse is: the items of the top level, those being added to, and the open `{` group's alternatives. */
interface Parsing {
  top: Item[];
  current: Item[];
  alternatives: Item[][] | null;
}

/** The pattern as a list of items; `null` for one that cannot be read (an unclosed `[` or `{`). */
function parse(pattern: string): Item[] | null {
  const top: Item[] = [];
  const parsing: Parsing = { top, current: top, alternatives: null };
  let i = 0;
  while (i < pattern.length) {
    i = parseAt(pattern, i, parsing);
    if (i < 0) return null;
  }
  return parsing.alternatives === null ? top : null;
}

/** Reads the item at `i`; answers where the next one starts, or -1 for a pattern that cannot be read. */
function parseAt(pattern: string, i: number, parsing: Parsing): number {
  const c = pattern[i] ?? "";
  if (c === "*") return starAt(pattern, i, parsing.current);
  if (c === "?") {
    parsing.current.push(NOT_SLASH);
    return i + 1;
  }
  if (c === "[") return setAt(pattern, i, parsing.current);
  if (braceAt(c, parsing)) return i + 1;
  const cp = pattern.codePointAt(i) ?? 0;
  parsing.current.push({ kind: "char", cp });
  return i + (cp > 0xffff ? 2 : 1);
}

/** `*`, `**` or `**` then `/` at `i`. */
function starAt(pattern: string, i: number, current: Item[]): number {
  if (pattern[i + 1] !== "*") {
    current.push({ kind: "star" });
    return i + 1;
  }
  const slash = pattern[i + 2] === "/";
  current.push({ kind: slash ? "globstarSlash" : "globstar" });
  return i + (slash ? 3 : 2);
}

/** A `[…]` set at `i`, or -1 when it is unclosed or has a range written high to low. */
function setAt(pattern: string, i: number, current: Item[]): number {
  // Searched from `i + 2`, so a `]` first in the set is a member of it.
  const end = pattern.indexOf("]", i + 2);
  if (end < 0) return -1;
  let body = pattern.slice(i + 1, end);
  const negate = body.startsWith("!");
  if (negate) body = `/${body.slice(1)}`;
  const ranges = setRanges(body);
  if (ranges === null) return -1;
  current.push({ kind: "set", ranges, negate });
  return end + 1;
}

/** `{`, `,` and `}` where they open, split and close a group (not nested); anywhere else they are themselves. */
function braceAt(c: string, parsing: Parsing): boolean {
  if (c === "{" && parsing.alternatives === null) {
    parsing.current = [];
    parsing.alternatives = [parsing.current];
    return true;
  }
  if (c === "}" && parsing.alternatives !== null) {
    parsing.top.push({ kind: "group", alternatives: parsing.alternatives });
    parsing.alternatives = null;
    parsing.current = parsing.top;
    return true;
  }
  if (c === "," && parsing.alternatives !== null) {
    parsing.current = [];
    parsing.alternatives.push(parsing.current);
    return true;
  }
  return false;
}

/** The automaton of `items`, built back to front so each state knows where it goes. */
function build(items: Item[]): Automaton {
  const states: State[] = [{ test: null, next: [] }];
  const add = (state: State): number => states.push(state) - 1;
  /** A loop that takes any number of code points passing `test`, then goes on to `then`. */
  const loop = (test: Test, then: number): number => {
    const split = add({ test: null, next: [] });
    const take = add({ test, next: split });
    states[split] = { test: null, next: [take, then] };
    return split;
  };
  const sequence = (seq: Item[], end: number): number => {
    let next = end;
    for (let i = seq.length - 1; i >= 0; i--) {
      const item = seq[i];
      if (item === undefined) continue;
      switch (item.kind) {
        case "star":
          next = loop(NOT_SLASH, next);
          break;
        case "globstar":
          next = loop(NOT_NEWLINE, next);
          break;
        case "globstarSlash": {
          // `(.*/)?`: nothing, or any run that ends with a `/`.
          const slash = add({ test: { kind: "char", cp: SLASH }, next });
          next = add({ test: null, next: [loop(NOT_NEWLINE, slash), next] });
          break;
        }
        case "group":
          next = add({ test: null, next: item.alternatives.map((alt) => sequence(alt, next)) });
          break;
        default:
          next = add({ test: item, next });
      }
    }
    return next;
  };
  return { states, start: sequence(items, 0) };
}

function compile(pattern: string): Automaton | null {
  const items = parse(pattern);
  return items === null ? null : build(items);
}

/** Runs the automaton over `subject`'s code points, carrying the set of states it can be in. */
function run(automaton: Automaton, subject: string): boolean {
  const { states } = automaton;
  // `seen[s] === step` marks state s as already in the set of this step.
  const seen = new Int32Array(states.length).fill(-1);
  let current: number[] = [];
  let next: number[] = [];
  let step = 0;
  const stack: number[] = [];
  /** Adds `from` and every state reachable from it for free to `into`, keeping the consuming ones. */
  const close = (from: number, into: number[]): void => {
    stack.push(from);
    while (stack.length > 0) {
      const s = stack.pop() ?? 0;
      if (seen[s] === step) continue;
      seen[s] = step;
      const state = states[s];
      if (state === undefined) continue;
      if (state.test === null) {
        for (let k = state.next.length - 1; k >= 0; k--) stack.push(state.next[k] ?? 0);
      } else into.push(s);
    }
  };
  close(automaton.start, current);
  for (const ch of subject) {
    if (current.length === 0) return false;
    const cp = ch.codePointAt(0) ?? 0;
    step++;
    next.length = 0;
    for (const s of current) {
      const state = states[s];
      if (state?.test && accepts(state.test, cp)) close(state.next, next);
    }
    [current, next] = [next, current];
  }
  return seen[0] === step;
}

/** Whether `path` (`/`-separated, no leading `/`) matches `pattern`. A bad pattern matches nothing. */
export function globMatch(pattern: string, path: string): boolean {
  // A manifest is untrusted: a `when` that is not text (a number, null) matches nothing.
  if (typeof (pattern as unknown) !== "string" || typeof (path as unknown) !== "string") return false;
  if (pattern === "" || pattern.length > MAX_PATTERN) return false;
  let automaton = cache.get(pattern);
  if (automaton === undefined) {
    automaton = compile(pattern);
    if (cache.size >= MAX_CACHE) cache.clear();
    cache.set(pattern, automaton);
  }
  if (automaton === null) return false;
  const clean = path.replace(/^\/+/, "");
  const subject = pattern.includes("/") ? clean : (clean.split("/").pop() ?? "");
  return run(automaton, subject);
}
