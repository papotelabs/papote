// The tab view's start (views/tab.ts `onInit`) against an address that comes while it still waits:
// the start awaits the editor's options and more, then follows the address. A newer address that
// came meanwhile is the one shown in the end, not the init's.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const FILES = ["a.rs", "b.rs", "c.rs"];

let shell: FakeShell;
/** Lets the held `editor.options` answer go. */
let release: () => void = () => {};

const context = (path: string) => ({ tab: "files", path: [path], query: {} });
const editor = () => shell.find("ui-code-editor");

/** Runs out the view's chain of reads and checks. */
async function settled(): Promise<void> {
  for (let i = 0; i < 4; i++) await shell.settle();
}

/** A new view whose `editor.options` answer is held until `release`. */
async function load(): Promise<void> {
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  shell = new FakeShell({
    "tree.list": () => ({ path: "", entries: FILES.map((name) => ({ name, dir: false, size: 1 })) }),
    "file.info": ({ path }) => ({ path, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.options": () => held.then(() => ({})),
  });
  shell.install();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.resetModules();
  await import("../views/tab.ts");
}

afterEach(async () => {
  release();
  shell.post({ t: "dispose" });
  await shell.settle();
  vi.restoreAllMocks();
  expect(shell.refused).toEqual([]);
});

describe("an address that comes while the tab starts", () => {
  it("is the file shown once the start ends, not the init's", async () => {
    await load();
    shell.init(context("a.rs"));
    await settled();
    // The start waits on the options it asked for.
    expect(shell.calls.map((c) => c.handler)).toContain("editor.options");
    shell.post({ t: "context", context: context("b.rs") });
    await settled();
    release();
    await settled();
    expect(editor().props.doc).toBe("b.rs");
  });

  it("leaves an address that comes after the start to follow as before", async () => {
    await load();
    shell.init(context("a.rs"));
    release();
    await settled();
    expect(editor().props.doc).toBe("a.rs");
    shell.post({ t: "context", context: context("c.rs") });
    await settled();
    expect(editor().props.doc).toBe("c.rs");
  });
});
