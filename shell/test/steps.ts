// Work counted, not timed, for the tests that a hostile input is read in linear time: coverage or
// a machine under load changes no count, where a ratio of two timings flaked (20.2 against a
// limit of 20). Each count is of a step the code under test cannot do its work without.

import { expect } from "vitest";

/** The growth of steps a test allows linear work for `k` times the input: a quadratic takes about `k * k`. */
export const linearSteps = (k: number): number => k * 1.25;

/**
 * How many times `read` reads a Markdown token's name. micromark names each token it makes by
 * assignment (`token.type = "data"`), and its look-backs and resolvers read that name at each
 * step: while `read` runs, a setter on Object.prototype keeps the name where a getter counts each
 * read. A look-back over the whole paragraph for each `]` shows as reads that grow with the square
 * of the text. What `read` returns is checked to be what it returns uncounted, which reads it
 * twice: `compare: false` reads it once, for a large input whose small one was compared (the
 * setter treats every input alike, and the second read made the count cost twice the parse).
 * With a `limit`, the read past it throws, so a quadratic parse fails at its budget rather than
 * running its seconds to minutes.
 *
 * The setter is there only while `read` runs, and removed whether it returns or throws. `read`
 * must be synchronous (a promise is refused): no other code of the worker, another test's
 * included, runs while it does, so none of it is counted or sees the setter.
 */
export function parserSteps(read: () => unknown, { compare = true, limit = Infinity }: { compare?: boolean; limit?: number } = {}): number {
  const plain = compare ? read() : undefined;
  const refuseAsync = (made: unknown) => {
    if (made instanceof Promise) throw new Error("parserSteps counts a synchronous read only");
  };
  refuseAsync(plain);
  if (Object.hasOwn(Object.prototype, "type")) throw new Error("Object.prototype has a `type` already");
  const slot = Symbol("type");
  let reads = 0;
  let counted: unknown;
  try {
    Object.defineProperty(Object.prototype, "type", {
      configurable: true,
      get(this: Record<symbol, unknown>) {
        reads += 1;
        if (reads > limit) throw new Error(`more than ${limit} reads of a token's name`);
        return this[slot];
      },
      set(this: Record<symbol, unknown>, value: unknown) {
        Object.defineProperty(this, slot, { value, writable: true, configurable: true, enumerable: true });
      },
    });
    counted = read();
  } finally {
    delete (Object.prototype as Record<string, unknown>).type;
  }
  refuseAsync(counted);
  if (compare) expect(counted, "counting changed what the parser made").toEqual(plain);
  return reads;
}

/**
 * Runs `fn` with `owner[name]` wrapped: `around` gets each call's `this` and arguments, and
 * `call`, which runs the method and returns its result, so a counter may stop a call before it
 * runs. A plain wrapper, not a spy: a spy records every call's arguments, result and context,
 * which made a count of hundreds of thousands of calls several times slower than the work counted
 * (776 ms against 197 ms for the HTML scanner's floods). Restored whether `fn` returns or throws;
 * `fn` is synchronous, so no other code of the worker runs while the wrapper is in place.
 */
function watched(owner: object, name: string, around: (self: unknown, args: unknown[], call: () => unknown) => unknown, fn: () => void): void {
  const original = Object.getOwnPropertyDescriptor(owner, name);
  const method: unknown = original?.value;
  if (original === undefined || typeof method !== "function") throw new Error(`${name} is not a method of its own`);
  Object.defineProperty(owner, name, {
    ...original,
    value: function watchedCall(this: unknown, ...args: unknown[]): unknown {
      return around(this, args, () => Reflect.apply(method, this, args) as unknown);
    },
  });
  try {
    fn();
  } finally {
    Object.defineProperty(owner, name, original);
  }
}

/**
 * How many times `fn` calls the method `name` of `owner` (`RegExp.prototype`, `"exec"`). With a
 * `limit`, the call past it throws before it runs, so a run that would never end (a loop of
 * calls, or one backtracking match) fails at once rather than holding the worker, which no test
 * deadline can interrupt.
 */
export function callsOf(owner: object, name: string, fn: () => void, limit = Infinity): number {
  let calls = 0;
  watched(owner, name, (_self, _args, call) => {
    calls += 1;
    if (calls > limit) throw new Error(`more than ${limit} calls of ${name}`);
    return call();
  }, fn);
  return calls;
}

/**
 * How many characters `fn` has the Markdown parser read: micromark's tokenizer hands each
 * character of its text to its states with `String.prototype.charCodeAt`, again each time it
 * goes back (an opener read to the text's end and refused is read again as words). A count of
 * token names (parserSteps) misses such a scan: it makes no token per character.
 */
export function parsedChars(fn: () => void): number {
  return callsOf(String.prototype, "charCodeAt", fn);
}

/**
 * How many array items `fn` has `Array.prototype.splice` move: each splice's items from where it
 * starts to the array's end, and the ones it puts in. micromark's resolvers splice their tokens'
 * events into the middle of the event list, each splice moving every event after it: a run of
 * thousands of `*` matched one pair at a time moves the whole list for each pair, which a count of
 * token names misses (each name is read a few times). With a `limit`, the splice past it throws
 * before it runs.
 */
export function movedItems(fn: () => void, limit = Infinity): number {
  let moved = 0;
  watched(Array.prototype, "splice", (self, args, call) => {
    const length = Array.isArray(self) ? self.length : 0;
    const start = Math.trunc(Number(args[0] ?? 0)) || 0;
    const from = start < 0 ? Math.max(0, length + start) : Math.min(start, length);
    moved += length - from + Math.max(0, args.length - 2);
    if (moved > limit) throw new Error(`more than ${limit} items moved by splice`);
    return call();
  }, fn);
  return moved;
}

/**
 * The characters `fn` has `String.prototype.indexOf` read: from where each search starts to what
 * it finds, or to the text's end when nothing. A search started anew from each place crosses the
 * text again each time. With a `limit`, the search that passes it throws once done.
 */
export function searchedChars(fn: () => void, limit = Infinity): number {
  let chars = 0;
  watched(String.prototype, "indexOf", (self, [, from], call) => {
    const found = call();
    chars += (found === -1 ? String(self).length : Number(found)) - Number(from ?? 0);
    if (chars > limit) throw new Error(`more than ${limit} characters searched`);
    return found;
  }, fn);
  return chars;
}

/**
 * The characters `fn` has regular expressions read at least: `RegExp.prototype.exec`, which
 * `test`, `replace`, `match` and `split` call too, from where each search starts (its `lastIndex`
 * when global or sticky) to the end of what it matches, or to the text's end when nothing. A pass
 * started anew from each place of a line crosses the line again each time. What one pass reads
 * past that, its backtracking, is the engine's own: no hook sees it. With a `limit`, the pass that
 * passes it throws once done.
 */
export function regexChars(fn: () => void, limit = Infinity): number {
  let chars = 0;
  watched(RegExp.prototype, "exec", (self, [text], call) => {
    const pattern = self instanceof RegExp ? self : null;
    const start = pattern !== null && (pattern.global || pattern.sticky) ? pattern.lastIndex : 0;
    const found = call() as RegExpExecArray | null;
    chars += Math.max(0, (found === null ? String(text).length : found.index + found[0].length) - start);
    if (chars > limit) throw new Error(`more than ${limit} characters read by regular expressions`);
    return found;
  }, fn);
  return chars;
}
