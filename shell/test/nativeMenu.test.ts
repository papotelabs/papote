// The WebView's spelling suggestions in the shell's menu (ui/lib/nativeMenu.ts): the payload read
// defensively, the entries, and the round trip with the app (a fake bridge and timers).

import { describe, expect, it } from "vitest";
import type { MenuAction } from "../src/ui/lib/contextMenu";
import { createNativeMenus, nativeMenuOf, spellingEntries, type NativeSpelling } from "../src/ui/lib/nativeMenu";
import type { TauriBridge } from "../src/state/tauriBridge";

function fakeApp(ready: unknown = true) {
  const calls: { command: string; args?: Record<string, unknown> }[] = [];
  let handler: ((payload: unknown) => void) | null = null;
  const bridge: TauriBridge = {
    invoke: <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push(args ? { command, args } : { command });
      return Promise.resolve((command === "native_menu_ready" ? ready : null) as T);
    },
    listen: (_event, h) => {
      handler = h;
      return Promise.resolve(() => { handler = null; });
    },
  };
  const timers: (() => void)[] = [];
  const menus = createNativeMenus({
    bridge: () => Promise.resolve(bridge),
    editable: (target) => target === FIELD,
    setTimer: (f) => { timers.push(f); return timers.length - 1; },
    clearTimer: (t) => { timers[t as number] = () => {}; },
  });
  return {
    menus,
    calls,
    send: (payload: unknown) => { handler?.(payload); },
    runTimers: () => { for (const f of timers.splice(0)) f(); },
  };
}

/** Stand-ins for a field and anything else (the tests run without a DOM). */
const FIELD = {} as EventTarget;
const ELSEWHERE = {} as EventTarget;
const field = () => FIELD;

describe("nativeMenuOf", () => {
  it("reads the app's payload and drops malformed items", () => {
    expect(nativeMenuOf({ id: 3, items: [{ command: 7, label: "uncommitted", enabled: true }, { command: "x", label: "y" }, { command: 8, label: " " }] }))
      .toEqual({ id: 3, items: [{ command: 7, label: "uncommitted", enabled: true }] });
    expect(nativeMenuOf({ id: -1, items: [] })).toBeNull();
    expect(nativeMenuOf("no")).toBeNull();
  });

  it("makes one entry per item, greyed when the WebView greys it", () => {
    const chosen: number[] = [];
    const entries = spellingEntries([{ command: 7, label: "uncommitted", enabled: true }, { command: 9, label: "No suggestions", enabled: false }], (c) => { chosen.push(c); });
    const [a, b] = entries as MenuAction[];
    expect(a?.label).toBe("uncommitted");
    expect(b?.disabled).toBe(true);
    a?.run();
    expect(chosen).toEqual([7]);
  });
});

describe("createNativeMenus", () => {
  it("wants a right-click in a field only once the app said its hook is in place", async () => {
    const app = fakeApp(true);
    expect(app.menus.wants(field())).toBe(false);
    await app.menus.start();
    expect(app.menus.wants(field())).toBe(true);
    expect(app.menus.wants(ELSEWHERE)).toBe(false);
  });

  it("wants none when the app has no hook", async () => {
    const app = fakeApp(false);
    await app.menus.start();
    expect(app.menus.wants(field())).toBe(false);
  });

  it("opens with the app's items and tells it the one chosen once the menu closed", async () => {
    const app = fakeApp();
    await app.menus.start();
    let got: NativeSpelling | null | undefined;
    app.menus.expect((s) => { got = s; });
    app.send({ id: 4, items: [{ command: 7, label: "uncommitted", enabled: true }] });
    expect(got?.entries).toHaveLength(1);
    (got?.entries[0] as MenuAction).run();
    got?.done();
    got?.done();
    app.runTimers();
    expect(app.calls.filter((c) => c.command === "native_menu_pick")).toEqual([{ command: "native_menu_pick", args: { id: 4, command: 7 } }]);
  });

  it("lets the WebView go with no command when the menu closes with none chosen", async () => {
    const app = fakeApp();
    await app.menus.start();
    let got: NativeSpelling | null | undefined;
    app.menus.expect((s) => { got = s; });
    app.send({ id: 5, items: [] });
    got?.done();
    app.runTimers();
    expect(app.calls.at(-1)).toEqual({ command: "native_menu_pick", args: { id: 5, command: null } });
  });

  it("opens without items when the app is late, and lets the late one go", async () => {
    const app = fakeApp();
    await app.menus.start();
    const opened: (NativeSpelling | null)[] = [];
    app.menus.expect((s) => { opened.push(s); });
    app.runTimers();
    expect(opened).toEqual([null]);
    app.send({ id: 6, items: [{ command: 7, label: "x", enabled: true }] });
    expect(opened).toEqual([null]);
    expect(app.calls.at(-1)).toEqual({ command: "native_menu_pick", args: { id: 6, command: null } });
  });

  it("gives a second right-click its own items, not the first one's, and lets the first one's go", async () => {
    const app = fakeApp();
    await app.menus.start();
    const first: (NativeSpelling | null)[] = [];
    const second: (NativeSpelling | null)[] = [];
    app.menus.expect((s) => { first.push(s); });
    app.menus.expect((s) => { second.push(s); });
    expect(first).toEqual([null]);
    app.send({ id: 7, items: [{ command: 1, label: "teh → the", enabled: true }] });
    expect(second).toEqual([]);
    expect(app.calls.at(-1)).toEqual({ command: "native_menu_pick", args: { id: 7, command: null } });
    app.send({ id: 8, items: [{ command: 2, label: "recieve → receive", enabled: true }] });
    expect(second).toHaveLength(1);
    expect(second[0]?.entries.map((e) => (e as MenuAction).label)).toEqual(["recieve → receive"]);
  });
});
