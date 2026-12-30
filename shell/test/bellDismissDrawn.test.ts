// @vitest-environment jsdom
// An entry's x in the bell's list (BellEntry.tsx, bellFocus.ts): named after its entry, with a
// tooltip, on every entry the folded ones included; a press removes that entry alone, opens
// nothing and leaves the dropdown open; the focus goes on to the neighbour's x (the next folded
// entry taking the row's place, else the next row, else the one before), the dropdown's next way
// on once none is left, never the page's body.

import type { NotificationParams } from "@bindings/NotificationParams";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const NOW = 1_763_300_000_000;
const fake = vi.hoisted(() => ({
  set: null as null | ((e: NotificationParams[]) => void),
  removed: [] as string[],
  opened: [] as string[],
}));
vi.mock("../src/state/notifications", async (importOriginal) => {
  const { createStore } = await import("solid-js/store");
  const [state, setState] = createStore({ status: "ready", error: null, more: false, loadingMore: false, entries: [] as NotificationParams[] });
  fake.set = (e) => { setState("entries", e); };
  return {
    ...(await importOriginal<object>()),
    bell: { state, markRead: () => Promise.resolve() },
    notificationClock: () => NOW,
    // As the bell: out of the list at once.
    dismissEntry: (n: { id: string }) => {
      fake.removed.push(n.id);
      setState("entries", (list) => list.filter((e) => e.id !== n.id));
    },
    openEntry: (n: { id: string }) => { fake.opened.push(n.id); },
  };
});
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  workspaces: { list: [{ slug: "dev", name: "Dev", plugins: [] }] },
}));

import { SEPARATOR, isSubmenu, providerOf, type MenuAction } from "../src/ui/lib/contextMenu";
import { BellList } from "../src/ui/frame/BellList";
import { focusAfterRemoval, neighbourOf } from "../src/ui/frame/bellFocus";

const at = (min: number) => NOW - min * 60_000;
const entry = (id: string, min: number, over: Partial<NotificationParams> = {}): NotificationParams => ({
  id, kind: "turn-finished", title: `Title ${id}`, at: at(min), read: false, workspace: "dev", ...over,
});

let dispose: (() => void) | undefined;
let done = 0;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  fake.removed.length = 0;
  fake.opened.length = 0;
  done = 0;
});

/** The list drawn in a dropdown (`data-overlay`) with a Close button, as Bell.tsx draws it. */
function draw(entries: NotificationParams[]): HTMLElement {
  fake.set?.(entries);
  const panel = document.createElement("section");
  panel.setAttribute("data-overlay", "");
  const close = document.createElement("button");
  close.dataset.action = "bell-close";
  const host = document.createElement("div");
  panel.append(close, host);
  document.body.append(panel);
  dispose = render(() => createComponent(BellList, { filter: "all", onFilter: () => undefined, workspace: "*", onWorkspace: () => undefined, onDone: () => { done += 1; } }), host);
  return panel;
}

const xOf = (root: ParentNode, id: string) => {
  const x = [...root.querySelectorAll<HTMLElement>("[data-entry]")].find((el) => el.dataset.entry === id)?.querySelector<HTMLButtonElement>("[data-action='entry-dismiss']");
  if (!x) throw new Error(`no x on ${id}`);
  return x;
};
const focusedEntry = () => document.activeElement?.closest<HTMLElement>("[data-entry]")?.dataset.entry;

describe("an entry's x", () => {
  it("names its entry, shows a tooltip, removes that entry alone and keeps the dropdown open", () => {
    const panel = draw([entry("n_3", 1, { conversation: "c_3" }), entry("n_2", 2, { conversation: "c_2" }), entry("n_1", 3, { conversation: "c_1" })]);
    const x = xOf(panel, "n_2");
    expect(x.getAttribute("aria-label")).toBe("Remove from notifications: Title n_2");
    expect(x.title).toBe("Remove");
    x.focus();
    x.click();
    expect(fake.removed).toEqual(["n_2"]);
    expect(fake.opened).toEqual([]);
    expect(done).toBe(0);
    expect(panel.querySelector("[data-entry='n_2']")).toBeNull();
    // The focus goes on to the next row's x.
    expect(focusedEntry()).toBe("n_1");
    expect(document.activeElement?.getAttribute("data-action")).toBe("entry-dismiss");
    // The last row: to the one before.
    xOf(panel, "n_1").click();
    expect(focusedEntry()).toBe("n_3");
    // None left: the dropdown's Close.
    xOf(panel, "n_3").click();
    expect(document.activeElement?.getAttribute("data-action")).toBe("bell-close");
  });

  it("on a row with earlier entries: the next one takes its place, its fold kept open, and gets the focus", () => {
    const about = { conversation: "c_1" };
    const panel = draw([entry("n_3", 1, about), entry("n_2", 2, about), entry("n_1", 3, about)]);
    expect(panel.querySelector("[data-action='entry-earlier']")?.textContent).toBe("+ 2 earlier from this conversation");
    panel.querySelector<HTMLButtonElement>("[data-action='entry-earlier']")?.click();
    // Every folded entry has its own x.
    expect(xOf(panel, "n_1")).toBeTruthy();
    xOf(panel, "n_3").click();
    expect(fake.removed).toEqual(["n_3"]);
    expect(focusedEntry()).toBe("n_2");
    // n_2 heads the row now, its fold still open on n_1.
    expect(panel.querySelector("[data-action='entry-earlier']")?.textContent).toBe("Hide earlier");
    expect(panel.querySelector("[data-entry='n_1']")).not.toBeNull();
    // A folded one removed: the one before it (the row's head) takes the focus.
    xOf(panel, "n_1").click();
    expect(focusedEntry()).toBe("n_2");
    expect(panel.querySelector("[data-action='entry-earlier']")).toBeNull();
  });

  it("does not collide with the unread dot: both are in the row, the x first", () => {
    const panel = draw([entry("n_1", 1)]);
    const row = panel.querySelector("[data-entry='n_1']");
    const parts = [...(row?.children ?? [])].map((el) => el.getAttribute("data-action") ?? el.className);
    const x = parts.indexOf("entry-dismiss");
    expect(x).toBeGreaterThan(-1);
    expect(parts.slice(x + 1).some((c) => c.includes("rounded-[50%] bg-accent"))).toBe(true);
  });
});

describe("an entry's right-click menu", () => {
  it("removes it as its x does, opens it as its row does, and the row press closes the dropdown", () => {
    const panel = draw([entry("n_2", 1, { conversation: "c_2" }), entry("n_1", 2, { conversation: "c_1" })]);
    const menu = (id: string) => {
      const row = panel.querySelector(`[data-entry='${id}']`);
      if (!row) throw new Error(`no row ${id}`);
      return providerOf(row)?.({ target: row, via: "mouse", at: { x: 0, y: 0 }, selection: "" }) ?? [];
    };
    const run = (id: string, item: string) => {
      const found = menu(id).find((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.id === item);
      found?.run();
    };
    run("n_2", "entry-dismiss");
    expect(fake.removed).toEqual(["n_2"]);
    expect(focusedEntry()).toBe("n_1");
    run("n_1", "entry-open");
    expect(fake.opened).toEqual(["n_1"]);
    expect(done).toBe(1);
    panel.querySelector<HTMLButtonElement>("[data-entry='n_1'] [data-action='entry-row']")?.click();
    expect(fake.opened).toEqual(["n_1", "n_1"]);
    expect(done).toBe(2);
  });
});

describe("bellFocus", () => {
  it("knows no neighbour of an entry not drawn, and falls back to Show older before Close", () => {
    const root = document.createElement("div");
    root.innerHTML = "<button data-action='bell-close'></button><button data-action='bell-older'></button>";
    document.body.append(root);
    expect(neighbourOf(root, "n_9", undefined)).toBeNull();
    expect(neighbourOf(root, "n_9", "n_8")).toBe("n_8");
    focusAfterRemoval(root, "n_gone");
    expect(document.activeElement?.getAttribute("data-action")).toBe("bell-older");
  });
});
