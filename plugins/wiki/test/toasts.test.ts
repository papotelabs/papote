// A page name that is long is cut in what the tab says (a toast, a field's error, a dialog's title);
// what it sends to the backend stays whole.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

const LONG = "L".repeat(150);
const SHORT = `${"L".repeat(40)}…`;

let shell: FakeShell;
let backend: FakeBackend;

async function start(b: FakeBackend, path: string[] = []): Promise<void> {
  backend = b;
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, "wide", {});
  await shell.settle();
}

async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
}

async function type(label: string, value: string): Promise<void> {
  const field = shell.all("ui-text-field", { label }).concat(shell.all("ui-text-area", { label }));
  expect(field).toHaveLength(1);
  await act(field[0] as Node, "input", { value });
}

/** No toast shows the long name whole. */
function noWholeName(): void {
  for (const text of shell.told()) expect(text).not.toContain(LONG);
}

beforeEach(() => {
  vi.useRealTimers();
});

describe("a name of 150 characters", () => {
  it("is sent whole when a page is created", async () => {
    await start(new FakeBackend());
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await type("Name", `  ${LONG}  `);
    await act(shell.one("ui-form-dialog"), "submit");
    expect(backend.docs.map((d) => d.name)).toEqual([LONG]);
    expect(shell.told()).toEqual(["Page created"]);
  });

  it("is cut in the error of a name another page has", async () => {
    const b = new FakeBackend();
    b.add(LONG, { id: "d1" });
    await start(b);
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await type("Name", LONG.toLowerCase());
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("Name")).toBe(`A page named “${SHORT}” already exists: enter another name.`);
    expect(shell.toasts()).toEqual([]);
  });

  it("is cut when a page is deleted, in its dialog and its toast", async () => {
    const b = new FakeBackend();
    b.add(LONG, { id: "d1" });
    await start(b);
    await act(shell.one("ui-icon-button", { label: `Delete ${LONG}` }));
    expect(shell.one("ui-confirm").props.title).toBe(`Delete ${SHORT}?`);
    await act(shell.one("ui-confirm"), "confirm");
    expect(backend.docs).toEqual([]);
    expect(shell.told("success")).toEqual([`${SHORT} deleted`]);
    expect(shell.text()).not.toContain(LONG);
    noWholeName();
  });

  it("is never told whole when its settings are saved", async () => {
    const b = new FakeBackend();
    b.add(LONG, { id: "d1" });
    await start(b, ["d1"]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "settings" });
    const renamed = "M".repeat(150);
    await type("Name", renamed);
    await act(shell.one("ui-form-dialog"), "submit");
    expect(backend.docs[0]?.name).toBe(renamed);
    noWholeName();
    for (const text of shell.told()) expect(text).not.toContain(renamed);
  });

  it("is refused above 200 characters counted as the backend does", async () => {
    await start(new FakeBackend());
    await act(shell.one("ui-page-toolbar"), "press", { key: "new" });
    await type("Name", "😀".repeat(201));
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.fieldError("Name")).toBe("Enter a name of at most 200 characters.");
    expect(backend.docs).toHaveLength(0);

    // 200 code points are 400 UTF-16 units, and U+0085 and U+3000 are trimmed as Rust does.
    await type("Name", `\u0085${"😀".repeat(200)}\u3000`);
    await act(shell.one("ui-form-dialog"), "submit");
    expect(shell.told("danger")).toEqual([]);
    expect(backend.docs).toHaveLength(1);
  });
});
