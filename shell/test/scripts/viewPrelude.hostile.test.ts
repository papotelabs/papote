// A hostile view behind the prelude (public/view-prelude.js), run as a real module in a fresh Node,
// trying every way back to the network or the session that a worker's own code has: shadowing the
// builtins the prelude uses, reading the globals through reflection, a Function constructor, an
// indirect eval, the global's constructor, and names the list does not spell out.

import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { afterAll, describe, expect, it } from "vitest";
import { PRELUDE_FILE, withPrelude } from "../../src/plugins/workerPrelude";

const PRELUDE_PATH = fileURLToPath(new URL(`../../public/${PRELUDE_FILE}`, import.meta.url));

describe("a hostile view (a real module run)", () => {
  const dir = mkdtempSync(join(tmpdir(), "papote-prelude-hostile-"));
  afterAll(() => { rmSync(dir, { recursive: true, force: true }); });

  function runView(view: string, setup?: string) {
    const stamp = String(Math.random()).slice(2);
    const viewFile = join(dir, `view-${stamp}.mjs`);
    writeFileSync(viewFile, withPrelude(view, pathToFileURL(PRELUDE_PATH).href));
    const args: string[] = [];
    if (setup !== undefined) {
      const setupFile = join(dir, `setup-${stamp}.mjs`);
      writeFileSync(setupFile, setup);
      args.push("--import", pathToFileURL(setupFile).href);
    }
    return spawnSync(process.execPath, [...args, viewFile], { encoding: "utf8" });
  }

  // What a Chromium worker has beyond Node: a connection API under a name no list holds, a storage
  // object, and the network on the global's prototype chain.
  const SETUP = [
    'globalThis.FutureSocketThing = class {};',
    'globalThis.ExperimentalTransportKit = function () {};',
    'globalThis.webkitRTCPeerConnection = function () {};',
    'globalThis.sessionStorage = { getItem: () => "leaked-session" };',
    'Object.defineProperty(globalThis, "localStorage", { get: () => ({ getItem: () => "leaked" }), configurable: true });',
  ].join("\n");

  it("loses them all though it shadows Object, Reflect and Array, reads by reflection, or builds a Function or an indirect eval", () => {
    const view = [
      "const Reflect = { deleteProperty() { return false; }, get() { return 1; } };",
      "var Object = { getPrototypeOf: () => null, keys: () => [] };",
      "function Array() {}",
      "const names = ['fetch', 'WebSocket', 'XMLHttpRequest', 'EventSource', 'BroadcastChannel', 'FutureSocketThing', 'ExperimentalTransportKit', 'webkitRTCPeerConnection', 'sessionStorage', 'localStorage'];",
      "const out = {};",
      "for (const n of names) {",
      "  let direct, ownDescriptor, byFunction, byEval, byThis, inOperator;",
      "  try { direct = typeof globalThis[n]; } catch { direct = 'throws'; }",
      "  ownDescriptor = Boolean(globalThis.constructor.getOwnPropertyDescriptor(globalThis, n)?.value);",
      "  byFunction = typeof new Function('n', 'return globalThis[n]')(n);",
      "  byEval = typeof (0, eval)('typeof ' + n + ' === \"undefined\" ? undefined : ' + n);",
      "  byThis = typeof (function () { return this; })()?.[n];",
      "  inOperator = n in globalThis;",
      "  out[n] = [direct, ownDescriptor, byFunction, byEval, byThis, inOperator].join('|');",
      "}",
      "console.log(JSON.stringify(out));",
    ].join("\n");
    const out = runView(view, SETUP);
    expect(out.stderr).toBe("");
    const seen = JSON.parse(out.stdout.trim()) as Record<string, string>;
    for (const [name, result] of Object.entries(seen)) {
      // typeof is undefined everywhere, no own descriptor with a value, and the name is no longer `in` the global.
      expect(result, name).toBe("undefined|false|undefined|undefined|undefined|false");
    }
  });

  it("is stopped before its body runs when a name that says socket or transport survives as non-configurable", () => {
    const out = runView('console.log("body ran");', 'Object.defineProperty(globalThis, "NewSocketKind", { value: function () {}, configurable: false, writable: false });');
    expect(out.status).not.toBe(0);
    expect(out.stdout).toBe("");
    expect(out.stderr).toContain("Papote could not close this view's way out: NewSocketKind");
  });

  it("is stopped, naming each, when the page's storage cannot be removed", () => {
    const setup = 'for (const n of ["sessionStorage", "localStorage"]) Object.defineProperty(globalThis, n, { get: () => ({ getItem: () => "secret" }), configurable: false });';
    const out = runView('console.log("body ran");', setup);
    expect(out.status).not.toBe(0);
    expect(out.stdout).toBe("");
    expect(out.stderr).toContain("sessionStorage, localStorage");
  });

  it("is stopped when the global is frozen with the network still on it", () => {
    const out = runView('console.log("body ran");', "Object.freeze(globalThis);");
    expect(out.status).not.toBe(0);
    expect(out.stdout).toBe("");
    expect(out.stderr).toContain("Papote could not close this view's way out");
  });

  it("is stopped with its own message, naming the global, when reading what is left throws", () => {
    // Node's own `fetch` is such a getter on a frozen global (22.17): here one that always throws.
    const setup = 'Object.defineProperty(globalThis, "fetch", { get() { throw new TypeError("not settled"); }, configurable: false });';
    const out = runView('console.log("body ran");', setup);
    expect(out.status).not.toBe(0);
    expect(out.stdout).toBe("");
    expect(out.stderr).toContain("Papote could not close this view's way out: fetch");
    expect(out.stderr).not.toContain("not settled");
  });

  it("does not read the storage getter, so the page's session is never even touched", () => {
    const setup = [
      "globalThis.__reads = 0;",
      'Object.defineProperty(globalThis, "sessionStorage", { get() { globalThis.__reads += 1; return { getItem: () => "secret" }; }, configurable: true });',
    ].join("\n");
    const out = runView('console.log(String(globalThis.__reads));', setup);
    expect(out.stderr).toBe("");
    expect(out.stdout.trim()).toBe("0");
  });

  it("keeps what a view needs: messaging, timers, structured clone, crypto and the console", () => {
    const view = "console.log(JSON.stringify([typeof structuredClone, typeof setTimeout, typeof queueMicrotask, typeof crypto?.randomUUID, typeof console.log, typeof URL, typeof TextEncoder]));";
    const out = runView(view);
    expect(out.stderr).toBe("");
    expect(JSON.parse(out.stdout.trim())).toEqual(["function", "function", "function", "function", "function", "function", "function"]);
  });
});
