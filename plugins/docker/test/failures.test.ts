// How the Docker tab tells failures (plugin authoring guide › Failures and starts go through
// toasts): a toast naming what failed and its target, with Docker's words, told once; never text in
// the layout; and not a job the backend told in the bell (`noticed`), whose toast the shell showed.
// A fake backend stands in for Docker.

import { afterEach, describe, expect, it, vi } from "vitest";
import { targetOf, toastId, toastText } from "../views/failures.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;
const web = { id: "c1", name: "shop-web-1", state: "running", inProject: true };
const BASE: Record<string, Handler> = {
  settings: () => ({ refreshSeconds: 300 }),
  files: () => ({ dockerfiles: [], composeFiles: [], problems: [] }),
  containers: () => ({ state: "available", containers: [web] }),
  upRuns: () => [],
  actions: () => [],
  scanState: () => [],
  connections: () => ({ state: "available", projects: ["shop"], project: "shop", services: [], links: [], notes: [], scan: null }),
};

async function open(handlers: Record<string, Handler>): Promise<void> {
  shell = new FakeShell({ ...BASE, ...handlers });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

/** Presses `key` in the toolbar `label` ("Docker actions": the header; "Connections"). */
async function tool(key: string, label = "Docker actions"): Promise<void> {
  shell.event(shell.one("ui-page-toolbar", { label }), "press", { key });
  await shell.settle();
}

async function goTab(key: string): Promise<void> {
  shell.event(shell.one("ui-tabs"), "select", { key });
  await shell.settle();
}

/** The toasts' texts, and that none is drawn in the layout. */
function told(): string[] {
  expect([...shell.all("ui-callout"), ...shell.all("ui-text", { tone: "danger" })]).toEqual([]);
  return (shell.sent("toast") as { text: string }[]).map((t) => t.text);
}
const toast = (i: number) => shell.sent("toast")[i] as Record<string, unknown>;

// Disposes each test's tab: its poller stops. Left running, a tab following a scan (a read every 2 s)
// redrew into a later test's shell, over that test's tree.
afterEach(async () => {
  if (!shell) return;
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("a job that fails in the background", () => {
  it("is told once, by what it was and Docker's words, and a later read does not tell it again", async () => {
    let up = { file: "docker/compose.sonar.yml", state: "running", startedAt: 100, endedAt: null as number | null, output: "", message: null as string | null };
    await open({ upRuns: () => [up] });
    expect(told()).toEqual([]);
    up = { ...up, state: "failed", endedAt: 101, output: " Container sonar  Error\n", message: "Error: port 9000 is already in use" };
    await tool("refresh");
    await tool("refresh");
    await goTab("connections");
    await goTab("containers");
    expect(told()).toEqual(["Bringing up docker/compose.sonar.yml failed: Error: port 9000 is already in use"]);
    expect(toast(0)).toMatchObject({ id: "docker-up-docker/compose.sonar.yml", tone: "danger", cause: "Error: port 9000 is already in use" });
    // What it printed stays, neutral, under its quiet state.
    expect(shell.text()).toContain("Container sonar  Error");
    expect(shell.text()).not.toContain("port 9000");
  });

  it("tells an action and a scan, and the action's row says what it was", async () => {
    let jobs = false;
    const stop = { kind: "stop", ids: ["c1"], state: "failed", startedAt: 7, endedAt: Date.now() / 1000, message: "Error: container is restarting" };
    const scan = { project: "shop", state: "failed", method: "pid", passes: 0, startedAt: 8, until: 9, notes: [], message: "the helper read no socket table" };
    await open({ actions: () => (jobs ? [stop] : []), scanState: () => (jobs ? [scan] : []) });
    jobs = true;
    await tool("refresh");
    expect(told()).toEqual(["Stopping shop-web-1 failed: Error: container is restarting", "Scanning the connections of shop failed: the helper read no socket table"]);
    expect(shell.text()).toContain("failed Stopping shop-web-1");
  });

  it("is not told again when the backend told it in the bell, whose toast the person saw", async () => {
    const running = { file: "compose.yaml", state: "running", startedAt: 5, endedAt: null as number | null, output: "", message: null as string | null };
    let up: typeof running & { noticed?: boolean } = running;
    const start = { kind: "start", ids: ["c1"], state: "running", startedAt: 6, endedAt: null as number | null, message: null as string | null };
    let action: typeof start & { noticed?: boolean } = start;
    await open({ upRuns: () => [up], actions: () => [action] });
    up = { ...running, state: "failed", endedAt: 6, message: "Error: no space left", noticed: true };
    action = { ...start, state: "failed", endedAt: Date.now() / 1000, message: "Error: no such container", noticed: true };
    await tool("refresh");
    expect(told()).toEqual([]);
    // Its row still says it failed.
    expect(shell.text()).toContain("failed Starting shop-web-1");
  });

  it("is not told when it had failed before the tab's first read, and a long cause is clipped", async () => {
    const message = "docker is not among the programs granted to the Docker plugin: if it was blocked, press Unblock under What it may touch in Docker's settings (Settings › Plugins › Docker), then try again.";
    const old = { file: "compose.yaml", state: "failed", startedAt: 1, endedAt: 2, output: "", message: "told by the bell" };
    let ups = [old];
    await open({ upRuns: () => ups });
    ups = [old, { ...old, file: "docker/compose.sonar.yml", message }];
    await tool("refresh");
    expect(told()).toHaveLength(1);
    expect(toast(0).cause).toBe(message);
    expect(told()[0]).toMatch(/^Bringing up docker\/compose\.sonar\.yml failed: docker is not among .* \(Settings ›…$/);
  });
});

describe("an action answered failed at once", () => {
  it("is told by the tab, once, for the backend tells it in no bell entry", async () => {
    const failed = { kind: "start", ids: ["c1"], state: "failed", startedAt: 9, endedAt: 9, message: "docker could not be started: access denied" };
    let jobs: unknown[] = [];
    await open({
      containers: () => ({ state: "available", containers: [{ ...web, state: "exited" }] }),
      start: () => { jobs = [failed]; return failed; },
      actions: () => jobs,
    });
    shell.event(shell.byText("ui-button", "Start"), "press", null);
    await shell.settle();
    await tool("refresh");
    expect(told()).toEqual(["Starting shop-web-1 failed: docker could not be started: access denied"]);
  });

  it("is told for an Up, once, the next reads of the jobs not telling it again", async () => {
    const failed = { file: "compose.yaml", output: "", state: "failed", startedAt: 9, endedAt: 9, message: "docker was not found on your PATH" };
    let runs: unknown[] = [];
    await open({
      files: () => ({ dockerfiles: [], composeFiles: [{ path: "compose.yaml", services: [] }], problems: [] }),
      up: () => { runs = [failed]; return failed; },
      upRuns: () => runs,
    });
    await goTab("files");
    shell.event(shell.byText("ui-button", "Up"), "press", null);
    await shell.settle();
    shell.event(shell.one("ui-confirm", { open: true }), "confirm", null);
    await shell.settle();
    await tool("refresh");
    expect(told()).toEqual(["Bringing up compose.yaml failed: docker was not found on your PATH"]);
  });
});

describe("an action refused at once", () => {
  it("names the engine, the scan and the Stop of a scan", async () => {
    await open({
      containers: () => ({ state: "unavailable", message: "the daemon is not running" }),
      engineStart: () => { throw new Error("docker: 'desktop' is not a docker command."); },
      scan: () => { throw new Error("the setting helperImage is not an image reference"); },
      scanStop: () => { throw new Error("no scan of shop is running"); },
      connections: () => ({ state: "available", projects: ["shop"], project: "shop", services: [], links: [], notes: [], scan: { project: "shop", state: "running" } }),
    });
    await tool("engineStart");
    await goTab("connections");
    await tool("scan", "Connections");
    await tool("stop", "Connections");
    expect(told()).toEqual([
      "Starting the engine failed: docker: 'desktop' is not a docker command.",
      "Scanning the connections of shop failed: the setting helperImage is not an image reference",
      "Stopping the scan failed: no scan of shop is running",
    ]);
  });
});

describe("a read that fails", () => {
  it("is told once while it keeps failing the same way, again on Retry, and its place says not loaded", async () => {
    await open({ containers: () => { throw new Error("the engine did not answer in 12 s"); } });
    await goTab("connections");
    await goTab("containers");
    expect(told()).toEqual(["Could not read the containers: the engine did not answer in 12 s"]);
    expect(toast(0)).toMatchObject({ id: "docker-read-containers", tone: "danger", action: { label: "Retry" } });
    expect(shell.one("ui-empty").props.title).toBe("Containers not loaded");
    shell.event(shell.byText("ui-button", "Retry"), "press", null);
    await shell.settle();
    expect(told()).toHaveLength(2);
  });

  it("leaves what was read on screen", async () => {
    let reads = 0;
    await open({ containers: () => {
      reads += 1;
      if (reads > 1) throw new Error("timed out");
      return { state: "available", containers: [web] };
    } });
    await tool("refresh");
    expect(told()).toEqual(["Could not read the containers: timed out"]);
    expect(shell.text()).toContain("shop-web-1");
  });

  it("of the Docker files and of the connections says so in their places", async () => {
    await open({ files: () => { throw new Error("denied"); }, connections: () => { throw new Error("gone"); } });
    await goTab("files");
    expect(shell.one("ui-empty").props.title).toBe("Docker files not loaded");
    await goTab("connections");
    expect(shell.one("ui-empty").props.title).toBe("Connections not loaded");
    expect(told()).toEqual(["Could not read the Docker files: denied", "Could not read the connections: gone"]);
  });
});

describe("the words", () => {
  it("leave a short toast text whole, and never cut a long word through a surrogate pair", () => {
    expect(toastText("x".repeat(200))).toBe("x".repeat(200));
    expect(toastText("\u{1F600}".repeat(150))).toBe(`${"\u{1F600}".repeat(99)}…`);
    expect(toastText(`${"a".repeat(150)} ${"b".repeat(100)}`)).toBe(`${"a".repeat(150)} ${"b".repeat(48)}…`);
  });

  it("keep a toast's id within 64 characters by the end of the path, and count the containers", () => {
    const id = toastId("docker-up-", `${"deep/".repeat(20)}compose.yml`);
    expect([id.length, id.startsWith("docker-up-"), id.endsWith("deep/compose.yml")]).toEqual([64, true, true]);
    expect(targetOf(["a", "b"], [])).toBe("2 containers");
    expect(targetOf(["c9"], [])).toBe("c9");
  });
});
