// Hostile tests of the pre-flight's page-long holder (state/preflightWatch.ts): holds released
// twice, the "Install when they finish" effect that must install once, not in a loop, the
// dialog's decision, taken once, and two waits for the same turns, of which one goes.

import { createRoot } from "solid-js";
import { describe, expect, it, vi, type Mock } from "vitest";
import { FakeTransport, settle } from "./fakes";
import { conversation, snapshot } from "./runningFixtures";

// preflightWatch.ts reads the shell's client and update store: both are fakes here.
const fakes = vi.hoisted(() => ({
  transport: null as FakeTransport | null,
  install: null as Mock<() => Promise<void>> | null,
  /** The real store's installWhenClear, reduced to starting the wait. */
  installWhenClear: null as (() => void) | null,
}));

vi.mock("../src/state/client", async () => {
  const { FakeTransport: Transport } = await import("./fakes");
  const { Topics: T } = await import("../src/api/topics");
  const { workspace: fixture } = await import("./runningFixtures");
  const transport = new Transport();
  fakes.transport = transport;
  return {
    topics: new T(transport, (fn: () => void) => { fn(); }),
    workspaces: { status: "ready", list: [fixture("dev")] },
    connection: { isReady: () => true },
  };
});

vi.mock("../src/state/updateClient", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, set] = createStore({ installWhenClear: false });
  const install = vi.fn(() => {
    set("installWhenClear", false);
    return Promise.resolve();
  });
  const installWhenClear = () => { set("installWhenClear", true); };
  fakes.install = install;
  fakes.installWhenClear = installWhenClear;
  const cancelInstallWhenClear = () => { set("installWhenClear", false); };
  return { updates: { state, install, installWhenClear, cancelInstallWhenClear } };
});

describe("preflightWatch: the page-long holder", () => {
  it("holds the workspaces' topics while held, however often a hold is released twice", async () => {
    const { holdPreflightWatch } = await import("../src/state/preflightWatch");
    const transport = fakes.transport;
    if (!transport) throw new Error("no fake transport");
    for (let i = 0; i < 5; i += 1) {
      const release = holdPreflightWatch();
      await settle();
      release();
      release(); // a second release must not take the count below zero
      await settle();
    }
    // Still balanced: one more hold subscribes again.
    const before = transport.of("sub").length;
    const release = holdPreflightWatch();
    await settle();
    expect(transport.of("sub")).toHaveLength(before + 1);
    release();
    await settle();
    expect(transport.of("unsub")).toHaveLength(transport.of("sub").length);
  });

  it("installs once when the wait finds no turn running, not once per change of the watch", async () => {
    const { preflightWatch } = await import("../src/state/preflightWatch");
    const { transport, install, installWhenClear } = fakes;
    if (!transport || !install || !installWhenClear) throw new Error("no fakes");
    install.mockClear();
    installWhenClear();
    await settle();
    const sub = transport.of("sub").at(-1);
    sub?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", [conversation("c", "dev", "working")]) });
    await settle();
    expect(preflightWatch().kind).toBe("running");
    expect(install).not.toHaveBeenCalled();
    transport.push({ topic: "workspace/dev", seq: 2, ops: [{ op: "set", path: ["conversations", "c", "state"], value: "your-turn" }] });
    await settle();
    expect(install).toHaveBeenCalledTimes(1);
    // The wait ended with the install: more patches do not install again.
    transport.push({ topic: "workspace/dev", seq: 3, ops: [{ op: "set", path: ["conversations", "c", "title"], value: "x" }] });
    await settle();
    expect(install).toHaveBeenCalledTimes(1);
  });
});

describe("decidePreflight: the pre-flight dialog's decision", () => {
  it("asks once when a turn runs, and does not install when it ends while the dialog is open", async () => {
    const { decidePreflight } = await import("../src/state/preflightWatch");
    const { transport, install } = fakes;
    if (!transport || !install) throw new Error("no fakes");
    install.mockClear();
    const onClear = vi.fn();
    const onAsk = vi.fn();
    const dispose = createRoot((d) => { decidePreflight(onClear, onAsk); return d; });
    await settle();
    transport.of("sub").at(-1)?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", [conversation("c", "dev", "working")]) });
    await settle();
    expect(onAsk).toHaveBeenCalledTimes(1);
    transport.push({ topic: "workspace/dev", seq: 2, ops: [{ op: "set", path: ["conversations", "c", "state"], value: "your-turn" }] });
    await settle();
    expect(onAsk).toHaveBeenCalledTimes(1);
    expect(onClear).not.toHaveBeenCalled();
    expect(install).not.toHaveBeenCalled();
    dispose();
    await settle();
  });

  it("goes at once (onClear) when no turn runs, and asks nothing", async () => {
    const { decidePreflight } = await import("../src/state/preflightWatch");
    const { transport } = fakes;
    if (!transport) throw new Error("no fakes");
    const onClear = vi.fn();
    const onAsk = vi.fn();
    const dispose = createRoot((d) => { decidePreflight(onClear, onAsk); return d; });
    await settle();
    transport.of("sub").at(-1)?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", []) });
    await settle();
    expect(onClear).toHaveBeenCalledTimes(1);
    expect(onAsk).not.toHaveBeenCalled();
    dispose();
    await settle();
  });
});

describe("the waits for the turns: one action goes", () => {
  it("installs through the registered wait when it is armed while no turn runs", async () => {
    await import("../src/state/preflightWatch");
    const { transport, install, installWhenClear } = fakes;
    if (!transport || !install || !installWhenClear) throw new Error("no fakes");
    install.mockClear();
    installWhenClear();
    await settle();
    transport.of("sub").at(-1)?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", []) });
    await settle();
    expect(install).toHaveBeenCalledTimes(1);
  });

  it("installs the update and cancels the dev restart when both wait for the same turns", async () => {
    const { registerClearWaiter } = await import("../src/state/preflightWatch");
    const { createSignal } = await import("solid-js");
    const { transport, install, installWhenClear } = fakes;
    if (!transport || !install || !installWhenClear) throw new Error("no fakes");
    install.mockClear();
    const [restartWaits, setRestartWaits] = createSignal(false);
    const restart = vi.fn(() => { setRestartWaits(false); });
    const cancel = vi.fn(() => { setRestartWaits(false); });
    registerClearWaiter({ waiting: restartWaits, run: restart, cancel });
    installWhenClear();
    setRestartWaits(true);
    await settle();
    transport.of("sub").at(-1)?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", [conversation("c", "dev", "working")]) });
    await settle();
    expect(install).not.toHaveBeenCalled();
    transport.push({ topic: "workspace/dev", seq: 2, ops: [{ op: "set", path: ["conversations", "c", "state"], value: "your-turn" }] });
    await settle();
    expect(install).toHaveBeenCalledTimes(1);
    expect(restart).not.toHaveBeenCalled();
    expect(cancel).toHaveBeenCalledTimes(1);
  });
});

describe("runFirstClearWaiter", () => {
  it("runs the first waiting waiter and cancels the other waiting ones, leaving idle ones be", async () => {
    const { runFirstClearWaiter } = await import("../src/state/preflightWatch");
    const log: string[] = [];
    const waiter = (name: string, waits: boolean) => ({
      waiting: () => waits,
      run: () => { log.push(`run ${name}`); },
      cancel: () => { log.push(`cancel ${name}`); },
    });
    runFirstClearWaiter([waiter("idle", false), waiter("update", true), waiter("restart", true)]);
    expect(log).toEqual(["cancel restart", "run update"]);
    log.length = 0;
    runFirstClearWaiter([waiter("update", false), waiter("restart", false)]);
    expect(log).toEqual([]);
  });
});
