// @vitest-environment jsdom
// Where the folder picker opens and what its footer says (ui/lib/FileDialog.tsx, state/fs.ts): at
// its value, else at the first of `start` that lists (the folder last chosen, then the home
// folder), else at the top; one footer line with a plainly named checkbox for hidden entries and a
// count of what the folder holds, in the picked kind's words.

import type { FsEntry } from "@bindings/FsEntry";
import type { FsListResult } from "@bindings/FsListResult";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({ general: null as { defaultNewWorkspacesFolder: string | null } | null }));
vi.mock("../src/state/generalSettings", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/generalSettings")>()),
  generalView: () => h.general,
}));

const { PICKER_FOLDER_KEY, homeFolderOf, pickerStarts, rememberPickedFolder } = await import("../src/state/fs");
const { BrowseError } = await import("../src/ui/lib/fileBrowse");
const { FileDialog } = await import("../src/ui/lib/FileDialog");
const { countsText, startsOf } = await import("../src/ui/lib/fileDialogWords");

const HOME = String.raw`C:\Users\me`;
const folder = (name: string): FsEntry => ({ name, kind: "folder" });
const FOLDERS = new Map<string, { parent: string | null; entries: FsEntry[] }>([
  ["", { parent: null, entries: [folder("C:\\")] }],
  [HOME, { parent: "C:\\", entries: [folder("Documents"), folder("Papote"), { name: "notes.txt", kind: "file" }] }],
  [`${HOME}\\Papote`, { parent: HOME, entries: [folder("garden")] }],
]);
const list = vi.fn((path: string): Promise<FsListResult> => {
  if (path.endsWith(".txt")) return Promise.reject(new BrowseError("not-a-folder", "a file"));
  const found = FOLDERS.get(path);
  if (!found) return Promise.reject(new BrowseError("not-found", "gone"));
  return Promise.resolve({ path, parent: found.parent, entries: found.entries, more: 0, access: "write" });
});
const browser = { scoped: false, list, stat: () => Promise.reject(new BrowseError(null, "no stat")) };

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; list.mockClear(); window.localStorage.clear(); h.general = null; });

const part = (name: string) => document.body.querySelector<HTMLElement>(`[data-part="file-dialog-${name}"]`);
/** The dialog open with these, once it shows the folder `at`. */
async function open(props: { mode?: "folder" | "file"; value?: string; start?: string | readonly string[]; notFound?: string }, at: string): Promise<void> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(FileDialog, { open: true, mode: "folder", browser, onChoose: () => undefined, onClose: () => undefined, ...props }), host);
  await vi.waitFor(() => {
    expect((part("path") as HTMLInputElement | null)?.value).toBe(at);
    expect(document.body.querySelector("[role=listbox]")).not.toBeNull();
  });
}

describe("where the folder picker opens", () => {
  it("is the first of `start` that lists: a folder that is gone is passed over", async () => {
    await open({ start: [String.raw`D:\gone`, HOME] }, HOME);
    expect(list.mock.calls.map((c) => c[0]).filter((p) => p !== "")).toEqual([String.raw`D:\gone`, HOME]);
    expect(part("error")).toBeNull();
  });

  it("is its value before any start, and the top when nothing lists", async () => {
    await open({ value: `${HOME}\\Papote`, start: HOME }, `${HOME}\\Papote`);
    dispose?.();
    document.body.innerHTML = "";
    await open({ start: [String.raw`D:\gone`] }, "");
    // The drives' level has nothing to count.
    expect(part("status")?.textContent).toBe("");
  });

  it("passes over a start that has become a file for the next one; one start alone that is a file opens its folder", async () => {
    await open({ start: [`${HOME}\\notes.txt`, `${HOME}\\Papote`] }, `${HOME}\\Papote`);
    expect(document.body.querySelector('[aria-selected="true"]')).toBeNull();
    dispose?.();
    document.body.innerHTML = "";
    await open({ start: `${HOME}\\notes.txt` }, HOME);
    await vi.waitFor(() => { expect(document.body.querySelector('[aria-selected="true"]')?.textContent).toContain("notes.txt"); });
  });

  it("opens a value that is a file in its folder, the file highlighted, before any start", async () => {
    await open({ value: `${HOME}\\notes.txt`, start: `${HOME}\\Papote` }, HOME);
    await vi.waitFor(() => { expect(document.body.querySelector('[aria-selected="true"]')?.textContent).toContain("notes.txt"); });
  });

  it("waits, loading, while where it opens is still being learned; then opens there, unless the person browsed meanwhile", async () => {
    const [pending, setPending] = createSignal(true);
    const [start, setStart] = createSignal<string[]>([]);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(FileDialog, {
      open: true, mode: "folder", browser, onChoose: () => undefined, onClose: () => undefined,
      get start() { return start(); },
      get startPending() { return pending(); },
    }), host);
    expect(document.body.querySelector("output")?.textContent).toContain("Loading");
    expect(list).not.toHaveBeenCalled();
    setStart([`${HOME}\\Papote`]);
    setPending(false);
    await vi.waitFor(() => { expect((part("path") as HTMLInputElement).value).toBe(`${HOME}\\Papote`); });
    expect(list.mock.calls.map((c) => c[0])).toEqual([`${HOME}\\Papote`]);
    dispose();
    // Browsed meanwhile: what the person went to stays.
    setPending(true);
    dispose = render(() => createComponent(FileDialog, {
      open: true, mode: "folder", browser, onChoose: () => undefined, onClose: () => undefined,
      get start() { return start(); },
      get startPending() { return pending(); },
    }), host);
    const field = part("path") as HTMLInputElement;
    field.value = HOME;
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await vi.waitFor(() => { expect(document.body.querySelector("[role=listbox]")).not.toBeNull(); });
    setPending(false);
    await Promise.resolve();
    expect((part("path") as HTMLInputElement).value).toBe(HOME);
    expect(list.mock.calls.map((c) => c[0]).at(-1)).toBe(HOME);
  });

  it("takes one start or several, the empty ones left out", () => {
    expect([undefined, "", "a", ["", "a", "b"]].map((s) => startsOf(s))).toEqual([[], [], ["a"], ["a", "b"]]);
  });
});

describe("the shell's own pickers", () => {
  it("start at the folder last chosen, then the home folder: the parent of the default folder for new workspaces", () => {
    expect(pickerStarts()).toEqual([]);
    h.general = { defaultNewWorkspacesFolder: "/home/me/Papote" };
    expect(pickerStarts()).toEqual(["/home/me"]);
    rememberPickedFolder(String.raw`D:\work`);
    expect(window.localStorage.getItem(PICKER_FOLDER_KEY)).toBe(String.raw`D:\work`);
    expect(pickerStarts()).toEqual([String.raw`D:\work`, "/home/me"]);
  });

  it("keep no blank or absurd path, and know no home folder without the setting", () => {
    rememberPickedFolder("   ");
    rememberPickedFolder("x".repeat(5000));
    expect(window.localStorage.getItem(PICKER_FOLDER_KEY)).toBeNull();
    window.localStorage.setItem(PICKER_FOLDER_KEY, "x".repeat(5000));
    expect(pickerStarts()).toEqual([]);
    expect([null, undefined, "", String.raw`C:\Users\me\Papote`].map(homeFolderOf)).toEqual([null, null, null, HOME]);
  });
});

describe("a typed path that does not exist", () => {
  async function typeGone(): Promise<string | null | undefined> {
    const field = part("path") as HTMLInputElement;
    field.value = String.raw`D:\gone`;
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await vi.waitFor(() => { expect(document.body.querySelector("[role=alert]")).not.toBeNull(); });
    return document.body.querySelector("[role=alert]")?.textContent;
  }

  it("is told in the library's words, or in the caller's own", async () => {
    await open({ start: HOME }, HOME);
    expect(await typeGone()).toBe("There is no folder at this path.");
    dispose?.();
    document.body.innerHTML = "";
    await open({ start: HOME, notFound: "Nothing to install there." }, HOME);
    expect(await typeGone()).toBe("Nothing to install there.");
  });
});

describe("the folder picker's footer", () => {
  it("is one line: a checkbox for hidden folders, the folders counted, then the buttons", async () => {
    await open({ start: HOME }, HOME);
    const hidden = document.body.querySelector<HTMLInputElement>('[data-action="file-dialog-hidden"]');
    expect(hidden?.type).toBe("checkbox");
    expect(hidden?.closest("label")?.textContent).toBe("Show hidden folders");
    const status = part("status");
    expect(status?.textContent).toBe("2 folders");
    expect(status?.parentElement?.contains(hidden ?? null)).toBe(true);
    expect(Array.from(status?.parentElement?.querySelectorAll("button") ?? [], (b) => b.textContent)).toEqual(["Cancel", "Choose"]);
  });

  it("names files too when a file is picked", async () => {
    await open({ mode: "file", start: HOME }, HOME);
    expect(document.body.querySelector('[data-action="file-dialog-hidden"]')?.closest("label")?.textContent).toBe("Show hidden files");
    expect(part("status")?.textContent).toBe("2 folders, 1 file");
  });

  it("counts only the kinds the folder has, and nothing at the top", () => {
    const entries = FOLDERS.get(HOME)?.entries ?? [];
    expect(countsText("", entries, "file")).toBe("");
    expect(countsText(HOME, entries, "folder")).toBe("2 folders");
    expect(countsText(HOME, [folder("a")], "any")).toBe("1 folder");
    expect(countsText(HOME, [{ name: "a.txt", kind: "file" }], "any")).toBe("1 file");
    expect(countsText(HOME, [{ name: "a.txt", kind: "file" }], "folder")).toBe("");
  });
});
