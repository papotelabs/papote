// The shell's side of what the Dashboard plugin lacked (wiki: Dashboard plugin, "As built: the
// plugin"): a view's announcements read out at the shell's pace, the cap on a slot's context, the
// focused tab in a `ui-tabs` key event, `ui-panel` in the tree, the `layout-dashboard` icon, and
// focus given back after a keyboard drop in an editable grid.

import { ANNOUNCE_GAP_MS } from "@papote/plugin";
import { describe, expect, it } from "vitest";
import { Announcer } from "../src/plugins/announce";
import { parseWorkerMessage } from "../src/plugins/protocol";
import { ViewRuntime } from "../src/plugins/runtime";
import { contextBytes, tooLargeText, weighContext } from "../src/plugins/slotContext";
import { ViewTree } from "../src/plugins/tree";
import { iconFor } from "../src/ui/lib/Icon";
import { FOCUS_BACK_MS, watchFocusBack, type FocusBackEnv } from "../src/ui/lib/gridFocus";
import { focusedTabOf } from "../src/ui/plugins/focusedTab";
import { FakeWorker } from "./fakes";

/** A clock the test moves, and the timers it runs. */
function clock() {
  let now = 0;
  const timers: { at: number; fn: () => void }[] = [];
  return {
    now: () => now,
    later: (fn: () => void, ms: number) => { timers.push({ at: now + ms, fn }); },
    advance(ms: number) {
      now += ms;
      for (const t of timers.filter((x) => x.at <= now)) {
        timers.splice(timers.indexOf(t), 1);
        t.fn();
      }
    },
    waiting: () => timers.length,
  };
}

describe("a view's announcements", () => {
  it("reads one line, cut, polite unless assertive is exactly true; blank or not text is nothing", () => {
    expect(parseWorkerMessage({ t: "announce", text: "  Runs moved\n\tto place 2 " })).toEqual({ t: "announce", text: "Runs moved to place 2" });
    expect(parseWorkerMessage({ t: "announce", text: "Failed", assertive: true })).toEqual({ t: "announce", text: "Failed", assertive: true });
    expect(parseWorkerMessage({ t: "announce", text: "Failed", assertive: "yes" })).toEqual({ t: "announce", text: "Failed" });
    expect(parseWorkerMessage({ t: "announce", text: "x".repeat(400) })).toEqual({ t: "announce", text: "x".repeat(300) });
    for (const bad of [{ t: "announce", text: "   " }, { t: "announce", text: 3 }, { t: "announce" }]) expect(parseWorkerMessage(bad)).toBeNull();
  });

  it("says the first at once, keeps the latest of a burst for the end of the gap, and says the same words again", () => {
    const c = clock();
    const a = new Announcer(c);
    a.say("One", false);
    expect(a.spoken()).toEqual({ polite: "One", assertive: "" });
    a.say("Two", false);
    a.say("Three", true);
    expect(a.spoken().polite).toBe("One");
    expect(c.waiting()).toBe(1);
    c.advance(ANNOUNCE_GAP_MS);
    // Only the latest, in the assertive region; the polite one emptied so it is not read again.
    expect(a.spoken()).toEqual({ polite: "", assertive: "Three " });
    c.advance(ANNOUNCE_GAP_MS);
    a.say("Three", true);
    expect(a.spoken()).toEqual({ polite: "", assertive: "Three" });
  });

  it("says nothing once the view ended, and drops what was waiting", () => {
    const c = clock();
    const a = new Announcer(c);
    a.say("One", false);
    a.say("Two", false);
    a.stop();
    c.advance(ANNOUNCE_GAP_MS);
    a.say("Three", false);
    expect(a.spoken().polite).toBe("One");
  });

  it("reaches the runtime's announcer from the worker, and stops with the view", async () => {
    const worker = new FakeWorker();
    const rt = new ViewRuntime(
      { load: () => Promise.resolve(""), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined, now: () => 0 },
      { slot: "shell.tab", context: {} },
    );
    await rt.start();
    worker.emit({ t: "announce", text: "Todos moved to place 1" });
    expect(rt.announcer.spoken().polite).toBe("Todos moved to place 1");
    rt.dispose();
    worker.emit({ t: "announce", text: "late" });
    expect(rt.announcer.spoken().polite).toBe("Todos moved to place 1");
  });
});

describe("a slot's context cap", () => {
  it("weighs the JSON text in UTF-8: 4 KiB in a core slot, 20 KiB in the view's own plugin's slot", () => {
    const sized = (bytes: number) => ({ c: "a".repeat(bytes - '{"c":""}'.length) });
    expect(contextBytes(sized(4096))).toBe(4096);
    expect(weighContext(sized(4096), false)).toEqual({ ok: true });
    expect(weighContext(sized(4097), false)).toEqual({ ok: false, bytes: 4097, max: 4096 });
    expect(weighContext(sized(20480), true)).toEqual({ ok: true });
    expect(weighContext(sized(20481), true)).toEqual({ ok: false, bytes: 20481, max: 20480 });
    // A 16 KiB config with the panel's other fields passes in a Dashboard panel, not in a core slot.
    const panel = { instance: "p_1", dashboard: "d_first", columns: 2, rows: "fit", config: { text: "é".repeat(8192) } };
    expect(weighContext(panel, true).ok).toBe(true);
    expect(weighContext(panel, false).ok).toBe(false);
    expect(contextBytes({ t: "é" })).toBe('{"t":""}'.length + 2);
    expect(contextBytes(undefined)).toBe(2);
  });

  it("finds anything that is not JSON too heavy, and says so in one line", () => {
    expect(contextBytes({ n: 1n })).toBe(Number.POSITIVE_INFINITY);
    expect(tooLargeText("Runs, lent by Runner", { bytes: 21_000, max: 20_480 })).toBe("Runs, lent by Runner: not started. What it is given is too large (20.6 KB; at most 20 KB).");
    expect(tooLargeText("Runs", { bytes: Number.POSITIVE_INFINITY, max: 4096 })).toBe("Runs: not started. What it is given is not plain data.");
  });
});

describe("a ui-tabs key event", () => {
  /** A stand-in for an element: its own `data-key` and parent, as `closest` walks them. */
  interface FakeNode {
    parent: FakeNode | null;
    getAttribute: (name: string) => string | null;
    dataset: { key?: string };
    closest: (selector: string) => FakeNode | null;
  }
  const node = (key: string | null, parent: FakeNode | null = null): FakeNode => {
    const n: FakeNode = {
      parent,
      getAttribute: (name) => (name === "data-key" ? key : null),
      dataset: key === null ? {} : { key },
      closest(selector) {
        if (selector !== "[data-key]") return null;
        for (let at: FakeNode | null = n; at; at = at.parent) if (at.getAttribute("data-key") !== null) return at;
        return null;
      },
    };
    return n;
  };
  const stripOf = (...inside: unknown[]) => ({ contains: (x: unknown) => inside.includes(x) }) as unknown as Element;

  it("names the tab the keys were pressed on, from its button inside it", () => {
    const tab = node("d_2");
    const button = node(null, tab);
    expect(focusedTabOf(stripOf(tab, button), button as unknown as EventTarget)).toEqual({ key: "d_2" });
  });

  it("names none for focus on no tab, or a key found outside the strip", () => {
    const outside = node("row_1");
    const button = node(null, outside);
    expect(focusedTabOf(stripOf(button), button as unknown as EventTarget)).toEqual({});
    expect(focusedTabOf(stripOf(), null)).toEqual({});
    expect(focusedTabOf(stripOf(), {} as EventTarget)).toEqual({});
  });
});

describe("ui-panel in the tree", () => {
  it("takes children and its props anywhere, and refuses an unknown prop", () => {
    const tree = new ViewTree();
    const panel = { id: "p", kind: "element", tag: "ui-panel", props: { label: "Runs", lent: true }, events: [], children: [{ id: "t", kind: "text", data: "Runs" }] };
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: panel }])).toEqual([]);
    expect(tree.apply([{ op: "prop", id: "p", name: "missing", value: true }])).toEqual([]);
    expect(tree.apply([{ op: "prop", id: "p", name: "padding", value: 3 }])[0]).toMatchObject({ code: "bad-prop" });
  });
});

describe("the layout-dashboard icon", () => {
  it("is drawn, not the placeholder", () => {
    expect(iconFor("layout-dashboard")).not.toBe(iconFor("no-such-icon"));
  });
});

describe("focus given back after a keyboard drop", () => {
  function env() {
    const state = { lost: false, onChange: null as (() => void) | null, onPress: null as (() => void) | null, expire: null as (() => void) | null, stopped: 0 };
    const fake: FocusBackEnv = {
      lost: () => state.lost,
      observe: (_root, fn) => { state.onChange = fn; return () => { state.stopped += 1; }; },
      onPress: (fn) => { state.onPress = fn; return () => { state.stopped += 1; }; },
      later: (fn, ms) => { expect(ms).toBe(FOCUS_BACK_MS); state.expire = fn; return () => { state.stopped += 1; }; },
      soon: (fn) => { fn(); },
    };
    return { state, fake };
  }
  const grid = {} as Element;

  it("focuses the grip when the view's redraw left focus on the page, and leaves it where the person put it", () => {
    const { state, fake } = env();
    let focused = 0;
    watchFocusBack(grid, () => ({ focus: () => { focused += 1; } }), fake);
    state.onChange?.();
    expect(focused).toBe(0);
    state.lost = true;
    state.onChange?.();
    expect(focused).toBe(1);
  });

  it("stops at the first pointer press, or after its time, and on its stop", () => {
    for (const end of ["press", "expire", "stop"] as const) {
      const { state, fake } = env();
      let focused = 0;
      const stop = watchFocusBack(grid, () => ({ focus: () => { focused += 1; } }), fake);
      if (end === "press") state.onPress?.();
      else if (end === "expire") state.expire?.();
      else stop();
      expect(state.stopped).toBe(3);
      state.lost = true;
      state.onChange?.();
      expect(focused).toBe(0);
      stop();
      expect(state.stopped).toBe(3);
    }
  });
});
