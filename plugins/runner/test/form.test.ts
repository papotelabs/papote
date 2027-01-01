// The Runner tab's form (views/form.ts, as views/tab.ts places it) against a stand-in shell and
// backend: its fields in a scroll box over a footer that stays (the message, then Cancel and Save),
// the required fields saying what to enter, and the form alone on the page at the compact size,
// keeping what was typed when the layout changes.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, type FakeScript } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;

const dev: FakeScript = { name: "dev", command: "pnpm dev", cwd: "web" };

async function start(b = new FakeBackend([dev]), size = "wide"): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init({}, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The window takes another size: the shell sends `init` again. */
async function resize(size: string): Promise<void> {
  shell.init({}, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function newScript(): Promise<void> {
  const bar = shell.find("ui-page-toolbar", (b) => ((b.props.items ?? []) as { label: string }[]).some((i) => i.label === "New script"));
  await send(bar, "press", { key: ((bar.props.items ?? []) as { key: string; label: string }[]).find((i) => i.label === "New script")?.key });
}

const field = (label: string): Node => shell.find("ui-text-field", (n) => n.props.label === label);
const button = (text: string): Node => shell.byText("ui-button", text);
const node = (id: string | undefined): Node => shell.nodes.get(id ?? "") as Node;
const parentOf = (n: Node): Node => [...shell.nodes.values()].find((p) => p.children.includes(n.id)) as Node;
const errorOf = (label: string): unknown => field(label).props.error ?? null;
const saves = () => shell.calls.filter((c) => c.handler === "save");

/** The form's own stack: the parent of its scroll box. */
const form = (): Node => parentOf(shell.one("ui-scroll", { label: "Fields of the script" }));

// Settled, so what the view writes as it is disposed lands in its own shell, not the next test's.
afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the form's shape", () => {
  it("scrolls its fields over a footer that stays: the message, then Cancel and Save at the end", async () => {
    await start();
    await newScript();
    const parts = form().children.map((c) => node(c).tag);
    expect(parts).toEqual(["ui-page-header", "ui-scroll", "ui-divider", "ui-row", "ui-row"]);
    expect(form().props.gap).toBe(0);
    // Every field is in the scroll box; the buttons are not.
    const fields = [...shell.walk(shell.one("ui-scroll", { label: "Fields of the script" }).id)].map((n) => n.tag);
    expect(fields.filter((t) => t === "ui-text-field")).toHaveLength(3);
    expect(fields).toEqual(expect.arrayContaining(["ui-checkbox", "ui-kv-editor"]));
    expect(fields).not.toContain("ui-button");
    const footer = node(form().children.at(-1));
    expect(footer.props.justify).toBe("end");
    expect(footer.children.map((c) => shell.textOf(node(c)))).toEqual(["Cancel", "Save"]);
    expect([button("Cancel").props.emphasis, button("Save").props.tone]).toEqual(["low", "primary"]);
    // Beside the list it is the region's own column, where its scroll box takes the room left.
    expect(parentOf(parentOf(form())).tag).toBe("ui-splitter");
    expect(shell.all("ui-scroll").filter((s) => [...shell.walk(s.id)].some((n) => n.id === form().id))).toEqual([]);
  });

  it("shows a refusal above the buttons, outside the scroll box", async () => {
    await start();
    await newScript();
    await send(field("Name"), "input", { value: "DEV" });
    await send(field("Command"), "input", { value: "x" });
    await send(button("Save"));
    const host = node(form().children.at(-2));
    expect(shell.textOf(host)).toContain("The script was not saved: a script already has that name");
    expect(shell.text(shell.one("ui-scroll", { label: "Fields of the script" }))).not.toContain("was not saved");
  });
});

describe("the required fields", () => {
  it("say what to enter when Save finds them empty, and stop once typed in", async () => {
    await start();
    await newScript();
    expect(String(field("Name").props.hint)).toMatch(/^Required\. /);
    expect(String(field("Command").props.hint)).toMatch(/^Required\. /);
    expect(String(field("Folder").props.hint)).not.toContain("Required");
    await send(button("Save"));
    expect([errorOf("Name"), errorOf("Command")]).toEqual(["Enter a name", "Enter the command to run"]);
    expect(saves()).toEqual([]);
    // Spaces alone are still empty; a letter is not.
    await send(field("Name"), "input", { value: "  " });
    expect(errorOf("Name")).toBe("Enter a name");
    await send(field("Name"), "input", { value: "docs" });
    expect([errorOf("Name"), errorOf("Command")]).toEqual([null, "Enter the command to run"]);
    await send(field("Command"), "submit");
    expect(saves()).toEqual([]);
    await send(field("Command"), "input", { value: "mkdocs serve" });
    expect(errorOf("Command")).toBeNull();
    await send(button("Save"));
    expect(saves().map((c) => c.args)).toEqual([{ name: "docs", command: "mkdocs serve", version: "1" }]);
  });
});

describe("the form alone", () => {
  it("is the page's own column at the compact size, under a way back to the list", async () => {
    await start(new FakeBackend([dev]), "compact");
    await newScript();
    expect(form().id).toBe(shell.nodes.get("~")?.children[0]);
    expect(shell.all("ui-splitter")).toEqual([]);
    expect(shell.all("ui-list")).toEqual([]);
    // All scripts is its first row; the fields' box is the only scroll box.
    expect(shell.textOf(node(form().children[0]))).toBe("All scripts");
    expect(shell.all("ui-scroll")).toHaveLength(1);
    await send(button("All scripts"));
    expect(shell.all("ui-text-field")).toEqual([]);
    expect(shell.all("ui-list")).toHaveLength(1);
  });

  it("has no way back when there is no list yet", async () => {
    await start(new FakeBackend([]));
    await send(button("New script"));
    expect(form().id).toBe(shell.nodes.get("~")?.children[0]);
    expect(shell.all("ui-button").map((b) => shell.textOf(b))).toEqual(["Cancel", "Save"]);
  });

  it("keeps what was typed, and what the fields say, when the layout changes", async () => {
    await start();
    await newScript();
    await send(field("Name"), "input", { value: "docs" });
    await send(shell.one("ui-kv-editor"), "change", { entries: [{ name: "A", value: "1" }] });
    await send(button("Save"));
    expect(errorOf("Command")).toBe("Enter the command to run");
    await resize("compact");
    expect(form().id).toBe(shell.nodes.get("~")?.children[0]);
    expect([field("Name").props.value, errorOf("Name"), errorOf("Command")]).toEqual(["docs", null, "Enter the command to run"]);
    expect(shell.one("ui-kv-editor").props.entries).toEqual([{ name: "A", value: "1" }]);
    await send(field("Command"), "input", { value: "mkdocs serve" });
    await resize("wide");
    expect(parentOf(parentOf(form())).tag).toBe("ui-splitter");
    expect([field("Name").props.value, field("Command").props.value, errorOf("Command")]).toEqual(["docs", "mkdocs serve", null]);
    // A refusal said above the buttons stays said too.
    await send(field("Name"), "input", { value: "DEV" });
    await send(button("Save"));
    await resize("compact");
    expect(shell.textOf(node(form().children.at(-2)))).toContain("The script was not saved: a script already has that name");
    await send(field("Name"), "input", { value: "docs" });
    await send(button("Save"));
    expect(saves().at(-1)?.args).toEqual({ name: "docs", command: "mkdocs serve", env: { A: "1" }, version: "1" });
  });
});
