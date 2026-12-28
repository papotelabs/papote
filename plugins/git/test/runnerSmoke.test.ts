// The helper the plugins' manual smoke scripts share (@papote/plugin-common/runner-smoke), against
// a stand-in runner (test/fixtures/fake-runner.mjs) that a node process plays.

import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  compile,
  createChecker,
  createLab,
  defaultRunnerPath,
  findProgram,
  startConfig,
  startSession,
  type Lab,
  type RunnerCommand,
  type Session,
  type SessionOptions,
} from "@papote/plugin-common/runner-smoke";

// A stand-in for cargo's answer: the real one runs `cargo metadata`, and a rustup shim without
// the pinned toolchain downloads it first.
const cargoTargetDir = vi.hoisted(() => vi.fn<(repoDir: string) => string>());
vi.mock("../../../tools/cargo-target-dir.mjs", () => ({ cargoTargetDir }));

const repoRoot = fileURLToPath(new URL("../../..", import.meta.url));
const fixture = fileURLToPath(new URL("./fixtures/fake-runner.mjs", import.meta.url));
const fakeRunner = (...args: string[]): RunnerCommand => [process.execPath, fixture, ...args];
const settings = { folder: ".papote/wiki" };

const labs: Lab[] = [];
const sessions: Session[] = [];
const folders: string[] = [];

afterEach(async () => {
  vi.restoreAllMocks();
  vi.unstubAllEnvs();
  await Promise.all(sessions.splice(0).map((session) => session.stop(2000)));
  for (const lab of labs.splice(0)) lab.remove();
  for (const folder of folders.splice(0)) rmSync(folder, { recursive: true, force: true });
});

function newLab(extra: string[] = []): Lab {
  const lab = createLab("papote-smoke-helper-test-", extra);
  labs.push(lab);
  return lab;
}

function newSession(options: Partial<SessionOptions> = {}): Session {
  const config = startConfig(newLab(), "demo", "demo.wasm");
  const session = startSession({ runner: fakeRunner(), config, settings, timeoutMs: 20000, ...options });
  sessions.push(session);
  return session;
}

describe("createChecker", () => {
  it("prints ok and FAIL lines and counts the failures", () => {
    const lines: string[] = [];
    vi.spyOn(console, "log").mockImplementation((line: string) => void lines.push(line));
    const checker = createChecker();
    checker.check("fine", true, "unused");
    expect(checker.failed).toBe(0);
    checker.check("broken", false, "it broke");
    checker.check("also broken", false, "again");
    expect(lines).toEqual(["ok   fine", "FAIL broken: it broke", "FAIL also broken: again"]);
    expect(checker.failed).toBe(2);
  });
});

describe("createLab", () => {
  it("makes the standard folders and the extra ones, and removes them all", () => {
    const lab = createLab("papote-smoke-helper-test-", ["ws/src"]);
    for (const folder of ["ws", "ws/src", "app/data", "app/cache", "app/compiled"]) expect(existsSync(lab.p(folder))).toBe(true);
    expect(lab.p("ws", "a.txt")).toBe(join(lab.dir, "ws", "a.txt"));
    expect(basename(lab.dir).startsWith("papote-smoke-helper-test-")).toBe(true);
    lab.remove();
    expect(existsSync(lab.dir)).toBe(false);
  });
});

describe("findProgram", () => {
  it("finds a program in PATH's folders and none that is absent", () => {
    const folder = mkdtempSync(join(tmpdir(), "papote-smoke-which-"));
    folders.push(folder);
    const name = process.platform === "win32" ? "smoke-tool.exe" : "smoke-tool";
    writeFileSync(join(folder, name), "", { mode: 0o755 });
    vi.stubEnv("PATH", folder);
    expect(findProgram("smoke-tool")?.toLowerCase()).toBe(join(folder, name).toLowerCase());
    expect(findProgram("smoke-no-such-tool")).toBeUndefined();
  });
});

describe("defaultRunnerPath", () => {
  it("is the runner in cargo's debug folder", () => {
    const target = join(tmpdir(), "papote-smoke-target");
    cargoTargetDir.mockReturnValue(target);
    const exe = process.platform === "win32" ? "papote-plugin-runner.exe" : "papote-plugin-runner";
    expect(defaultRunnerPath()).toBe(join(target, "debug", exe));
    expect(cargoTargetDir).toHaveBeenCalledWith(repoRoot);
  });
});

describe("startConfig", () => {
  it("has the shared defaults", () => {
    const lab = newLab();
    const config = startConfig(lab, "demo", "demo.wasm");
    expect(config).toEqual({
      plugin: "demo",
      workspace: "smoke",
      component: "demo.wasm",
      compiledRoot: lab.p("app/compiled"),
      compiledCache: lab.p("app/compiled", "demo"),
      appData: lab.p("app"),
      ownData: lab.p("app/data"),
      ownCache: lab.p("app/cache"),
      preopens: [
        { host: lab.p("ws"), guest: "/workspace", access: "readWrite" },
        { host: lab.p("app/data"), guest: "/data", access: "readWrite" },
      ],
      network: [],
      programs: [],
      secrets: [],
      limits: { memoryBytes: 256 * 1024 * 1024, toolCallMs: 120000, handlerCallMs: 15000 },
    });
  });

  it("takes the grant, network, programs, secrets, handler limit and proxy given", () => {
    const lab = newLab();
    const proxy = { address: "127.0.0.1:1", credential: "c" };
    const config = startConfig(lab, "demo", "demo.wasm", {
      grant: { folder: "ws/.papote", guest: "/workspace/.papote" },
      network: [{ scheme: "http", host: "127.0.0.1", port: 1 }],
      programs: [{ name: "git", path: "/bin/git" }],
      secrets: ["token"],
      handlerCallMs: 5,
      proxy,
    });
    expect(config).toMatchObject({
      preopens: [{ host: lab.p("ws/.papote"), guest: "/workspace/.papote" }, { guest: "/data" }],
      network: [{ scheme: "http", host: "127.0.0.1", port: 1 }],
      programs: [{ name: "git", path: "/bin/git" }],
      secrets: ["token"],
      limits: { handlerCallMs: 5 },
      proxy,
    });
  });
});

describe("compile", () => {
  it("records a passing compile", () => {
    const check = vi.fn();
    expect(compile({ runner: fakeRunner(), component: "ok", lab: newLab(), plugin: "demo", check })).toBe(true);
    expect(check).toHaveBeenCalledWith("compile", true, undefined);
  });

  it("records a failing compile with the runner's stderr", () => {
    const check = vi.fn();
    expect(compile({ runner: fakeRunner(), component: "fail", lab: newLab(), plugin: "demo", check })).toBe(false);
    expect(check).toHaveBeenCalledWith("compile", false, "cannot compile\n");
  });

  it("gives the error when the runner cannot start", () => {
    const check = vi.fn();
    expect(compile({ runner: join(tmpdir(), "papote-no-such-runner"), component: "ok", lab: newLab(), plugin: "demo", check })).toBe(false);
    expect(check).toHaveBeenCalledWith("compile", false, expect.stringContaining("ENOENT"));
  });
});

describe("startSession", () => {
  it("writes the configuration first and initializes with the settings", async () => {
    const config = startConfig(newLab(), "demo", "demo.wasm");
    const session = newSession({ config });
    const init = await session.initialize();
    expect(init.result).toEqual({ serverInfo: { name: "fake" }, meta: { "papote/settings": settings } });
    expect((await session.request("echo-config", {})).result).toEqual(config);
  });

  it("answers the runner's settings.get and counts it", async () => {
    const session = newSession();
    const asked = await session.request("ask-settings", {});
    expect(asked.result).toEqual({ result: settings });
    expect(session.settingsAsked).toBe(1);
  });

  it("hands the runner's other requests to the hook", async () => {
    const seen: string[] = [];
    const session = newSession({
      onRequest: (method) => {
        seen.push(method);
        return method === "core.value" ? { result: { value: 7 } } : { error: { code: -32000, message: "refused" } };
      },
    });
    expect((await session.request("ask-core", { method: "core.value" })).result).toEqual({ result: { value: 7 } });
    expect((await session.request("ask-core", { method: "core.other" })).result).toEqual({ error: { code: -32000, message: "refused" } });
    expect(seen).toEqual(["core.value", "core.other"]);
  });

  it("answers -32601 to a request nobody handles", async () => {
    const withoutHook = newSession();
    const unhandled = newSession({ onRequest: () => undefined });
    for (const session of [withoutHook, unhandled]) {
      const answer = await session.request("ask-core", { method: "core.nothing" });
      expect(answer.result).toEqual({ error: { code: -32601, message: "the smoke's core has no core.nothing" } });
    }
  });

  it("collects notifications and skips answers to other requests", async () => {
    const session = newSession();
    expect((await session.request("notify", {})).result).toEqual({});
    expect(session.notifications).toEqual([{ jsonrpc: "2.0", method: "fake/note", params: { n: 1 } }]);
  });

  it("sends notifications the runner can read", async () => {
    const session = newSession();
    session.notify("papote/settings.changed", {});
    expect((await session.request("echo-config", {})).result).toBeDefined();
  });

  it("gives up on a silent runner after its timeout, naming the method and the stderr", async () => {
    // Only the silent request has the short limit: starting the runner takes longer on a loaded machine.
    const session = newSession();
    await session.request("write-stderr", {});
    // stderr is another pipe than the answers': its text may come after the answer.
    await vi.waitFor(() => expect(session.stderr).toContain("fake runner says hello"));
    await expect(session.request("silent", {}, 300)).rejects.toThrow(/^no answer to silent; stderr:\nfake runner says hello/);
  });

  it("rejects when the runner ends before answering", async () => {
    const session = newSession();
    await expect(session.request("exit", {})).rejects.toThrow("no answer to exit; stderr:");
  });

  it("reads a tool's text and error flag", async () => {
    const session = newSession();
    expect(await session.callTool("text", {})).toEqual({ text: "hello", isError: false });
    expect(await session.callTool("error", {})).toEqual({ text: "no luck", isError: true });
    expect(await session.callTool("empty", {})).toEqual({ text: "", isError: false });
  });

  it("passes the call's _meta only when given", async () => {
    const session = newSession();
    expect((await session.callTool("meta", {})).text).toBe("null");
    expect((await session.callTool("meta", {}, { "papote/conversation": { id: "c" } })).text).toBe('{"papote/conversation":{"id":"c"}}');
  });

  it("stop ends stdin and waits for the runner to exit, with its stderr whole", async () => {
    const session = newSession();
    await session.request("write-stderr", {});
    await session.stop();
    expect(session.stderr).toContain("fake runner says hello");
    await session.stop();
  });

  it("stop kills a runner that outlives its stdin once the grace is over", async () => {
    const session = newSession({ runner: fakeRunner("stubborn") });
    await session.initialize();
    await expect(session.stop(200)).resolves.toBeUndefined();
  });
});
