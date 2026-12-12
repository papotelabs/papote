// A workspace's preset list (state/preparedPresets.ts): asked once the workspace's snapshot is in,
// held while a reader lives, dropped with the last one, and never written back by an answer that
// arrives after it was dropped.

import type { PreparedListResult } from "@bindings/PreparedListResult";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { createRoot, createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

interface Call {
  params: unknown;
  resolve: (value: PreparedListResult) => void;
  reject: (error: unknown) => void;
}

const fake = vi.hoisted(() => {
  const calls: Call[] = [];
  return { calls };
});

const status = vi.hoisted(() => ({ value: null as null | ReturnType<typeof import("solid-js").createSignal<"loading" | "ready" | "error">> }));

vi.mock("../src/state/client", async () => {
  const { createSignal } = await import("solid-js");
  status.value = createSignal<"loading" | "ready" | "error">("ready");
  return {
    connection: {
      request: (_method: string, params: unknown) =>
        new Promise((resolve, reject) => { fake.calls.push({ params, resolve, reject }); }),
    },
    messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
    useWorkspace: () => () => ({ status: status.value?.[0]() ?? "ready", error: null, errorCode: null, data: undefined }),
  };
});
vi.mock("../src/state/plugins", () => ({ usePlugins: () => () => ({ status: "ready", data: undefined }) }));

const { usePresetList, usePresets } = await import("../src/state/preparedPresets");

const preset = (id: string): PreparedPreset => ({ id, title: id, prompt: "", hidden: false, places: [] }) as unknown as PreparedPreset;
const list = (...ids: string[]): PreparedListResult => ({ presets: ids.map(preset), gone: [], wandHidden: [], added: [] });
const flush = () => new Promise((r) => setTimeout(r, 0));
const setStatus = (s: "loading" | "ready" | "error") => { status.value?.[1](s); };

beforeEach(() => {
  fake.calls.length = 0;
  setStatus("ready");
});

describe("preparedPresets", () => {
  it("asks once for many readers, and drops the list with the last one", async () => {
    const a = createRoot((dispose) => ({ dispose, read: usePresets(() => "dev") }));
    const b = createRoot((dispose) => ({ dispose, read: usePresetList(() => "dev") }));
    expect(fake.calls).toHaveLength(1);
    fake.calls[0]?.resolve(list("p1"));
    await flush();
    expect(a.read()?.map((p) => p.id)).toEqual(["p1"]);
    a.dispose();
    expect(b.read()?.presets.map((p) => p.id)).toEqual(["p1"]);
    b.dispose();
    const c = createRoot((dispose) => ({ dispose, read: usePresetList(() => "dev") }));
    // Dropped: the next reader asks again and has nothing until it answers.
    expect(c.read()).toBeUndefined();
    expect(fake.calls).toHaveLength(2);
    c.dispose();
  });

  it("ignores an answer that arrives after the last reader left", async () => {
    const a = createRoot((dispose) => ({ dispose, read: usePresetList(() => "late") }));
    a.dispose();
    fake.calls[0]?.resolve(list("stale"));
    await flush();
    const b = createRoot((dispose) => ({ dispose, read: usePresetList(() => "late") }));
    expect(b.read()).toBeUndefined();
    fake.calls[1]?.reject(new Error("offline"));
    await flush();
    expect(b.read()).toEqual({ presets: [], gone: [], wandHidden: [], error: "offline" });
    b.dispose();
  });

  it("ignores a failure that arrives after the last reader left", async () => {
    const a = createRoot((dispose) => ({ dispose, read: usePresetList(() => "gone") }));
    a.dispose();
    fake.calls[0]?.reject(new Error("offline"));
    await flush();
    const b = createRoot((dispose) => ({ dispose, read: usePresetList(() => "gone") }));
    expect(b.read()).toBeUndefined();
    b.dispose();
  });

  it("follows a switch of workspace: the old one dropped, the new one asked", async () => {
    const [slug, setSlug] = createSignal<string | null>("one");
    const r = createRoot((dispose) => ({ dispose, read: usePresets(slug) }));
    fake.calls[0]?.resolve(list("a"));
    await flush();
    setSlug("two");
    expect(fake.calls.map((c) => c.params)).toEqual([{ workspace: "one" }, { workspace: "two" }]);
    expect(r.read()).toBeUndefined();
    fake.calls[1]?.resolve(list("b"));
    await flush();
    expect(r.read()?.map((p) => p.id)).toEqual(["b"]);
    r.dispose();
  });

  it("waits for the workspace's snapshot before asking, then asks once", () => {
    setStatus("loading");
    const r = createRoot((dispose) => ({ dispose, read: usePresets(() => "wait") }));
    expect(fake.calls).toHaveLength(0);
    setStatus("ready");
    expect(fake.calls).toHaveLength(1);
    r.dispose();
  });
});
