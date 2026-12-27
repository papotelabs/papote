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
// and cargo are run by the paths found in PATH's absolute folders (PATHEXT on Windows), so what
// runs is known. The lab, the checks and the runner session are those of
// @papote/plugin-common/runner-smoke.

import { spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { compile, createChecker, createLab, defaultRunnerPath, findProgram, startConfig, startSession } from "@papote/plugin-common/runner-smoke";

const here = fileURLToPath(new URL("..", import.meta.url));
const runner = defaultRunnerPath();
const gitPath = findProgram("git");
const cargoPath = findProgram("cargo");
if (!gitPath || !cargoPath) {
  console.error(`${gitPath ? "cargo" : "git"}: not found on PATH`);
  process.exit(1);
}
/** The value the runner puts in place of `secret:git/token`: not a token of anything. */
const TOKEN = "smoke-token-not-real";

const checker = createChecker();
const { check } = checker;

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
const lab = createLab("papote-git-pr-smoke-");
const p = lab.p;
const gitIn = (cwd, ...args) => {
  const r = spawnSync(gitPath, ["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "init.defaultBranch=main", ...args], { cwd, encoding: "utf8" });
  if (r.status !== 0) throw new Error(`git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout.trim();
};
const git = (...args) => gitIn(p("ws"), ...args);
const remote = p("remote.git").replaceAll("\\", "/");
gitIn(lab.dir, "init", "-q", "--bare", "remote.git");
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
  lab.remove();
  process.exit(1);
}

if (!compile({ runner, component, lab, plugin: "git", check })) {
  lab.remove();
  process.exit(1);
}

const settings = { branchesListed: 200, commitsListed: 50, whitespace: "all", maxDiffKB: 512, maxAgentDiffKB: 64, maxStatusFiles: 5000, maxBlameKB: 1024, diffContext: 3, timeoutReadS: 15 };
/** Whether the person has set the Git token; the runner asks each time it resolves the reference. */
let tokenSet = true;
let secretReads = 0;
const answerRunner = (method, params) => {
  if (method !== "secret.read" || params?.id !== "token") return undefined;
  secretReads++;
  if (tokenSet) return { result: { value: TOKEN } };
  return { error: { code: -32000, message: 'the secret "token" has no value: the person has not set it' } };
};
const config = startConfig(lab, "git", component, {
  // The local server in place of `https://api.github.com`, and the declared secret.
  network: [{ scheme: "http", host: "127.0.0.1", port }],
  programs: [{ name: "git", path: gitPath }],
  secrets: ["token"],
  // git's proxy (HTTPS_PROXY in its runs): the local server, which cuts every CONNECT.
  proxy: { address: `127.0.0.1:${port}`, credential: "smoke-proxy-credential" },
});
const session = startSession({ runner, config, settings, timeoutMs: 60000, onRequest: answerRunner });
const { request } = session;
const pull = async (args) => {
  const { text, isError } = await session.callTool("create_pull_request", args, { "papote/conversation": { id: "c_smoke", title: "Smoke" } });
  return isError ? { error: text } : { value: JSON.parse(text) };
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
  const init = await session.initialize();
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

await session.stop();
server.close();
lab.remove();
if (checker.failed) {
  console.error(`\n${checker.failed} failed; runner stderr:\n${session.stderr}`);
  process.exit(1);
}
console.log("all ok");
