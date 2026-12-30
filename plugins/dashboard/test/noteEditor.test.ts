// A Note's editors against a stand-in shell and backend (views/note.ts): the focus given back to
// the pencil when the person closes one, and the size said only near the config limit.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

const AUTO = { prompt: "Recap the news.", agent: "assistant", trigger: { kind: "manual" } };

let shell: FakeShell;
let backend: FakeBackend;

const note = (config: Record<string, unknown>): PanelData => ({ id: "p_n", plugin: "dashboard", panel: "note", title: "Markets", width: 2, height: "fit", column: 1, row: 1, config });
const dash = (config: Record<string, unknown>): DashboardData[] => [{ id: "d_1", name: "Today", icon: "kanban", panels: [note(config)] }];

async function start(config: Record<string, unknown>, maxConfigKB = 16): Promise<void> {
  backend = new FakeBackend(dash(config));
  backend.limits.maxConfigKB = maxConfigKB;
  shell = new FakeShell(backend.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const act = async (n: Node, name = "press", payload: unknown = null) => {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
};
const button = (words: string) => shell.buttons(words)[0] as Node;
/** The note's pencil and whether it was inserted to take the focus. */
const pencil = (words = "Edit text") => button(words);
const focusing = (words?: string) => pencil(words).props.autoFocus === true;
/** The note's body, which hears the focus come in and go out. */
const body = () => shell.all("ui-stack").find((n) => n.events.includes("blur")) as Node;
/** The person's focus goes into the editor (its title field takes it as it opens). */
const into = () => act(body(), "focus");
const escape = () => act(body(), "key", { name: "Escape", mods: { ctrl: false, shift: false, alt: false, meta: false } });
const type = (label: string, value: string, seq = 1) => shell.post({ t: "event", node: shell.one("ui-text-area", { label }).id, name: "input", payload: { value }, seq });

/** A change made elsewhere, heard by the page. */
async function elsewhere(config: Record<string, unknown>): Promise<void> {
  backend.dashboards = dash(config);
  backend.version += 1;
  shell.viewEvent("changed", { version: backend.v });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

beforeEach(() => {
  vi.useRealTimers();
});

describe("closing a Note's editor", () => {
  it("gives the focus to the pencil after Escape, Cancel or Save, never on the first draw nor on a change made elsewhere", async () => {
    await start({ text: "# Hi" });
    expect(focusing()).toBe(false);
    await elsewhere({ text: "# Hello" });
    expect(focusing()).toBe(false);

    for (const close of [escape, () => act(button("Cancel")), () => act(button("Save"))]) {
      const before = pencil().id;
      await act(pencil());
      await into();
      await close();
      expect(shell.all("ui-text-area")).toHaveLength(0);
      expect(pencil().id).not.toBe(before);
      expect(focusing()).toBe(true);
    }
    expect(backend.dashboards[0]?.panels[0]?.config).toEqual({ text: "# Hello" });
  });

  it("does so for an empty note opened by its Write button, and for an automated note's form", async () => {
    await start({});
    await act(shell.byText("ui-button", "Write the note"));
    await into();
    await escape();
    expect(focusing()).toBe(true);

    await elsewhere({ automation: AUTO });
    expect(focusing("Edit automation")).toBe(false);
    await act(pencil("Edit automation"));
    await into();
    await act(button("Cancel"));
    expect(focusing("Edit automation")).toBe(true);
  });

  it("leaves the focus where it is when the person moved elsewhere before the save ended", async () => {
    await start({ text: "# Hi" });
    let release = () => {};
    const held = new Promise<void>((r) => {
      release = r;
    });
    const save = shell.handlers["dashboard.save"];
    if (!save) throw new Error("no dashboard.save");
    shell.handlers["dashboard.save"] = async (a) => {
      await held;
      return save(a);
    };
    const kept = pencil().id;
    await act(pencil());
    await into();
    shell.holdCalls(true);
    await act(button("Save"));
    await act(body(), "blur");
    release();
    await shell.settle();
    shell.holdCalls(false);
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-text-area")).toHaveLength(0);
    expect(pencil().id).toBe(kept);
    expect(focusing()).toBe(false);
  });
});

describe("the text editor's size", () => {
  it("says only Esc cancels until the config is at 80% of the limit, then its size as Save counts it", async () => {
    // 1 kB at most; the config's other values count too.
    await start({ text: "Hi", other: "y".repeat(500) }, 1);
    await act(pencil());
    expect(shell.text()).toContain("Esc cancels");
    expect(shell.text()).not.toMatch(/ of 1\sKB/);
    type("Text, in Markdown", "x".repeat(400));
    await shell.settle();
    expect(shell.text()).toMatch(/9\d\d\sB of 1\sKB · Esc cancels/);
    type("Text, in Markdown", "x".repeat(600), 2);
    await shell.settle();
    const said = /(\S+\s\S+) of 1\sKB · Esc cancels/.exec(shell.text())?.[1];
    await act(button("Save"));
    expect(shell.told("danger")).toEqual([expect.stringContaining(`the note is ${said}, and a panel keeps 1`)]);
    type("Text, in Markdown", "x", 3);
    await shell.settle();
    expect(shell.text()).toContain("Esc cancels");
    expect(shell.text()).not.toMatch(/ of 1\sKB/);
  });
});
