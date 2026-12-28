// Runs the built component (dist/backend/wiki.wasm) in Papote's real runner, as the host starts
// it: compile into a cache (`--compile`), then the start configuration on the first stdin line,
// then JSON-RPC messages, one per line. A lab folder in the temp folder is the workspace; the
// grant `${workspace}/.papote` is pre-opened as `/workspace/.papote`, as the host does. Checks the
// tools, the tab's handlers, `wiki:` links, and the lock (a held one is busy after five seconds,
// which needs the component's clock and sleep). The lab, the checks and the runner session are
// those of @papote/plugin-common/runner-smoke. Run `pnpm build:backend` first, and build the
// runner (`cargo build -p papote-plugin-runner` at the repository's root).
//
//   node scripts/runner-smoke.mjs [path to papote-plugin-runner]

import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { compile, createChecker, createLab, defaultRunnerPath, startConfig, startSession } from "@papote/plugin-common/runner-smoke";

const here = fileURLToPath(new URL("..", import.meta.url));
const runner = process.argv[2] ?? defaultRunnerPath();
const component = join(here, "dist", "backend", "wiki.wasm");

const lab = createLab("papote-wiki-smoke-", ["ws/.papote/wiki/notes"]);
const p = lab.p;
writeFileSync(p("ws/.papote/wiki/notes/draft.md"), "# Draft\n");

const checker = createChecker();
const { check } = checker;
if (!compile({ runner, component, lab, plugin: "wiki", check })) process.exit(1);

const settings = { folder: ".papote/wiki", rewriteLinks: true, maxPageChars: 200000, maxSources: 500, searchMaxResults: 50 };
const config = startConfig(lab, "wiki", component, { grant: { folder: "ws/.papote", guest: "/workspace/.papote" } });
const session = startSession({ runner, config, settings, timeoutMs: 30000 });
const { request, notifications } = session;
const tool = session.callTool;

try {
  const init = await session.initialize();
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
  await session.stop();
  lab.remove();
}
if (checker.failed) {
  console.error(`${checker.failed} check(s) failed; runner stderr:\n${session.stderr}`);
  process.exit(1);
}
console.log("all checks passed");
