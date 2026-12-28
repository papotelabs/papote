// A view's module behind the prelude (public/view-prelude.js), run as a real module in a fresh
// Node: the prelude is imported on the view's first line, so a view that declares its own
// `globalThis` still loses the network, and a view whose way out survives never runs.

import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { afterAll, describe, expect, it } from "vitest";
import { PRELUDE_FILE, withPrelude } from "../../src/plugins/workerPrelude";

/** The prelude as the app serves it. */
const PRELUDE_PATH = fileURLToPath(new URL(`../../public/${PRELUDE_FILE}`, import.meta.url));

describe("a view that shadows globalThis (a real module run)", () => {
  const dir = mkdtempSync(join(tmpdir(), "papote-prelude-"));
  afterAll(() => { rmSync(dir, { recursive: true, force: true }); });

  /** Runs `view` as a module behind the prelude in a fresh Node; `setup` runs before both (`--import`). */
  function runView(view: string, setup?: string) {
    const viewFile = join(dir, `view-${String(Math.random()).slice(2)}.mjs`);
    writeFileSync(viewFile, withPrelude(view, pathToFileURL(PRELUDE_PATH).href));
    const args = [];
    if (setup !== undefined) {
      const setupFile = join(dir, `setup-${String(Math.random()).slice(2)}.mjs`);
      writeFileSync(setupFile, setup);
      args.push("--import", pathToFileURL(setupFile).href);
    }
    return spawnSync(process.execPath, [...args, viewFile], { encoding: "utf8" });
  }

  // Node has fetch, WebSocket and BroadcastChannel as globals, as a worker has.
  const VIEW = [
    "function globalThis() {}",
    "console.log(JSON.stringify({ shadowed: typeof globalThis, fetch: typeof fetch, WebSocket: typeof WebSocket, BroadcastChannel: typeof BroadcastChannel }));",
  ].join("\n");

  it("still loses its way out", () => {
    const out = runView(VIEW);
    expect(out.stderr).toBe("");
    expect(JSON.parse(out.stdout.trim())).toEqual({ shadowed: "function", fetch: "undefined", WebSocket: "undefined", BroadcastChannel: "undefined" });
  });

  it("cannot reach the server's origin, nor the session kept for the browser sign-in", () => {
    // A page served by a remote papote-server: its origin is where a same-origin worker would call.
    const view = [
      'const origin = "https://papote.example.test";',
      "const tried = {};",
      'for (const [name, run] of Object.entries({',
      '  fetch: () => fetch(origin + "/papote/session", { method: "DELETE" }),',
      '  socket: () => new WebSocket("wss://papote.example.test", ["papote.v1", "token.x"]),',
      '  xhr: () => new XMLHttpRequest(),',
      '  events: () => new EventSource(origin),',
      '  session: () => sessionStorage.getItem("papote.session"),',
      '  local: () => localStorage.getItem("papote.session"),',
      "})) {",
      "  try { run(); tried[name] = \"reached\"; } catch (e) { tried[name] = e.name; }",
      "}",
      "console.log(JSON.stringify(tried));",
    ].join("\n");
    // The page's storage, as a runtime that exposed it: still gone behind the prelude.
    const setup = 'for (const n of ["sessionStorage", "localStorage"]) Object.defineProperty(globalThis, n, { value: { getItem: () => "secret-session" }, configurable: true, writable: true });';
    const out = runView(view, setup);
    expect(out.stderr).toBe("");
    const tried = JSON.parse(out.stdout.trim()) as Record<string, string>;
    // Every attempt throws a ReferenceError (the name is not defined): none was reached.
    expect(tried).toEqual({ fetch: "ReferenceError", socket: "ReferenceError", xhr: "ReferenceError", events: "ReferenceError", session: "ReferenceError", local: "ReferenceError" });
  });

  it("is stopped before its body runs when a global survives", () => {
    const out = runView(VIEW, 'Object.defineProperty(globalThis, "WebSocket", { value: function () {}, configurable: false, writable: false });');
    expect(out.status).not.toBe(0);
    expect(out.stdout).toBe("");
    expect(out.stderr).toContain("Papote could not close this view's way out: WebSocket");
  });
});
