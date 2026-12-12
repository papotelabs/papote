// The rules every watched plugin list follows (state/pluginListLoad.ts): an older answer never
// over a newer one, a failure once shown said or kept quiet, a flag turned off emptying the list,
// and its events listened to once however many views watch.

import { describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

vi.mock("../src/state/client", () => ({ messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)) }));
vi.mock("../src/state/experimental", () => ({
  noteDisabled: (e: unknown) => e instanceof RpcFailure && e.code === codes.featureDisabled,
}));

const { createListLoad } = await import("../src/state/pluginListLoad");

function setup(failureWhenShown: "say" | "quiet") {
  const answers: { resolve: (v: string) => void; reject: (e: unknown) => void }[] = [];
  const log: string[] = [];
  let listening = 0;
  let reloadNow: () => void = () => undefined;
  const loader = createListLoad<string>({
    request: () => new Promise((resolve, reject) => { answers.push({ resolve, reject }); }),
    take: (v) => { log.push(`take ${v}`); },
    clear: () => { log.push("clear"); },
    setLoad: (l) => { log.push(l.status === "error" ? `error ${l.message}` : l.status); },
    failureWhenShown,
    listen: (reload) => { listening += 1; reloadNow = reload; return () => { listening -= 1; }; },
  });
  return { loader, answers, log, listening: () => listening, reload: () => { reloadNow(); } };
}
const flush = () => new Promise((r) => setTimeout(r, 0));

describe("createListLoad", () => {
  it("keeps the newest answer, and says or keeps quiet a failure once shown", async () => {
    for (const mode of ["say", "quiet"] as const) {
      const t = setup(mode);
      void t.loader.load();
      void t.loader.load();
      t.answers[1]?.resolve("new");
      t.answers[0]?.resolve("old");
      await flush();
      expect(t.log).toEqual(["loading", "loading", "take new", "ready"]);
      t.log.length = 0;
      void t.loader.load();
      t.answers[2]?.reject(new Error("offline"));
      await flush();
      expect(t.log).toEqual(mode === "say" ? ["error offline"] : []);
    }
  });

  it("empties the list when its flag is off, and shows loading again until a list is", async () => {
    const t = setup("say");
    void t.loader.load();
    t.answers[0]?.resolve("a");
    await flush();
    void t.loader.load();
    t.answers[1]?.reject(new RpcFailure({ code: codes.featureDisabled, message: "off" }));
    await flush();
    void t.loader.load();
    expect(t.log).toEqual(["loading", "take a", "ready", "clear", "loading"]);
  });

  it("listens once for many watchers, reads on each watch, and stops with the last", () => {
    const t = setup("say");
    const a = t.loader.watch();
    const b = t.loader.watch();
    expect(t.listening()).toBe(1);
    expect(t.answers).toHaveLength(2);
    t.reload();
    expect(t.answers).toHaveLength(3);
    a();
    expect(t.listening()).toBe(1);
    b();
    expect(t.listening()).toBe(0);
  });
});
