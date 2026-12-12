// Runs the built component (dist/backend/files.wasm) in Papote's real runner, as the host
// starts it: compile into a cache (`--compile`), then the start configuration on the first
// stdin line, then JSON-RPC messages, one per line. A lab folder in the temp folder is the
// workspace; `rg` is granted with no recorded path, so the runner answers `program-missing`
// and the plugin must fall back to its own search. The settings come in `initialize` and
// `papote/settings.changed`; a `settings.get` of the runner's is answered as the host does. Run `pnpm build:backend` first, and build
// the runner (`cargo build -p papote-plugin-runner` at the repository's root).
//
//   node scripts/runner-smoke.mjs [path to papote-plugin-runner]

import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { cargoTargetDir } from "../../../tools/cargo-target-dir.mjs";

const here = fileURLToPath(new URL("..", import.meta.url));
const exe = process.platform === "win32" ? ".exe" : "";
const runner = process.argv[2] ?? join(cargoTargetDir(join(here, "..", "..")), "debug", `papote-plugin-runner${exe}`);
const component = join(here, "dist", "backend", "files.wasm");

const lab = mkdtempSync(join(tmpdir(), "papote-files-smoke-"));
const p = (...s) => join(lab, ...s);
for (const d of ["ws/src", "app/data", "app/cache", "app/compiled"]) mkdirSync(p(d), { recursive: true });
writeFileSync(p("ws/src/main.rs"), "fn main() {\n    restart();\n}\n");
writeFileSync(p("ws/notes.md"), "# Notes\nrestart the server\n");
writeFileSync(p("ws/big.txt"), "x".repeat(2000));
writeFileSync(p("ws/logo.png"), Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0]));

let failed = 0;
const check = (name, ok, detail) => {
  const suffix = ok ? "" : `: ${detail}`;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${suffix}`);
  if (!ok) failed++;
};

const compiled = spawnSync(runner, ["--compile", component, p("app/compiled/files")], { encoding: "utf8" });
check("compile", compiled.status === 0, compiled.stderr || compiled.error?.message);
if (compiled.status !== 0) process.exit(1);

const config = {
  plugin: "files",
  workspace: "smoke",
  component,
  compiledRoot: p("app/compiled"),
  compiledCache: p("app/compiled/files"),
  appData: p("app"),
  ownData: p("app/data"),
  ownCache: p("app/cache"),
  preopens: [
    { host: p("ws"), guest: "/workspace", access: "readWrite" },
    { host: p("app/data"), guest: "/data", access: "readWrite" },
  ],
  network: [],
  programs: [{ name: "rg", path: null }],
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
let settingsAsked = 0;
// The values the host resolves from the manifest's defaults (no settings file).
const settings = { exclude: ["target/", "node_modules/", "*.lock", ".env*", "dist/"], respectGitignore: true, maxOpenMB: 10, maxReadKB: 256, searchMaxMatches: 50, searchContext: 0, formatOnSave: true, liveDebounceMs: 300, liveMaxKB: 1024 };
/** The `slot.call`s the component sent, and how this stand-in for the core answers them. */
const slotCalls = [];
let answerSlot = (params) => ({ results: [], steps: [], result: params.args, errors: [] });
const notify = (method, params) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", method, params })}\n`);
async function request(method, params) {
  const mine = ++id;
  child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: mine, method, params })}\n`);
  for (;;) {
    const next = await Promise.race([lines.next(), new Promise((r) => setTimeout(() => r(null), 120000))]);
    if (!next || next.done) throw new Error(`no answer to ${method}; stderr:\n${stderr}`);
    const msg = JSON.parse(next.value);
    if (msg.method === "settings.get" && msg.id !== undefined) {
      settingsAsked++;
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: msg.id, result: settings })}\n`);
      continue;
    }
    if (msg.method === "slot.call" && msg.id !== undefined) {
      slotCalls.push(msg.params);
      const answer = answerSlot(msg.params);
      const reply = answer instanceof Error ? { error: { code: -32001, message: answer.message } } : { result: answer };
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: msg.id, ...reply })}
`);
      continue;
    }
    if (msg.id === undefined) {
      notifications.push(msg);
      continue;
    }
    return msg;
  }
}
const call = async (name, args) => {
  const r = (await request("tools/call", { name, arguments: args })).result;
  return { text: r?.content?.[0]?.text ?? "", isError: r?.isError === true };
};

/** `editor.find` in slices, and the kept version of a settled file (a stat inside the component). */
async function findChecks() {
  const body = Array.from({ length: 1200 }, (_, i) => `x line ${i}\n`).join("");
  writeFileSync(p("ws/find.log"), body);
  const old = new Date(Date.now() - 60_000);
  utimesSync(p("ws/find.log"), old, old);
  const log = (await request("editor.open", { path: "find.log" })).result;
  let cursor;
  let calls = 0;
  const lines = [];
  for (;;) {
    const a = (await request("editor.find", { path: "find.log", version: log?.version, query: "X", options: { caseSensitive: false, wholeWord: false, regexp: false }, ...(cursor ? { cursor } : {}) })).result;
    calls += 1;
    if (!a || calls > 10) break;
    for (const m of a.matches) lines.push(m.line);
    if (a.done) break;
    cursor = a.cursor;
  }
  check("editor.find in slices", calls === 3 && lines.length === 1200 && lines[1199] === 1200, `${calls} calls, ${lines.length} matches`);
  const bad = await request("editor.find", { path: "find.log", version: log?.version, query: "a(?=b)", options: { regexp: true } });
  check("editor.find bad-query", bad.error?.message?.startsWith("bad-query: "), JSON.stringify(bad));
  // Same size, same time: the kept version still answers (the component saw the time).
  writeFileSync(p("ws/find.log"), body.replace("x line 0", "y line 0"));
  utimesSync(p("ws/find.log"), old, old);
  const kept = (await request("editor.read", { path: "find.log", version: log?.version, from: 1, to: 1 })).result;
  check("editor.read kept version", kept?.version === log?.version && kept.text === "y line 0", JSON.stringify(kept));
  const now = new Date();
  utimesSync(p("ws/find.log"), now, now);
  const moved = await request("editor.find", { path: "find.log", version: log?.version, query: "x", options: {} });
  check("editor.find changed", moved.result?.version !== log?.version && moved.result?.done === true, JSON.stringify(moved));
  rmSync(p("ws/find.log"));
}

/**
 * The editor's stage E3: `editor.changes` from a base kept in /data, the version poll, and an
 * agent's edit of a dirty file held as a proposal (decision 13).
 */
async function rebaseChecks() {
  writeFileSync(p("ws/merge.txt"), "one\ntwo\nthree\n");
  const base = (await request("editor.open", { path: "merge.txt" })).result?.version;
  // Opened again: the kept text is marked as used (its time set inside the component).
  await request("editor.open", { path: "merge.txt" });
  writeFileSync(p("ws/merge.txt"), "one\nTWO\nthree\n");
  const polled = (await request("editor.version", { path: "merge.txt" })).result;
  const changes = (await request("editor.changes", { path: "merge.txt", base })).result;
  check("editor.version", typeof polled?.version === "string" && polled.version !== base, JSON.stringify(polled));
  const [c] = changes?.changes ?? [];
  check("editor.changes", changes?.version === polled?.version && changes.changes.length === 1 && c.from === 4 && c.to === 8 && c.insert === "TWO\n", JSON.stringify(changes));
  const unknown = (await request("editor.changes", { path: "merge.txt", base: "0123456789ab" })).result;
  check("editor.changes reload", unknown?.reload === true, JSON.stringify(unknown));

  await request("editor.dirty", { path: "merge.txt", dirty: true });
  const held = await call("edit", { path: "merge.txt", old: "three", new: "3" });
  const answer = JSON.parse(held.text);
  check("edit of a dirty file held", !held.isError && answer.pending === true && readFileSync(p("ws/merge.txt"), "utf8") === "one\nTWO\nthree\n", held.text);
  const told = notifications.findLast((n) => n.method === "view.event" && n.params.name === "proposal");
  check("proposal told to the view", told?.params?.data?.path === "merge.txt", JSON.stringify(told));
  const listed = (await request("editor.proposals", { path: "merge.txt" })).result?.proposals ?? [];
  const id = listed[0]?.id;
  const text = (await request("proposal.open", { id })).result?.text;
  check("proposal listed and readable", listed.length === 1 && text === "one\nTWO\n3\n", JSON.stringify({ listed, text }));
  await request("editor.proposal", { id, outcome: "rejected" });
  const after = (await request("editor.proposals", { path: "merge.txt" })).result?.proposals;
  check("proposal settled", Array.isArray(after) && after.length === 0, JSON.stringify(after));
  await request("editor.dirty", { path: "merge.txt", dirty: false });
  rmSync(p("ws/merge.txt"));
}

/** The editor's extension points (stage E4) and the save chain, through `papote:plugin/slots`. */
async function extensionChecks() {
  const options = (await request("editor.options", {})).result;
  check("editor.options", options?.liveDebounceMs === 300 && options.liveMaxKB === 1024, JSON.stringify(options));
  const diag = { from: { line: 1, col: 0 }, to: { line: 1, col: 4 }, severity: "info", message: "TODO" };
  answerSlot = (p) => ({ results: [{ plugin: "demo", contribution: "todos", priority: 0, result: { items: [diag], rev: p.args.rev } }], errors: [] });
  const ext = (await request("editor.extend", { path: "src/main.rs", version: "v1", rev: 1, slot: "files.editor.diagnostics", dirty: false })).result;
  const sent = slotCalls.at(-1);
  check("editor.extend asks the core", sent?.slot === "files.editor.diagnostics" && sent.args.version === "v1" && sent.args.language === "rust" && sent.live === undefined, JSON.stringify(sent));
  check("editor.extend relays", ext?.results?.[0]?.plugin === "demo" && ext.results[0].slot === "files.editor.diagnostics" && ext.results[0].items.length === 1, JSON.stringify(ext));
  const live = (await request("editor.live", { path: "src/main.rs", base: "v1", rev: 2, slots: ["files.editor.diagnostics"], text: "TODO\n" })).result;
  const changed = (await request("editor.live", { path: "src/main.rs", base: "v1", rev: 3, slots: ["files.editor.diagnostics"], since: 2, changes: [{ from: 5, to: 5, insert: "x" }] })).result;
  const liveSent = slotCalls.at(-1);
  check("editor.live passes the text", liveSent?.live === true && liveSent.args.text === "TODO\nx" && liveSent.args.rev === 3 && changed?.results?.[0]?.rev === 3 && live?.results?.length === 1, JSON.stringify({ liveSent, changed }));
  const lost = (await request("editor.live", { path: "src/main.rs", base: "v1", rev: 9, slots: ["files.editor.diagnostics"], since: 7, changes: [] })).result;
  check("editor.live resync", lost?.resync === true, JSON.stringify(lost));
  answerSlot = () => new Error("only the plugin that offers a slot calls it");
  const refused = await request("editor.extend", { path: "src/main.rs", version: "v1", rev: 1, slot: "files.editor.lens", dirty: false });
  check("editor.extend refused", refused.error?.message?.includes("only the plugin"), JSON.stringify(refused));
  // The save chain: a contributor upper-cases "todo"; Files writes it and answers the transform.
  writeFileSync(p("ws/chain.txt"), "a\n");
  const opened = (await request("editor.open", { path: "chain.txt" })).result;
  answerSlot = (p) => ({ steps: [{ plugin: "fmt", contribution: "f", priority: 0 }], result: { ...p.args, text: p.args.text.replace("todo", "TODO") }, errors: [] });
  const saved = (await request("editor.save", { path: "chain.txt", base: opened?.version, rev: 1, changes: [{ from: 0, to: 1, insert: "todo" }] })).result;
  check("editor.save runs the chain", readFileSync(p("ws/chain.txt"), "utf8") === "TODO\n" && saved?.transform?.[0]?.insert === "TODO\n" && slotCalls.at(-1)?.slot === "files.save.transform", JSON.stringify(saved));
  answerSlot = (p) => ({ steps: [], result: p.args, errors: [{ plugin: "fmt", contribution: "f", code: 1, message: "boom" }] });
  const stopped = (await request("editor.save", { path: "chain.txt", base: saved?.version, rev: 2, changes: [{ from: 0, to: 4, insert: "x" }] })).result;
  check("editor.save stopped by the chain", stopped?.error?.code === "transform" && readFileSync(p("ws/chain.txt"), "utf8") === "TODO\n", JSON.stringify(stopped));
  answerSlot = (params) => ({ results: [], steps: [], result: params.args, errors: [] });
  rmSync(p("ws/chain.txt"));
}

try {
  const init = await request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke", version: "0" }, _meta: { "papote/settings": settings } });
  check("initialize", init.result?.serverInfo?.name === "files", JSON.stringify(init));
  const list = await request("tools/list", {});
  const names = list.result?.tools?.map((t) => t.name).join(",");
  check("tools/list", names === "read,search,edit,write", names);

  const read = await call("read", { path: "src/main.rs" });
  const version = /version ([0-9a-f]{12})/.exec(read.text)?.[1];
  check("read", !read.isError && version && read.text.includes("2\t    restart();"), read.text);

  const png = await call("read", { path: "logo.png" });
  check("read binary", JSON.parse(png.text).binary === true, png.text);

  const search = await call("search", { query: "restart" });
  const s = JSON.parse(search.text);
  check("search falls back without rg", s.searchedWith?.startsWith("files (without rg: program-missing") && s.matches === 2, search.text);

  const edit = await call("edit", { path: "src/main.rs", lines: "2", new: "    stop();", version });
  check("edit by lines", !edit.isError && readFileSync(p("ws/src/main.rs"), "utf8").includes("stop();"), edit.text);

  const stale = await call("edit", { path: "src/main.rs", lines: "2", new: "    again();", version });
  check("stale version refused", stale.isError && stale.text.includes("changed since your read"), stale.text);

  const write = await call("write", { path: "tests/new.rs", content: "// new\n" });
  check("write creates", !write.isError && readFileSync(p("ws/tests/new.rs"), "utf8") === "// new\n", write.text);

  const outside = await call("read", { path: "../app/data/x" });
  check("outside refused", outside.isError && outside.text.includes("outside the workspace"), outside.text);

  // The Files tab's handlers, as the view and the editor widget call them.
  const root = (await request("tree.list", { path: "" })).result;
  const rootNames = root?.entries?.map((e) => e.name).join(",");
  check("tree.list", rootNames === "src,tests,big.txt,logo.png,notes.md", JSON.stringify(root));
  const info = (await request("file.info", { path: "logo.png" })).result;
  check("file.info binary", info?.binary === true && info.type === "PNG image" && info.size === 10, JSON.stringify(info));
  const opened = (await request("editor.open", { path: "notes.md" })).result;
  check("editor.open", opened?.text === "# Notes\nrestart the server\n" && opened.lines === 3 && opened.readOnly === false, JSON.stringify(opened));
  const part = (await request("editor.read", { path: "notes.md", version: opened?.version, from: 2, to: 3 })).result;
  check("editor.read", part?.text === "restart the server\n" && part.to === 3, JSON.stringify(part));
  await findChecks();
  await rebaseChecks();
  await extensionChecks();
  const away =await request("tree.list", { path: "../app" });
  check("tree.list outside refused", away.error?.message?.includes("outside the workspace"), JSON.stringify(away));

  // Editing and saving (decision 16: a save over a file changed on disk is refused).
  const saved = (await request("editor.save", { path: "notes.md", base: opened?.version, rev: 1, changes: [{ from: 2, to: 7, insert: "Plans" }] })).result;
  check("editor.save", typeof saved?.version === "string" && readFileSync(p("ws/notes.md"), "utf8") === "# Plans\nrestart the server\n", JSON.stringify(saved));
  const clash = (await request("editor.save", { path: "notes.md", base: opened?.version, rev: 2, changes: [] })).result;
  check("editor.save conflict", clash?.conflict?.version === saved?.version, JSON.stringify(clash));

  // The settings follow papote/settings.changed.
  check("settings from initialize", settingsAsked === 0, `settings.get asked ${settingsAsked} times`);
  check("read within maxReadKB", !(await call("read", { path: "big.txt" })).isError, "refused");
  notify("papote/settings.changed", { changed: { maxReadKB: 1 }, settings: { ...settings, maxReadKB: 1 } });
  const tooBig = await call("read", { path: "big.txt" });
  check("read over a changed maxReadKB", tooBig.isError && tooBig.text.includes("maxReadKB 1"), tooBig.text);

  // The Explorer's actions, and what Files tells the shell and its view.
  const made = (await request("file.create", { path: "docs/todo.md" })).result;
  check("file.create", made?.path === "docs/todo.md" && readFileSync(p("ws/docs/todo.md"), "utf8") === "", JSON.stringify(made));
  const renamed = (await request("file.rename", { from: "docs/todo.md", to: "docs/done.md" })).result;
  check("file.rename", renamed?.to === "docs/done.md", JSON.stringify(renamed));
  const linksChanged = notifications.filter((n) => n.method === "linksChanged");
  check("linksChanged relayed", linksChanged.length >= 1 && linksChanged[0].params.schemes[0] === "file", JSON.stringify(notifications));
  await request("menu.run", { workspace: "smoke", place: "files.tree-row", context: { path: "src", dir: true }, item: "new-file" });
  const event = notifications.find((n) => n.method === "view.event" && n.params?.name === "action");
  check("menu item relayed to the view", event?.params?.name === "action" && event.params.data?.action === "new-file", JSON.stringify(notifications));
  const away2 = (await request("command.run", { workspace: "smoke", command: "quick-open", context: { route: "/w/smoke/git" } })).result;
  const r2 = away2?.route;
  check("command from another tab routes", r2?.tab === "files" && r2.path === undefined && Object.keys(r2.query ?? {}).join() === "do" && r2.query.do === "quick-open", JSON.stringify(away2));
  const shownBefore = notifications.filter((n) => n.method === "view.event").length;
  const onTab = (await request("command.run", { workspace: "smoke", command: "search-files", context: { route: "/w/smoke/files/notes.md" } })).result;
  const relayed = notifications.filter((n) => n.method === "view.event");
  check("command on the tab relayed", JSON.stringify(onTab) === "{}" && relayed.length === shownBefore + 1 && relayed.at(-1).params.data.action === "search-files", JSON.stringify(onTab));

  // Quick open, the Ctrl K provider and file: links.
  const found = (await request("files.find", { query: "main" })).result;
  check("files.find", found?.files?.[0]?.path === "src/main.rs", JSON.stringify(found));
  const pal = (await request("search.palette", { workspace: "smoke", query: "notes", seq: 1, limit: 8, context: { route: "/w/smoke/files/src/main.rs" }, locale: "fr-FR" })).result;
  const palIds = pal?.results?.map((r) => r.id).join(",");
  check("search.palette", palIds === "file:notes.md,find,all", JSON.stringify(pal));
  check("search.palette in English for fr-FR", pal?.results?.[1]?.title === "Find “notes” in main.rs" && pal.results[0].group === "Files", JSON.stringify(pal));
  const icons = (await request("search.palette", { workspace: "smoke", query: "logo", seq: 2, limit: 8, context: {} })).result;
  check("search.palette image icon", icons?.results?.[0]?.icon === "image", JSON.stringify(icons));
  const links = (await request("links.resolve", { workspace: "smoke", links: ["file:src/main.rs#2", "file:nope.rs", "file:notes.md"] })).result;
  check("links.resolve", links?.results?.[0]?.route === "/w/smoke/files/src/main.rs?line=2" && links.results[1].error === "not-found" && links.results[2].route === "/w/smoke/files/notes.md?view=text", JSON.stringify(links));

  const activity = notifications.filter((n) => n.method === "activity");
  console.log(`runner activity notifications: ${activity.length}`);
  for (const a of activity) console.log(`  ${JSON.stringify(a.params)}`);
} catch (e) {
  check("run", false, e.message);
} finally {
  child.stdin.end();
  child.kill();
  rmSync(lab, { recursive: true, force: true });
}
if (stderr.trim()) console.log(`runner stderr:\n${stderr.trim()}`);
process.exit(failed ? 1 : 0);
