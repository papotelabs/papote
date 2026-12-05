import { describe, expect, it } from "vitest";
import type { NavigateMessage } from "../src/plugins/protocol";
import { NAVIGATE_PER_SECOND, ViewRuntime } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

function setup(workspace: string | null = "dev") {
  const worker = new FakeWorker();
  const moves: NavigateMessage[] = [];
  let now = 0;
  const rt = new ViewRuntime(
    {
      load: () => Promise.resolve("// view"),
      spawn: () => worker,
      call: () => Promise.resolve(null),
      setTimer: () => 1,
      clearTimer: () => undefined,
      later: () => undefined,
      now: () => now,
      navigate: (m) => { moves.push(m); },
      workspace,
    },
    { slot: "shell.tab", context: { tab: "files", path: [], query: {} } },
  );
  return { rt, worker, moves, advance: (ms: number) => { now += ms; } };
}

describe("a tab view's context and navigate", () => {
  it("keeps a context set before start for the first init, and sends a later change as context", async () => {
    const t = setup();
    t.rt.setContext({ tab: "files", path: ["a.rs"], query: {} });
    await t.rt.start();
    expect(t.worker.posted[0]).toMatchObject({ t: "init", context: { tab: "files", path: ["a.rs"], query: {} } });
    t.rt.setContext({ tab: "files", path: ["a.rs"], query: {} });
    expect(t.worker.kinds()).toEqual(["init"]);
    t.rt.setContext({ tab: "files", path: ["b.rs"], query: { line: "3" } });
    expect(t.worker.posted[1]).toEqual({ t: "context", context: { tab: "files", path: ["b.rs"], query: { line: "3" } } });
  });

  it("relays a checked navigate, and drops past ten a second", async () => {
    const t = setup();
    await t.rt.start();
    for (let i = 0; i < NAVIGATE_PER_SECOND + 5; i++) t.worker.emit({ t: "navigate", path: [`f${i}`], replace: true });
    expect(t.moves).toHaveLength(NAVIGATE_PER_SECOND);
    expect(t.moves[0]).toEqual({ t: "navigate", path: ["f0"], replace: true });
    t.advance(1000);
    t.worker.emit({ t: "navigate", query: { line: "2" } });
    expect(t.moves).toHaveLength(NAVIGATE_PER_SECOND + 1);
  });

  it("refuses a navigate that leaves the app, answering bad-navigate, and keeps running", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "navigate", route: "//evil.example/x" });
    t.worker.emit({ t: "navigate", path: ["..", "secret"] });
    t.worker.emit({ t: "navigate", route: "papote:files/../../etc" });
    t.worker.emit({ t: "navigate" });
    expect(t.moves).toEqual([]);
    const refusal = { t: "error", code: "bad-navigate", node: null, message: expect.stringMatching(/^navigate: /) as unknown };
    expect(t.worker.posted.slice(1)).toEqual([refusal, refusal, refusal, refusal]);
    expect(t.rt.state().kind).toBe("running");
  });

  it("resolves a papote: route against the view's workspace, and keeps /w/ routes", async () => {
    const t = setup("my ws");
    await t.rt.start();
    t.worker.emit({ t: "navigate", route: "papote:files/src/main.rs?line=12" });
    t.worker.emit({ t: "navigate", route: "papote:settings/plugins/demo?ws=other", replace: true });
    t.worker.emit({ t: "navigate", route: "/w/dev/wiki" });
    expect(t.moves).toEqual([
      { t: "navigate", route: "/w/my%20ws/files/src/main.rs?line=12" },
      { t: "navigate", route: "/settings/plugins/demo?ws=my+ws", replace: true },
      { t: "navigate", route: "/w/dev/wiki" },
    ]);
    expect(t.worker.kinds()).toEqual(["init"]);
  });

  it("refuses a papote: route when the view stands in no workspace", async () => {
    const t = setup(null);
    await t.rt.start();
    t.worker.emit({ t: "navigate", route: "papote:files/a.rs" });
    expect(t.moves).toEqual([]);
    expect(t.worker.posted[1]).toMatchObject({ t: "error", code: "bad-navigate" });
  });
});
