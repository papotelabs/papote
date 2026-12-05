// Runs the built component (dist/backend/wiki.wasm) in Papote's real runner, as the host starts
// it: compile into a cache (`--compile`), then the start configuration on the first stdin line,
// then JSON-RPC messages, one per line. A lab folder in the temp folder is the workspace; the
// grant `${workspace}/.papote` is pre-opened as `/workspace/.papote`, as the host does. Checks the
// tools, the tab's handlers, `wiki:` links, and the lock (a held one is busy after five seconds,
// which needs the component's clock and sleep). Run `pnpm build:backend` first, and build the
// runner (`cargo build -p papote-plugin-runner` at the repository's root).
//
//   node scripts/runner-smoke.mjs [path to papote-plugin-runner]

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { cargoTargetDir } from "../../../tools/cargo-target-dir.mjs";

const here = fileURLToPath(new URL("..", import.meta.url));
const exe = process.platform === "win32" ? ".exe" : "";
const runner = process.argv[2] ?? join(cargoTargetDir(join(here, "..", "..")), "debug", `papote-plugin-runner${exe}`);
const component = join(here, "dist", "backend", "wiki.wasm");

const lab = mkdtempSync(join(tmpdir(), "papote-wiki-smoke-"));
const p = (...s) => join(lab, ...s);
for (const d of ["ws/.papote/wiki/notes", "app/data", "app/cache", "app/compiled"]) mkdirSync(p(d), { recursive: true });
writeFileSync(p("ws/.papote/wiki/notes/draft.md"), "# Draft\n");

let failed = 0;
const check = (name, ok, detail) => {
  const suffix = ok ? "" : `: ${detail}`;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${suffix}`);
  if (!ok) failed++;
};

const compiled = spawnSync(runner, ["--compile", component, p("app/compiled/wiki")], { encoding: "utf8" });
check("compile", compiled.status === 0, compiled.stderr || compiled.error?.message);
if (compiled.status !== 0) process.exit(1);

const config = {
  plugin: "wiki",
  workspace: "smoke",
  component,
  compiledRoot: p("app/compiled"),
  compiledCache: p("app/compiled/wiki"),
  appData: p("app"),
  ownData: p("app/data"),
  ownCache: p("app/cache"),
  preopens: [
    { host: p("ws/.papote"), guest: "/workspace/.papote", access: "readWrite" },
    { host: p("app/data"), guest: "/data", access: "readWrite" },
  ],
  network: [],
  programs: [],
  secrets: [],
  limits: { memoryBytes: 256 * 1024 * 1024, toolCallMs: 120000, handlerCallMs: 15000 },
};

const child = spawn(runner, [], { stdio: ["pipe", "pipe", "pipe"] });
let stderr = "";
child.stderr.on("data", (d) => (stderr += d));
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
child.stdin.write(`${JSON.stringify(config)}\n`);

let id = 0;
const notifications = [];
const settings = { folder: ".papote/wiki", rewriteLinks: true, maxPageChars: 200000, maxSources: 500, searchMaxResults: 50 };
async function request(method, params) {
  const mine = ++id;
  child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: mine, method, params })}\n`);
  for (;;) {
    const next = await Promise.race([lines.next(), new Promise((r) => setTimeout(() => r(null), 30000))]);
    if (!next || next.done) throw new Error(`no answer to ${method}; stderr:\n${stderr}`);
    const msg = JSON.parse(next.value);
    if (msg.method === "settings.get" && msg.id !== undefined) {
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: msg.id, result: settings })}\n`);
      continue;
    }
    if (msg.id === undefined) {
      notifications.push(msg);
      continue;
    }
    return msg;
  }
}
const tool = async (name, args) => {
  const r = (await request("tools/call", { name, arguments: args })).result;
  return { text: r?.content?.[0]?.text ?? "", isError: r?.isError === true };
};

try {
  const init = await request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke", version: "0" }, _meta: { "papote/settings": settings } });
  check("initialize", init.result?.serverInfo?.name === "wiki", JSON.stringify(init));
  const listed = await request("tools/list", {});
  check("tools/list", JSON.stringify(listed.result?.tools?.map((t) => t.name)) === '["list","create","update","delete"]', JSON.stringify(listed));

  const created = await tool("create", { name: "Runner", description: "Starts the app.", markdown: "# Runner\n\n## Restarts\n", sources: [{ kind: "file", path: "src/run.rs" }] });
  const createdValue = created.isError ? {} : JSON.parse(created.text);
  check("create", createdValue.page === ".papote/wiki/runner.md" && existsSync(p("ws/.papote/wiki/runner.md")), created.text);
  check("index written", JSON.parse(readFileSync(p("ws/.papote/wiki.json"), "utf8")).docs[0].name === "Runner", "");
  check("changed and linksChanged sent", notifications.some((n) => n.method === "view.event" && n.params?.name === "changed") && notifications.some((n) => n.method === "linksChanged"), JSON.stringify(notifications));

  const other = await tool("create", { name: "Overview", description: "", markdown: "See [[Runner#restarts]]." });
  const renamed = await tool("update", { id: createdValue.id, name: "Runs" });
  const overview = (await request("get", { id: JSON.parse(other.text).id })).result;
  check("a rename carries the heading link", !renamed.isError && overview?.documentation === "See [[Runs#restarts]].", JSON.stringify(overview));

  const list = (await request("list", {})).result;
  check("list with the unlisted page", list?.docs?.length === 2 && list?.orphans?.[0]?.path === "wiki/notes/draft.md", JSON.stringify(list));

  const links = (await request("resolveLink", { workspace: "smoke", links: ["wiki:runs#restarts", "wiki:Nope"] })).result;
  check("resolveLink", links?.results?.[0]?.route === `/w/smoke/wiki/${createdValue.id}/restarts` && links?.results?.[1]?.error === "not-found", JSON.stringify(links));

  const found = (await request("search", { q: "starts" })).result;
  check("search", found?.total === 2 && found?.hits?.[0]?.field === "description" && found?.hits?.[1]?.field === "text", JSON.stringify(found));

  writeFileSync(p("ws/.papote/wiki.lock"), "held by another writer\n");
  const started = Date.now();
  const busy = await tool("delete", { id: createdValue.id });
  const waited = Date.now() - started;
  check("a held lock is busy after five seconds", busy.isError && busy.text === "another change to the wiki is in progress; try again" && waited >= 4500 && waited < 12000, `${busy.text} after ${waited} ms`);
  rmSync(p("ws/.papote/wiki.lock"));

  const deleted = await tool("delete", { id: createdValue.id });
  check("delete", !deleted.isError && !existsSync(p("ws/.papote/wiki/runs.md")), deleted.text);
} catch (error) {
  check("the run", false, error.message);
} finally {
  child.stdin.end();
  child.kill();
  rmSync(lab, { recursive: true, force: true });
}
if (failed) {
  console.error(`${failed} check(s) failed; runner stderr:\n${stderr}`);
  process.exit(1);
}
console.log("all checks passed");
