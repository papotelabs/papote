// The dev loop's copy of the shell's sources (scripts/dev-source-snapshot.mjs), against a real Vite
// server in middleware mode over a fixture folder, watching nothing as under the dev loop: a module
// first asked for after the files changed is served as it was at the start, beside the old modules
// it imports. Without the plugin the same steps serve the new one, which needs an export the old
// module never had: the blank Settings page.

import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createServer, type Plugin, type ViteDevServer } from "vite";
import { afterEach, describe, expect, it } from "vitest";
import { inDevLoop } from "../../scripts/dev-server-options.mjs";
import { devSourceSnapshot, keyOf, readSources } from "../../scripts/dev-source-snapshot.mjs";

const A_OLD = "export const one = 1;\n";
const A_NEW = "export const one = 1;\nexport const two = 2;\n";
const B_OLD = "import { one } from \"./a\";\nimport { gone } from \"./lib/gone\";\nexport const b = one + gone;\n";
const B_NEW = "import { two } from \"./a\";\nimport { added } from \"./added\";\nexport const b = two + added;\n";

let dir = "";
let server: ViteDevServer | undefined;

afterEach(async () => {
  await server?.close();
  server = undefined;
  rmSync(dir, { recursive: true, force: true });
});

/** The fixture as the server finds it at its start: a module A, a page B loaded lazily, B's helper, a text and an outside file. */
function fixture(): string {
  dir = realpathSync.native(mkdtempSync(join(tmpdir(), "papote-snapshot-")));
  mkdirSync(join(dir, "src", "lib"), { recursive: true });
  mkdirSync(join(dir, "src", "node_modules", "dep"), { recursive: true });
  writeFileSync(join(dir, "src", "a.ts"), A_OLD);
  writeFileSync(join(dir, "src", "b.ts"), B_OLD);
  writeFileSync(join(dir, "src", "lib", "gone.ts"), "export const gone = 3;\n");
  writeFileSync(join(dir, "src", "main.ts"), "import { one } from \"./a\";\nexport const page = () => import(\"./b\");\nexport { one };\n");
  writeFileSync(join(dir, "src", "notes.json"), "{ \"line\": \"old\" }\r\n");
  writeFileSync(join(dir, "src", "node_modules", "dep", "index.js"), "export default 1;\n");
  writeFileSync(join(dir, "outside.ts"), "export const outside = \"old\";\n");
  return dir;
}

async function serve(plugins: Plugin[]): Promise<ViteDevServer> {
  server = await createServer({
    root: dir,
    configFile: false,
    logLevel: "silent",
    appType: "custom",
    plugins,
    optimizeDeps: { noDiscovery: true, include: [] },
    server: { middlewareMode: true, watch: null, hmr: false, ws: false },
  });
  return server;
}

async function code(s: ViteDevServer, url: string): Promise<string> {
  const result = await s.environments.client.transformRequest(url);
  if (result === null) throw new Error(`nothing for ${url}`);
  return result.code;
}

/** A pull, or an agent's edit, once the window has loaded A: B now needs A's new export. */
function editAfterStart(): void {
  writeFileSync(join(dir, "src", "a.ts"), A_NEW);
  writeFileSync(join(dir, "src", "b.ts"), B_NEW);
  writeFileSync(join(dir, "src", "added.ts"), "export const added = 4;\n");
  rmSync(join(dir, "src", "lib", "gone.ts"));
  writeFileSync(join(dir, "src", "notes.json"), "{ \"line\": \"new\" }\n");
  writeFileSync(join(dir, "outside.ts"), "export const outside = \"new\";\n");
}

describe("the dev loop's copy of the sources", () => {
  it("serves a lazily imported module as it was at the start, beside the old module it imports", async () => {
    fixture();
    const s = await serve([devSourceSnapshot({ roots: [join(dir, "src")] })]);
    expect(await code(s, "/src/main.ts")).toContain("import(\"/src/b.ts\")");
    expect(await code(s, "/src/a.ts")).not.toContain("two");
    editAfterStart();
    const b = await code(s, "/src/b.ts");
    expect(b).toContain("import { one } from \"/src/a.ts\"");
    expect(b).not.toContain("two");
    // Its helper, deleted since, is still found and served from the copy.
    expect(b).toContain("/src/lib/gone.ts");
    expect(await code(s, "/src/lib/gone.ts")).toContain("gone = 3");
    expect(await code(s, "/src/a.ts")).not.toContain("two");
  });

  it("without it, the same steps serve the new module beside the old one: the mix that blanked Settings", async () => {
    fixture();
    const s = await serve([]);
    await code(s, "/src/main.ts");
    expect(await code(s, "/src/a.ts")).not.toContain("two");
    editAfterStart();
    expect(await code(s, "/src/b.ts")).toContain("import { two } from \"/src/a.ts\"");
    // A's transform is the old one, so the browser's import of `two` fails.
    expect(await code(s, "/src/a.ts")).not.toContain("two");
  });

  it("answers `?raw` from the copy, line endings kept, and leaves files outside its roots to the disk", async () => {
    fixture();
    const s = await serve([devSourceSnapshot({ roots: [join(dir, "src")] })]);
    editAfterStart();
    expect(await code(s, "/src/notes.json?raw")).toContain(JSON.stringify("{ \"line\": \"old\" }\r\n"));
    expect(await code(s, "/src/notes.json")).toContain("old");
    expect(await code(s, "/outside.ts")).toContain("\"new\"");
  });

  it("refuses a file added after the start, saying why", async () => {
    fixture();
    const s = await serve([devSourceSnapshot({ roots: [join(dir, "src")] })]);
    editAfterStart();
    await expect(code(s, "/src/added.ts")).rejects.toThrow(/added after the dev server started/);
  });

  it("keeps one file named as a root, no node_modules, and asks for the warm-up", () => {
    fixture();
    const files = readSources([join(dir, "src"), join(dir, "outside.ts")]);
    expect(files.has(keyOf(join(dir, "outside.ts")))).toBe(true);
    expect(files.has(keyOf(join(dir, "src", "lib", "gone.ts")))).toBe(true);
    expect([...files.keys()].some((k) => k.includes("node_modules"))).toBe(false);
    const plugin = devSourceSnapshot({ roots: [], warm: ["./src/main.ts"] });
    const config = plugin.config as () => unknown;
    expect(config()).toEqual({ server: { warmup: { clientFiles: ["./src/main.ts"] } } });
    expect((devSourceSnapshot({ roots: [] }).config as () => unknown)()).toBeUndefined();
  });
});

describe("the copy's keys", () => {
  it("are one per file on Windows, whatever the slashes and the case", () => {
    expect(keyOf("C:\\Repo\\Shell\\src\\a.ts", "win32")).toBe("c:/repo/shell/src/a.ts");
    expect(keyOf("c:/repo/shell/src/a.ts", "win32")).toBe("c:/repo/shell/src/a.ts");
    expect(keyOf("/repo/Shell/src/../src/a.ts", "linux")).toBe("/repo/Shell/src/a.ts");
  });
});

describe("inDevLoop", () => {
  it("is the dev loop's variable, never in a Vitest run", () => {
    expect(inDevLoop({ PAPOTE_DEV_LOOP_REQUEST: "C:\\t\\restart-request" })).toBe(true);
    expect(inDevLoop({ PAPOTE_DEV_LOOP_REQUEST: "C:\\t\\restart-request", VITEST: "true" })).toBe(false);
    expect(inDevLoop({ PAPOTE_DEV_LOOP_REQUEST: "" })).toBe(false);
    expect(inDevLoop({})).toBe(false);
  });
});
