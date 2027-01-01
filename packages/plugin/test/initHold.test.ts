// A view that awaits before it draws (view/initHold.ts): what the shell says of its surroundings
// waits for its first `send` and is then taken in order; nothing waits for a view that draws at once.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { InitMessage, ShellMessage } from "../src/protocol";
import { INIT_HOLD_MS } from "../src/view/initHold";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init: InitMessage = { t: "init", api: 1, slot: "shell.pane", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" };
const compact: ShellMessage = { ...init, size: "compact" };
const moved: ShellMessage = { t: "context", context: { tab: "t", path: ["a.txt"], query: {} } };

/** A turn of the event loop: the continuations that were ready have run. */
const turn = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });

/** A promise, and what opens it. */
function gate() {
  let open = (): void => undefined;
  const closed = new Promise<void>((resolve) => { open = resolve; });
  return { closed, open };
}

/** A view whose handlers say what they hear, and whether the view had drawn by then. */
function heard() {
  const { port, posted, shell } = fakePort();
  const v = createView(port);
  const seen: string[] = [];
  let drawn = false;
  const draw = (): void => {
    drawn = true;
    v.send(v.insert("~", 0, v.el("ui-stack", {}, [])));
    seen.push("drew");
  };
  const when = () => (drawn ? "" : " before the draw");
  v.onEnvironmentChange((env, changed) => { seen.push(`env ${changed.join(",")} ${env.size}${when()}`); });
  v.onContext((context) => { seen.push(`context ${JSON.stringify(context.path)}${when()}`); });
  v.onVisibilityChange((visible) => { seen.push(`visible ${String(visible)}${when()}`); });
  v.onFocus(() => { seen.push(`focus${when()}`); });
  return { v, posted, shell, seen, draw };
}

afterEach(() => { vi.useRealTimers(); });

describe("what the shell says while onInit awaits before the view's first send", () => {
  it("waits for that send, then is taken in order", async () => {
    const { v, shell, seen, draw } = heard();
    const kept = gate();
    const read = gate();
    v.onInit(async (context, first) => {
      await kept.closed;
      seen.push(`built ${first.size} ${JSON.stringify(context.path)}`);
      draw();
      await read.closed;
      seen.push("read");
    });
    shell(init);
    shell(compact);
    shell(moved);
    shell({ t: "focus" });
    shell({ t: "hidden" });
    expect(seen).toEqual([]);
    // Until then the view says what its handlers were told, not more.
    expect(v.environment()?.size).toBe("regular");
    expect(v.context()?.path).toEqual([]);
    expect(v.visible()).toBe(true);
    kept.open();
    await turn();
    expect(seen).toEqual(["built regular []", "drew", "env size compact", "context [\"a.txt\"]", "focus", "visible false"]);
    expect(v.environment()?.size).toBe("compact");
    expect(v.visible()).toBe(false);
    // Drawn: what comes now is taken at once, though the handler still awaits.
    shell({ ...init, size: "compact", locale: "fr" });
    expect(seen.at(-1)).toBe("env locale compact");
    read.open();
    await turn();
    expect(seen.at(-1)).toBe("read");
  });

  it("is taken when the handler is done, for a view that sent nothing", async () => {
    const { v, shell, seen } = heard();
    const kept = gate();
    v.onInit(async () => {
      await kept.closed;
      seen.push("done");
    });
    shell(init);
    shell(compact);
    expect(seen).toEqual([]);
    kept.open();
    await turn();
    expect(seen).toEqual(["done", "env size compact before the draw"]);
  });

  it("waits too for a handler registered after init came", async () => {
    const { v, shell, seen, draw } = heard();
    shell(init);
    const kept = gate();
    v.onInit(async (_context, first) => {
      await kept.closed;
      seen.push(`built ${first.size}`);
      draw();
    });
    shell(compact);
    expect(seen).toEqual([]);
    kept.open();
    await turn();
    expect(seen).toEqual(["built regular", "drew", "env size compact"]);
  });

  it("never waits for a handler that does not await, nor once the view sent something", () => {
    const direct = heard();
    direct.v.onInit(() => { direct.seen.push("built"); });
    direct.shell(init);
    direct.shell(compact);
    expect(direct.seen).toEqual(["built", "env size compact before the draw"]);
    const first = heard();
    first.v.onInit(async () => {
      first.draw();
      await gate().closed;
    });
    first.shell(init);
    first.shell(moved);
    expect(first.seen).toEqual(["drew", "context [\"a.txt\"]"]);
  });

  it("is told neither to a view that failed nor to one that was closed", async () => {
    const failing = heard();
    const kept = gate();
    failing.v.onInit(async () => {
      await kept.closed;
      throw new Error("no start");
    });
    failing.shell(init);
    failing.shell(compact);
    kept.open();
    await turn();
    expect(failing.posted.filter((m) => m.t === "error")).toEqual([{ t: "error", code: "exception", message: "no start" }]);
    expect(failing.seen).toEqual([]);
    const closed = heard();
    const wait = gate();
    closed.v.onInit(async () => {
      await wait.closed;
      closed.draw();
    });
    closed.shell(init);
    closed.shell(compact);
    closed.shell({ t: "dispose" });
    wait.open();
    await turn();
    expect(closed.seen).toEqual(["drew"]);
  });

  it("stops waiting after INIT_HOLD_MS, so a view that waits for one of them before it draws is not stuck", async () => {
    vi.useFakeTimers();
    const { v, shell, seen, draw } = heard();
    v.onInit(async () => {
      await new Promise<void>((resolve) => { v.onContext(() => { resolve(); }); });
      draw();
    });
    shell(init);
    shell(moved);
    await vi.advanceTimersByTimeAsync(INIT_HOLD_MS - 1);
    expect(seen).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(seen).toEqual(["context [\"a.txt\"] before the draw", "drew"]);
    shell(compact);
    expect(seen.at(-1)).toBe("env size compact");
  });

  it("never keeps the answers to the view's own calls, its view events or a ping", async () => {
    const { v, posted, shell, seen } = heard();
    v.onViewEvent("changed", () => { seen.push("view event"); });
    v.onInit(async () => { seen.push(`answer ${String(await v.call("read"))}`); });
    shell(init);
    shell({ t: "view-event", name: "changed", data: null });
    shell({ t: "ping" });
    expect(seen).toEqual(["view event"]);
    expect(posted.some((m) => m.t === "pong")).toBe(true);
    const call = posted.find((m) => m.t === "call");
    shell({ t: "result", id: call?.t === "call" ? call.id : -1, ok: true, value: 7 });
    await turn();
    expect(seen).toEqual(["view event", "answer 7"]);
  });
});
