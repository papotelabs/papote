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
 *
 * The setter is there only while `read` runs, and removed whether it returns or throws. `read`
 * must be synchronous (a promise is refused): no other code of the worker, another test's
 * included, runs while it does, so none of it is counted or sees the setter.
 */
export function parserSteps(read: () => unknown, { compare = true }: { compare?: boolean } = {}): number {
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
 * Runs `fn` with `owner[name]` wrapped: `seen` gets each call's `this`, arguments and result. A
 * plain wrapper, not a spy: a spy records every call's arguments, result and context, which made
 * a count of hundreds of thousands of calls several times slower than the work counted (776 ms
 * against 197 ms for the HTML scanner's floods). Restored whether `fn` returns or throws; `fn` is
 * synchronous, so no other code of the worker runs while the wrapper is in place.
 */
function watched(owner: object, name: string, seen: (self: unknown, args: unknown[], result: unknown) => void, fn: () => void): void {
  const original = Object.getOwnPropertyDescriptor(owner, name);
  const method: unknown = original?.value;
  if (original === undefined || typeof method !== "function") throw new Error(`${name} is not a method of its own`);
  Object.defineProperty(owner, name, {
    ...original,
    value: function watchedCall(this: unknown, ...args: unknown[]): unknown {
      const result: unknown = Reflect.apply(method, this, args);
      seen(this, args, result);
      return result;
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
 * `limit`, the call past it throws, so a run that would never end (a backtracking match) fails at
 * once rather than holding the worker, which no test deadline can interrupt.
 */
export function callsOf(owner: object, name: string, fn: () => void, limit = Infinity): number {
  let calls = 0;
  watched(owner, name, () => {
    calls += 1;
    if (calls > limit) throw new Error(`more than ${limit} calls of ${name}`);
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
 * The characters `fn` has `String.prototype.indexOf` read: from where each search starts to what
 * it finds, or to the text's end when nothing. A search started anew from each place crosses the
 * text again each time.
 */
export function searchedChars(fn: () => void): number {
  let chars = 0;
  watched(String.prototype, "indexOf", (self, [, from], found) => {
    chars += (found === -1 ? String(self).length : Number(found)) - Number(from ?? 0);
  }, fn);
  return chars;
}
