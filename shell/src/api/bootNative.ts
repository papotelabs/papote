// The browser's own functions that the sign-in and the session hand-over pass the credential
// through, taken when this module is evaluated (guard.ts imports it first, before any plugin code
// runs in the window) and called through the `Reflect.apply` taken here. Page code that patches
// `JSON.stringify`, `Storage.prototype.setItem`, `Response.prototype.json` or `Function.prototype.call`
// later changes none of them for the shell. No imports: session.ts needs it while it is evaluated,
// before guard.ts is, so it cannot sit in guard.ts.

/** What the session hand-over needs of a storage. */
export type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;

const reflectApply = Reflect.apply;

/** Calls `fn` on `self` with `args` through `Reflect.apply` as it was at boot, never `fn.call`. */
export function apply<R>(fn: (...args: never[]) => R, self: unknown, args: readonly unknown[]): R {
  return reflectApply(fn, self, args) as R;
}

/* eslint-disable @typescript-eslint/unbound-method -- each is called below with `apply`, on its own kind of object. */
const stringify = JSON.stringify;
const parse = JSON.parse;
const hasStorage = typeof Storage !== "undefined";
const getItem = hasStorage ? Storage.prototype.getItem : null;
const setItem = hasStorage ? Storage.prototype.setItem : null;
const removeItem = hasStorage ? Storage.prototype.removeItem : null;
const hasResponse = typeof Response !== "undefined";
const responseJson = hasResponse ? Response.prototype.json : null;
const responseBodyUsed = hasResponse ? (Object.getOwnPropertyDescriptor(Response.prototype, "bodyUsed")?.get ?? null) : null;
/* eslint-enable @typescript-eslint/unbound-method */

/** This tab's `sessionStorage`, as it was at boot; null where there is none or the browser refuses it. */
const bootSessionStorage: Storage | null = (() => {
  try {
    return typeof sessionStorage === "undefined" ? null : sessionStorage;
  } catch {
    return null; // access denied by the browser's settings
  }
})();

/** `JSON.stringify(value)` as it was at boot. */
export function nativeStringify(value: unknown): string {
  return apply(stringify, JSON, [value]);
}

/** `JSON.parse(text)` as it was at boot. Throws as it does. */
export function nativeParse(text: string): unknown {
  return apply(parse, JSON, [text]);
}

/** The tab's `sessionStorage` through the methods taken at boot; null where there is none. */
export function bootStorage(): Store | null {
  const store = bootSessionStorage;
  if (store === null || getItem === null || setItem === null || removeItem === null) return null;
  return {
    getItem: (key) => apply(getItem, store, [key]),
    setItem: (key, value) => { apply(setItem, store, [key, value]); },
    removeItem: (key) => { apply(removeItem, store, [key]); },
  };
}

/**
 * Whether `value` is certainly not a browser `Response`: the `bodyUsed` getter taken at boot refuses
 * it. A getter throws at once, where `json` on the wrong object answers a rejected promise, so this
 * is told apart from a real `Response` whose body cannot be read.
 */
function notAResponse(value: unknown): boolean {
  if (responseBodyUsed === null) return false;
  try {
    apply(responseBodyUsed, value, []);
    return false;
  } catch {
    return true;
  }
}

/**
 * `response.json()` with the `json` taken at boot. Its rejection (a body that cannot be read or is
 * not JSON) is the caller's to catch: a real `Response` is never read through the `json` the page
 * has now. Only an object that is no `Response` (a test's fake) answers its own.
 */
export function nativeResponseJson(response: Response): Promise<unknown> {
  if (responseJson === null || notAResponse(response)) return response.json() as Promise<unknown>;
  return apply(responseJson, response, []) as Promise<unknown>;
}
