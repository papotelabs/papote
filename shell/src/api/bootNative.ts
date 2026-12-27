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
const responseJson = typeof Response !== "undefined" ? Response.prototype.json : null;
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

/** `response.json()` with the `json` taken at boot; a `Response` of another kind (a test's fake) answers its own. */
export function nativeResponseJson(response: Response): Promise<unknown> {
  if (responseJson !== null) {
    // Only the call's own refusal is caught here: the promise it answers is handed back as it is.
    let answer: unknown = null;
    let refused = false;
    try {
      answer = apply(responseJson, response, []);
    } catch (error) {
      // Not a real `Response` (the method refuses it): only a test's fake gets here.
      if (!(error instanceof TypeError)) throw error;
      refused = true;
    }
    if (!refused) return answer as Promise<unknown>;
  }
  return response.json() as Promise<unknown>;
}
