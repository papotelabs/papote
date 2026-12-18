import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  BUILD_FAILED_VAR, REQUEST_VAR, loopPaths, runDevLoop,
  type Proc, type ProcSpec, type Role,
} from "../../scripts/papote-app-dev.mjs";

/** What a stub process does when started: write files, print, then exit with a code. */
type Act = (spec: ProcSpec) => number | "hang";

let repo = "";
let target = "";
let appExe = "";
let started: ProcSpec[] = [];
let said: string[] = [];
let devUrlUp = false;

beforeEach(() => {
  repo = mkdtempSync(join(tmpdir(), "papote-devloop-"));
  target = join(repo, "papote-target");
  appExe = join(target, "debug", "papote-app.exe");
  started = [];
  said = [];
  devUrlUp = false;
});
afterEach(() => { rmSync(repo, { recursive: true, force: true }); });

/** Starts the loop with a script of acts per role, taken in order. */
function loop(script: Partial<Record<Role, Act[]>>) {
  const queues = new Map(Object.entries(script).map(([role, acts]) => [role, [...acts]]));
  return runDevLoop({
    repoDir: repo,
    targetDir: target,
    appExe,
    devUrl: "http://127.0.0.1:1420",
    env: { KEEP: "1", [BUILD_FAILED_VAR]: "C:\\stale.log" },
    say: (line, tag = "dev-loop") => { said.push(`[${tag}] ${line}`); },
    waitForUrl: (_url, up) => Promise.resolve(up === devUrlUp),
    start: (spec): Proc => {
      started.push(spec);
      const act = queues.get(spec.role)?.shift();
      if (!act) throw new Error(`unexpected ${spec.role}`);
      let finish: (code: number) => void = () => {};
      const exited = new Promise<number>((resolve) => { finish = resolve; });
      // Exit after the loop has awaited, as a real process would.
      queueMicrotask(() => {
        const code = act(spec);
        if (code !== "hang") finish(code);
      });
      return { exited, stop: () => { finish(1); } };
    },
  });
}

const request = () => loopPaths(target).request;
const askRestart: Act = () => { writeFileSync(request(), "1"); return 0; };
const close: Act = () => 0;
const ok: Act = (spec) => { spec.onOutput?.(`${spec.role} ok\n`); return 0; };
const failBuild: Act = (spec) => { spec.onOutput?.("error[E0308]: mismatched types\n  --> src/x.rs:1:1"); return 101; };
const viteUp: Act = () => { devUrlUp = true; return "hang"; };

describe("papote-app-dev loop", () => {
  it("deletes a stale request, and ends with tauri's code when Papote closes without one", async () => {
    mkdirSync(loopPaths(target).dir, { recursive: true });
    writeFileSync(request(), "stale");
    const l = loop({ tauri: [() => 7] });
    expect(await l.done).toBe(7);
    expect(started.map((s) => s.role)).toEqual(["tauri"]);
    const tauri = started[0];
    expect(tauri?.args.slice(-2)).toEqual(["dev", "--no-watch"]);
    expect(tauri?.cwd).toBe(join(repo, "crates", "papote-app"));
    expect(tauri?.env[REQUEST_VAR]).toBe(request());
    expect(tauri?.env.KEEP).toBe("1");
    expect(tauri?.env[BUILD_FAILED_VAR]).toBeUndefined();
    expect(said.at(-1)).toBe("[dev-loop] Papote closed (exit code 7).");
  });

  it("rebuilds and relaunches tauri dev on a request", async () => {
    const l = loop({ tauri: [askRestart, close], install: [ok], plugins: [ok], rtk: [ok], cargo: [ok] });
    expect(await l.done).toBe(0);
    expect(started.map((s) => s.role)).toEqual(["tauri", "install", "plugins", "cargo", "rtk", "tauri"]);
    expect(started[1]?.args).toEqual(["install", "--frozen-lockfile", "--prefer-offline"]);
    expect(started[2]?.args).toEqual(["build:plugins"]);
    expect(started[3]?.args).toEqual(["build", "-p", "papote-server", "-p", "papote-plugin-runner", "-p", "papote-app"]);
    expect(existsSync(request())).toBe(false);
    expect(said).toContain("[build] cargo ok");
    expect(started[5]?.env[BUILD_FAILED_VAR]).toBeUndefined();
    expect(l.live()).toBe(0);
  });

  it("runs the last binaries that built when the rebuild fails, then tauri dev once it builds again", async () => {
    mkdirSync(join(target, "debug"), { recursive: true });
    writeFileSync(appExe, "");
    const l = loop({
      tauri: [askRestart, close],
      install: [ok, ok], plugins: [ok, ok],
      rtk: [ok], cargo: [failBuild, ok],
      vite: [viteUp],
      app: [askRestart],
    });
    expect(await l.done).toBe(0);
    expect(started.map((s) => s.role)).toEqual(["tauri", "install", "plugins", "cargo", "vite", "app", "install", "plugins", "cargo", "rtk", "tauri"]);
    const { failedLog } = loopPaths(target);
    const app = started[5];
    expect(app?.command).toBe(appExe);
    expect(app?.env[BUILD_FAILED_VAR]).toBe(failedLog);
    expect(app?.env[REQUEST_VAR]).toBe(request());
    expect(started[4]?.env[BUILD_FAILED_VAR]).toBe(failedLog);
    // The build's output was shown and kept; the log is gone once a build succeeds.
    expect(said).toContain("[build] error[E0308]: mismatched types");
    expect(said).toContain("[build]   --> src/x.rs:1:1");
    expect(existsSync(failedLog)).toBe(false);
    expect(started[10]?.env[BUILD_FAILED_VAR]).toBeUndefined();
    expect(l.live()).toBe(0);
  });

  it("keeps the failed build's output in its log while the fallback runs", async () => {
    mkdirSync(join(target, "debug"), { recursive: true });
    writeFileSync(appExe, "");
    let log = "";
    const l = loop({
      tauri: [askRestart],
      install: [ok], plugins: [ok],
      cargo: [failBuild],
      vite: [viteUp],
      app: [() => { log = readFileSync(loopPaths(target).failedLog, "utf8"); return 0; }],
    });
    expect(await l.done).toBe(0);
    expect(log).toContain("error[E0308]: mismatched types");
    expect(log).toMatch(/cargo build .* failed \(exit code 101\)/);
  });

  it("does not run the old app beside a server that was rebuilt without it", async () => {
    const debug = join(target, "debug");
    mkdirSync(debug, { recursive: true });
    // The loop names the binaries as cargo does on this system: `.exe` only on Windows.
    const server = join(debug, `papote-server${process.platform === "win32" ? ".exe" : ""}`);
    writeFileSync(appExe, "");
    writeFileSync(server, "");
    // The restart request marks the old set as consistent; the failed build then wrote a newer server.
    const later = new Date(Date.now() + 60_000);
    utimesSync(server, later, later);
    const l = loop({ tauri: [askRestart], install: [ok], plugins: [ok], cargo: [failBuild] });
    expect(await l.done).toBe(1);
    expect(started.map((s) => s.role)).toEqual(["tauri", "install", "plugins", "cargo"]);
    expect(said.some((line) => line.includes("not one set") && line.includes(server))).toBe(true);
  });

  it("reuses a dev server that still answers instead of starting another", async () => {
    mkdirSync(join(target, "debug"), { recursive: true });
    writeFileSync(appExe, "");
    const l = loop({ tauri: [askRestart], install: [ok], plugins: [ok], cargo: [failBuild], app: [() => 0] });
    devUrlUp = true;
    expect(await l.done).toBe(0);
    expect(started.map((s) => s.role)).toEqual(["tauri", "install", "plugins", "cargo", "app"]);
    expect(said.some((line) => line.includes("reusing that dev server"))).toBe(true);
  });

  it("ends when no app ever built and the rebuild fails", async () => {
    const l = loop({ tauri: [askRestart], install: [ok], plugins: [ok], cargo: [failBuild] });
    expect(await l.done).toBe(1);
    expect(started.map((s) => s.role)).toEqual(["tauri", "install", "plugins", "cargo"]);
  });

  it("stops before building when the install fails", async () => {
    const l = loop({ tauri: [askRestart], install: [failBuild] });
    expect(await l.done).toBe(1);
    expect(started.map((s) => s.role)).toEqual(["tauri", "install"]);
  });

  it("stops its children when stopped", async () => {
    const l = loop({ tauri: [() => "hang"] });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(l.live()).toBe(1);
    l.stop();
    expect(await l.done).toBe(1);
    expect(l.live()).toBe(0);
  });
});
