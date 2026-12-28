// @vitest-environment jsdom
// A header `set` whole keeps the object's identity (reconcile): a list row is not built again and
// memos read only the fields that changed.

import { createComponent, createEffect, createRenderEffect, createRoot, For } from "solid-js";
import { render } from "solid-js/web";
import { unwrap } from "solid-js/store";
import type { PatchOp } from "@bindings/PatchOp";
import { describe, expect, it } from "vitest";
import { applyOps } from "../src/api/patch";
import { Topics } from "../src/api/topics";
import { FakeTransport, settle } from "./fakes";

interface Header {
  id: string;
  title: string;
  costMicros: number;
  note?: string;
}
interface Snap {
  conversations: Record<string, Header | null>;
  log: string;
  list: { id: string; n: number }[];
  other?: Record<string, unknown>;
}

const T = "conversations";
const header = (costMicros: number, extra: Partial<Header> = {}): Header => ({ id: "c1", title: "Hello", costMicros, ...extra });
const snap = (): Snap => ({
  conversations: { c1: header(1), c2: { id: "c2", title: "Other", costMicros: 5 } },
  log: "a",
  list: [{ id: "x", n: 1 }, { id: "y", n: 2 }],
});

async function open() {
  const transport = new FakeTransport();
  const frames: (() => void)[] = [];
  const topics = new Topics(transport, (fn) => frames.push(fn));
  const handle = topics.acquire<Snap>(T);
  transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: snap() });
  await settle();
  let seq = 1;
  const send = (...ops: PatchOp[]) => {
    seq += 1;
    transport.push({ topic: T, seq, ops });
    for (const fn of frames.splice(0)) fn();
  };
  return { handle, send, data: () => handle.state.data as Snap };
}

describe("Topics, a `set` of an object onto an object", () => {
  it("keeps the proxy of the object", async () => {
    const { send, data } = await open();
    const before = data().conversations.c1;
    send({ op: "set", path: ["conversations", "c1"], value: header(2) });
    expect(data().conversations.c1).toBe(before);
    expect(before?.costMicros).toBe(2);
  });

  it("notifies only the fields that changed", async () => {
    const { send, data } = await open();
    let titleRuns = 0;
    let costRuns = 0;
    const costs: (number | undefined)[] = [];
    const titles: (string | undefined)[] = [];
    const dispose = createRoot((d) => {
      createEffect(() => { titles.push(data().conversations.c1?.title); titleRuns += 1; });
      createEffect(() => { costs.push(data().conversations.c1?.costMicros); costRuns += 1; });
      return d;
    });
    expect([titleRuns, costRuns]).toEqual([1, 1]);
    send({ op: "set", path: ["conversations", "c1"], value: header(9) });
    expect([titleRuns, costRuns]).toEqual([1, 2]);
    expect(costs).toEqual([1, 9]);
    dispose();
  });

  it("does not mount a list row again", async () => {
    const { send, data } = await open();
    const host = document.createElement("div");
    let mounts = 0;
    const dispose = render(
      () =>
        createComponent(For, {
          get each() {
            return Object.values(data().conversations);
          },
          children: (c: Header | null) => {
            mounts += 1;
            const p = document.createElement("p");
            createRenderEffect(() => { p.textContent = `${c?.title ?? ""}:${String(c?.costMicros)}`; });
            return p;
          },
        }),
      host,
    );
    expect(mounts).toBe(2);
    const row = host.querySelector("p");
    send({ op: "set", path: ["conversations", "c1"], value: header(3) });
    expect(mounts).toBe(2);
    expect(host.querySelector("p")).toBe(row);
    expect(row?.textContent).toBe("Hello:3");
    dispose();
  });

  it("drops a key the new object lacks", async () => {
    const { send, data } = await open();
    send({ op: "set", path: ["conversations", "c1"], value: header(1, { note: "n" }) });
    expect(data().conversations.c1?.note).toBe("n");
    send({ op: "set", path: ["conversations", "c1"], value: header(1) });
    expect("note" in (data().conversations.c1 ?? {})).toBe(false);
  });

  it("keeps the item proxies of the ids still present in a set array", async () => {
    const { send, data } = await open();
    const x = data().list[0];
    send({ op: "set", path: ["list"], value: [{ id: "x", n: 10 }, { id: "z", n: 3 }] });
    expect(data().list).toHaveLength(2);
    expect(data().list[0]).toBe(x);
    expect(x?.n).toBe(10);
    expect(data().list[1]).toEqual({ id: "z", n: 3 });
  });
});

describe("Topics, the other ops as before", () => {
  it("gives the same data as applyOps on a copy, for a mix of ops", async () => {
    const { send, data } = await open();
    const ops: PatchOp[] = [
      { op: "append", path: ["log"], text: "bc" },
      { op: "set", path: ["conversations", "c3"], value: { id: "c3", title: "New", costMicros: 0 } },
      { op: "set", path: ["conversations", "c1"], value: { id: "c1", title: "Renamed", costMicros: 7 } },
      { op: "set", path: ["conversations", "c2", "title"], value: "Two" },
      { op: "set", path: ["conversations", "c2"], value: null },
      { op: "set", path: ["other", "deep", "key"], value: { a: [1, 2] } },
      { op: "set", path: ["list", 2], value: { id: "w", n: 4 } },
      { op: "set", path: ["list"], value: [{ id: "w", n: 5 }] },
      { op: "set", path: ["conversations", "c1"], value: { id: "c1", title: "Again" } },
    ];
    const expected = structuredClone(unwrap(data()));
    applyOps(expected, ops);
    send(...ops);
    expect(structuredClone(unwrap(data()))).toEqual(expected);
    expect(data().conversations.c2).toBeNull();
    expect(data().log).toBe("abc");
  });

  it("applies an append, a null set and a new key", async () => {
    const { send, data } = await open();
    send({ op: "append", path: ["log"], text: "!" });
    send({ op: "set", path: ["conversations", "c2"], value: null });
    send({ op: "set", path: ["conversations", "c9"], value: header(0, { id: "c9" }) });
    expect(data().log).toBe("a!");
    expect(data().conversations.c2).toBeNull();
    expect(data().conversations.c9?.id).toBe("c9");
  });
});
