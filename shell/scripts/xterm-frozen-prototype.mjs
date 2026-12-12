// xterm.js under a frozen `Object.prototype`. Used by vite.config.ts.
//
// The desktop app freezes the main frame's `Object.prototype` before the page runs (FREEZE_SCRIPT
// in crates/papote-app/src/main.rs). xterm 6 and its WebGL addon each bundle VS Code's
// `KeyCodeUtils` namespace, which gives a plain object its own `toString` by assignment
// (`o.toString=s`): with the inherited `toString` frozen, that assignment throws (the "override
// mistake"), so the module fails to load and every terminal stays on "No terminal session". A
// browser without the freeze never shows it. The fix defines the property instead, which a frozen
// prototype does not block.

/** The packages whose ESM bundle holds the assignment, left out of Vite's dependency optimiser. */
export const XTERM_PATCHED = ["@xterm/xterm", "@xterm/addon-webgl"];

/** `<object>.toString=<function>;`, as the minified namespace writes it. */
const ASSIGN = /\b([A-Za-z_$][\w$]*)\.toString=([A-Za-z_$][\w$]*);/g;

/**
 * Whether `id` is one of the patched bundles (`@xterm/xterm/lib/xterm.mjs`,
 * `@xterm/addon-webgl/lib/addon-webgl.mjs`), through pnpm's store or not.
 * @param {string} id
 */
export function isXtermBundle(id) {
  const [file = id] = id.split("?");
  return /[\\/]@xterm[\\/](xterm[\\/]lib[\\/]xterm|addon-webgl[\\/]lib[\\/]addon-webgl)\.mjs$/.test(file);
}

/**
 * The bundle with its one `toString` assignment made a definition. Throws when it does not hold
 * exactly one (an xterm upgrade): look again rather than ship a terminal that cannot load in the app.
 * @param {string} code
 * @returns {string}
 */
export function xtermForFrozenPrototype(code) {
  const found = [...code.matchAll(ASSIGN)].length;
  if (found !== 1) {
    throw new Error(`xterm-frozen-prototype: expected one "<object>.toString=<function>;" in the bundle, found ${found}; check the new xterm under a frozen Object.prototype`);
  }
  return code.replace(ASSIGN, (_, obj, fn) => `Object.defineProperty(${obj},"toString",{value:${fn},writable:!0,enumerable:!0,configurable:!0});`);
}

/**
 * The Vite plugin. The patched packages are left out of the dependency optimiser (vite.config.ts),
 * so in dev as in a build their modules go through this transform.
 * @returns {import("vite").Plugin}
 */
export function xtermFrozenPrototype() {
  return {
    name: "papote-xterm-frozen-prototype",
    enforce: "pre",
    transform(code, id) {
      if (!isXtermBundle(id)) return null;
      return { code: xtermForFrozenPrototype(code), map: null };
    },
  };
}
