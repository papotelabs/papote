// Runs git.create_pull_request end to end in Papote's real runner: the component's requests go
// through `wasi:http` (the SDK's `Get::send` and `Post::send`), the runner checks the host against
// the grant and puts the Git token in place of its reference, and a local server stands in for
// GitHub's API and keeps what it was sent. Nothing reaches github.com and no real token is used:
// that server is git's proxy too, and cuts every connection git tries.
//
// The component is built here with the feature `smoke-api`, which fixes at compile time the
// API's address to the local server's (backend/src/github.rs) and the folder `git ls-remote`
// asks in place of github.com to a bare repository of the lab's (backend/src/pull_request.rs);
// it is never the one `pnpm build` makes. Build the runner first (`cargo build -p papote-plugin-runner` at the repository's root).
//
//   node scripts/pr-smoke.mjs
//
// The runner is the one in Cargo's target folder, never a path from the command line, and git
// and cargo are run by the paths `where`/`which` finds, so what runs is known.

import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { cargoTargetDir } from "../../../tools/cargo-target-dir.mjs";

const here = fileURLToPath(new URL("..", import.meta.url));
const exe = process.platform === "win32" ? ".exe" : "";
const runner = join(cargoTargetDir(join(here, "..", "..")), "debug", `papote-plugin-runner${exe}`);
const which = (name) => spawnSync(process.platform === "win32" ? "where" : "which", [name], { encoding: "utf8" }).stdout.split(/\r?\n/)[0]?.trim();
// `where git` finds nothing in an environment without PATHEXT; the full name is found.
const found = (name) => which(name) || (process.platform === "win32" ? which(`${name}.exe`) : "");
const gitPath = found("git");
const cargoPath = found("cargo");
if (!gitPath || !cargoPath) {
  console.error(`${gitPath ? "cargo" : "git"}: not found on PATH`);
  process.exit(1);
}
/** The value the runner puts in place of `secret:git/token`: not a token of anything. */
const TOKEN = "smoke-token-not-real";

let failed = 0;
const check = (name, ok, detail) => {
  const suffix = ok ? "" : `: ${detail}`;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${suffix}`);
  if (!ok) failed++;
};

// GitHub's API, as the test scripts it: each request is kept and answered by the next answer;
// an answer with `breakOff` closes the connection once the request is read, with no answer.
/** @type {{ method: string, url: string, headers: Record<string, string | string[] | undefined>, body: Buffer }[]} */
const requests = [];
/** @type {{ status: number, json: unknown, headers?: Record<string, string>, breakOff?: boolean }[]} */
const answers = [];
const server = createServer((req, res) => {
  const chunks = [];
  req.on("data", (chunk) => chunks.push(chunk));
  req.on("end", () => {
    requests.push({ method: req.method ?? "", url: req.url ?? "", headers: req.headers, body: Buffer.concat(chunks) });
    const answer = answers.shift() ?? { status: 500, json: { message: "no answer scripted" } };
    if (answer.breakOff) {
      req.socket.destroy();
      return;
    }
    res.writeHead(answer.status, { "content-type": "application/json", ...answer.headers });
    res.end(JSON.stringify(answer.json));
  });
});
// The same server is git's proxy: it has no CONNECT handler, so a git run that would reach
// github.com (a push) is cut there and never leaves the machine.
await new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(undefined)));
const address = server.address();
const port = typeof address === "object" && address ? address.port : 0;
const api = `http://127.0.0.1:${port}`;

// The workspace: a branch `fix` one commit ahead of `main`, its upstream on github.com, and a
// bare folder that stands in for github.com when the tool asks the remote (`git ls-remote`),
// holding `fix` at the same commit, so nothing is pushed.
const lab = mkdtempSync(join(tmpdir(), "papote-git-pr-smoke-"));
const p = (...s) => join(lab, ...s);
for (const d of ["ws", "app/data", "app/cache", "app/compiled"]) mkdirSync(p(d), { recursive: true });
const gitIn = (cwd, ...args) => {
  const r = spawnSync(gitPath, ["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "init.defaultBranch=main", ...args], { cwd, encoding: "utf8" });
  if (r.status !== 0) throw new Error(`git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout.trim();
};
const git = (...args) => gitIn(p("ws"), ...args);
const remote = p("remote.git").replaceAll("\\", "/");
gitIn(lab, "init", "-q", "--bare", "remote.git");
git("init", "-q");
git("config", "core.autocrlf", "false");
writeFileSync(p("ws/a.txt"), "one\n");
git("add", "a.txt");
git("commit", "-q", "-m", "First");
git("switch", "-q", "-c", "fix");
writeFileSync(p("ws/a.txt"), "fixed\n");
git("commit", "-q", "-am", "Fix");
const fixSha = git("rev-parse", "fix");
git("push", "-q", remote, "main:main", "fix:fix");
git("remote", "add", "origin", "https://github.com/ada/x.git");
git("update-ref", "refs/remotes/origin/fix", "refs/heads/fix");
git("config", "branch.fix.remote", "origin");
git("config", "branch.fix.merge", "refs/heads/fix");

// The component, with the API's address and the remote's stand-in compiled in.
const cargo = spawnSync(
  cargoPath,
  ["build", "--target", "wasm32-wasip2", "--features", "smoke-api", "--message-format=json-render-diagnostics", "--manifest-path", join(here, "backend", "Cargo.toml")],
  { stdio: ["ignore", "pipe", "inherit"], encoding: "utf8", maxBuffer: 1024 * 1024 * 1024, env: { ...process.env, PAPOTE_GIT_SMOKE_API: api, PAPOTE_GIT_SMOKE_REMOTE: remote } },
);
let component;
for (const line of (cargo.stdout ?? "").split("\n")) {
  if (!line.startsWith("{")) continue;
  try {
    const message = JSON.parse(line);
    if (message.reason === "compiler-artifact") component = (message.filenames ?? []).find((f) => basename(f) === "papote_plugin_git.wasm") ?? component;
  } catch {
    // Not a message of cargo's.
  }
}
check("build with the local API's address", cargo.status === 0 && component !== undefined, cargo.error?.message ?? `exit ${cargo.status}`);
if (!component) {
  rmSync(lab, { recursive: true, force: true });
  process.exit(1);
}

const compiled = spawnSync(runner, ["--compile", component, p("app/compiled/git")], { encoding: "utf8" });
check("compile", compiled.status === 0, compiled.stderr || compiled.error?.message);
if (compiled.status !== 0) {
  rmSync(lab, { recursive: true, force: true });
  process.exit(1);
}

const config = {
  plugin: "git",
  workspace: "smoke",
  component,
  compiledRoot: p("app/compiled"),
  compiledCache: p("app/compiled/git"),
  appData: p("app"),
  ownData: p("app/data"),
  ownCache: p("app/cache"),
  preopens: [
    { host: p("ws"), guest: "/workspace", access: "readWrite" },
    { host: p("app/data"), guest: "/data", access: "readWrite" },
  ],
  // The local server in place of `https://api.github.com`, and the declared secret.
  network: [{ scheme: "http", host: "127.0.0.1", port }],
  programs: [{ name: "git", path: gitPath }],
  secrets: ["token"],
  limits: { memoryBytes: 256 * 1024 * 1024, toolCallMs: 120000, handlerCallMs: 15000 },
  // git's proxy (HTTPS_PROXY in its runs): the local server, which cuts every CONNECT.
  proxy: { address: `127.0.0.1:${port}`, credential: "smoke-proxy-credential" },
};

const child = spawn(runner, [], { stdio: ["pipe", "pipe", "pipe"] });
let stderr = "";
child.stderr.on("data", (d) => (stderr += d));
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
child.stdin.write(`${JSON.stringify(config)}\n`);

const settings = { branchesListed: 200, commitsListed: 50, whitespace: "all", maxDiffKB: 512, maxAgentDiffKB: 64, maxStatusFiles: 5000, maxBlameKB: 1024, diffContext: 3, timeoutReadS: 15 };
/** Whether the person has set the Git token; the runner asks each time it resolves the reference. */
let tokenSet = true;
let secretReads = 0;
let id = 0;
/** The runner's next line, or null after 60 s; the timer is cleared either way. */
async function nextLine() {
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let timer;
  try {
    return await Promise.race([lines.next(), new Promise((r) => (timer = setTimeout(() => r(null), 60000)))]);
  } finally {
    clearTimeout(timer);
  }
}
async function request(method, params) {
  const mine = ++id;
  child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: mine, method, params })}\n`);
  for (;;) {
    const next = await nextLine();
    if (!next || next.done) throw new Error(`no answer to ${method}; stderr:\n${stderr}`);
    const msg = JSON.parse(next.value);
    if (msg.method !== undefined) {
      // The runner's own requests to the core, and its notifications.
      if (msg.id === undefined) continue;
      const reply = (body) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: msg.id, ...body })}\n`);
      if (msg.method === "settings.get") reply({ result: settings });
      else if (msg.method === "secret.read" && msg.params?.id === "token") {
        secretReads++;
        if (tokenSet) reply({ result: { value: TOKEN } });
        else reply({ error: { code: -32000, message: 'the secret "token" has no value: the person has not set it' } });
      } else reply({ error: { code: -32601, message: `the smoke's core has no ${msg.method}` } });
      continue;
    }
    if (msg.id !== mine) continue;
    return msg;
  }
}
const pull = async (args) => {
  const r = (await request("tools/call", { name: "create_pull_request", arguments: args, _meta: { "papote/conversation": { id: "c_smoke", title: "Smoke" } } })).result;
  const text = r?.content?.[0]?.text ?? "";
  return r?.isError ? { error: text } : { value: JSON.parse(text) };
};
const opened = (number, sha = fixSha) => ({
  status: 201,
  json: { number, html_url: `https://github.com/ada/x/pull/${number}`, draft: false, base: { ref: "main" }, head: { ref: "fix", sha } },
});
/** Whether `text` holds exactly the address `expected`, parsed, as its last word. */
const namesPage = (text, expected) => {
  const word = text?.trim().split(/\s+/).at(-1);
  if (!word) return false;
  try {
    const page = new URL(word);
    const want = new URL(expected);
    return page.protocol === want.protocol && page.host === want.host && page.pathname === want.pathname && page.search === "" && page.hash === "";
  } catch {
    return false;
  }
};
const json = (buffer) => {
  try {
    return JSON.parse(buffer.toString("utf8"));
  } catch {
    return undefined;
  }
};

try {
  const init = await request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke", version: "0" }, _meta: { "papote/settings": settings } });
  check("initialize", init.result?.serverInfo?.name === "git", JSON.stringify(init));
  const list = await request("tools/list", {});
  check("tools/list has create_pull_request", list.result?.tools?.some((t) => t.name === "create_pull_request"), JSON.stringify(list));

  // The default branch is read with a GET, the remote asked for `fix`, the pull request opened
  // with a POST.
  answers.push({ status: 200, json: { default_branch: "main" } }, opened(12));
  const made = await pull({ title: "Fix the build", body: "Why." });
  check(
    "the tool answers the pull request",
    isDeepStrictEqual(made.value, {
      ok: true,
      number: 12,
      url: "https://github.com/ada/x/pull/12",
      repository: "ada/x",
      base: "main",
      head: "fix",
      draft: false,
      commit: fixSha,
      pushed: false,
      remote: "origin",
    }),
    JSON.stringify(made),
  );
  const [read, post] = requests;
  check("GET /repos/ada/x", read?.method === "GET" && read.url === "/repos/ada/x" && read.body.length === 0, JSON.stringify(read));
  check("POST /repos/ada/x/pulls", post?.method === "POST" && post.url === "/repos/ada/x/pulls", JSON.stringify(post));
  check(
    "the POST's body is the JSON sent, whole",
    isDeepStrictEqual(json(post?.body ?? Buffer.alloc(0)), { title: "Fix the build", head: "fix", base: "main", draft: false, body: "Why.\n\nPapote-Conversation: c_smoke" }),
    post?.body.toString("utf8"),
  );
  check(
    "content-type and content-length",
    post?.headers["content-type"] === "application/json" && post.headers["content-length"] === String(post.body.length),
    JSON.stringify(post?.headers),
  );
  for (const sent of [read, post]) {
    const h = sent?.headers ?? {};
    check(
      `${sent?.method}: GitHub's headers, the token put in by the runner`,
      h.authorization === `Bearer ${TOKEN}` && h.accept === "application/vnd.github+json" && h["x-github-api-version"] === "2022-11-28" && h["user-agent"] === "papote-git",
      JSON.stringify(h),
    );
  }
  check("the runner read the secret once per request", secretReads === 2, String(secretReads));

  // GitHub's head at another commit than the local one: opened, with the mismatch said.
  answers.push(opened(14, "0".repeat(40)));
  const other = await pull({ title: "Fix", base: "main" });
  check(
    "a head at another commit is a success with a warning",
    other.value?.ok === true && other.value.headCommit === "0".repeat(40) && other.value.warning?.includes(fixSha),
    JSON.stringify(other),
  );

  // A body larger than one write of the request's stream (4096 bytes).
  requests.length = 0;
  const long = "A line of the description.\n".repeat(2000);
  answers.push(opened(13));
  const big = await pull({ title: "Long", body: long, base: "main", draft: true });
  const sentBig = json(requests[0]?.body ?? Buffer.alloc(0));
  check("a 54 KB body arrives whole", big.value?.number === 13 && sentBig?.draft === true && sentBig?.body === `${long.trimEnd()}\n\nPapote-Conversation: c_smoke`, `${requests[0]?.body.length} bytes; ${JSON.stringify(big)}`);
  check("its content-length is its length", requests[0]?.headers["content-length"] === String(requests[0]?.body.length) && requests[0].body.length > 50000, JSON.stringify(requests[0]?.headers));

  // One open already: GitHub's 422, then the list that names it, from this head into this base.
  requests.length = 0;
  answers.push(
    { status: 422, json: { message: "Validation Failed", errors: [{ resource: "PullRequest", code: "custom", message: "A pull request already exists for ada:fix." }] } },
    { status: 200, json: [{ number: 7, html_url: "https://github.com/ada/x/pull/7", head: { ref: "fix", label: "ada:fix" }, base: { ref: "main" } }] },
  );
  const again = await pull({ title: "Fix", base: "main" });
  check("exists, with the open pull request's page", again.error?.startsWith("exists:") && namesPage(again.error, "https://github.com/ada/x/pull/7"), JSON.stringify(again));
  check(
    "the list is asked for the head and the base",
    requests[1]?.method === "GET" && requests[1].url === "/repos/ada/x/pulls?head=ada%3Afix&base=main&state=open&per_page=1",
    JSON.stringify(requests[1]?.url),
  );

  answers.push({ status: 401, json: { message: "Bad credentials" } });
  const bad = await pull({ title: "Fix", base: "main" });
  check("401 is credentials", bad.error?.startsWith("credentials:") && bad.error.includes("pull requests: write"), JSON.stringify(bad));

  // A POST is never followed through a redirect: the body and the token go only where named.
  requests.length = 0;
  answers.push({ status: 307, json: { message: "Moved" }, headers: { location: `${api}/repositories/1/pulls` } });
  const moved = await pull({ title: "Fix", base: "main" });
  check("a redirect is the answer, not followed", moved.error?.startsWith("moved:") && requests.length === 1, `${requests.length} requests; ${JSON.stringify(moved)}`);

  // The POST reached the server, whose answer then broke off: it may have been opened.
  requests.length = 0;
  answers.push({ status: 0, json: null, breakOff: true });
  const broke = await pull({ title: "Fix", base: "main" });
  check(
    "an answer that broke off after the POST says the outcome is unknown",
    broke.error?.startsWith("outcome-unknown:") && broke.error.includes("may have been opened") && requests.length === 1 && requests[0].method === "POST",
    `${requests.length} requests; ${JSON.stringify(broke)}`,
  );

  // The remote's `fix` at another commit, though the tracking branch says it is up to date: the
  // tool pushes (here cut by the proxy) and GitHub is not asked to open anything.
  // Only the push carries the token's reference here, so a secret read is the push.
  requests.length = 0;
  const readsBefore = secretReads;
  gitIn(remote, "update-ref", "refs/heads/fix", "refs/heads/main");
  const stale = await pull({ title: "Fix", base: "main" });
  gitIn(remote, "update-ref", "refs/heads/fix", fixSha);
  check(
    "a remote branch at another commit is pushed, not trusted",
    stale.error?.includes("git push failed") && stale.error.includes("Proxy CONNECT") && secretReads === readsBefore + 1 && requests.length === 0,
    `${secretReads - readsBefore} secret reads, ${requests.length} requests; ${JSON.stringify(stale)}`,
  );

  // No token set: the runner refuses the reference, and nothing is sent.
  requests.length = 0;
  tokenSet = false;
  const unset = await pull({ title: "Fix", base: "main" });
  check("no token: refused before anything is sent", unset.error?.startsWith("credentials: the Git token is not set") && requests.length === 0, `${requests.length} requests; ${JSON.stringify(unset)}`);
} catch (error) {
  check("run", false, error.message);
}

child.stdin.end();
await new Promise((r) => child.on("exit", r));
server.close();
rmSync(lab, { recursive: true, force: true });
if (failed) {
  console.error(`\n${failed} failed; runner stderr:\n${stderr}`);
  process.exit(1);
}
console.log("all ok");
