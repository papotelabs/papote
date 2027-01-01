// @vitest-environment jsdom
// What the library's fields keep under `keep` (useKept.ts): a text area's dragged height, the text
// half typed in a tag input, a path field and a number field; a file dialog's folder. And what is
// kept on this machine without a name (state/kept.ts): the file dialog's Show hidden files, the
// sketch's tool and colour. With no name, a field keeps nothing.

import type { FsListResult } from "@bindings/FsListResult";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { SketchModal } from "../src/ui/lib/capture/SketchModal";
import { TextArea } from "../src/ui/lib/fields";
import { BrowseError } from "../src/ui/lib/fileBrowse";
import { FileDialog } from "../src/ui/lib/FileDialog";
import { readHeight } from "../src/ui/lib/keptHeight";
import { NumberField } from "../src/ui/lib/NumberField";
import { PathField } from "../src/ui/lib/PathField";
import { TagInput } from "../src/ui/lib/TagInput";
import { keptKeys } from "./keptLayout";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  HTMLCanvasElement.prototype.getContext = (() => null) as HTMLCanvasElement["getContext"];
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw(part: () => JSX.Element): HTMLElement {
  dispose?.();
  document.body.innerHTML = "";
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(part, host);
  return host;
}

/** Types `text` in `el` as the person does. */
function type(el: HTMLInputElement | HTMLTextAreaElement | null, text: string): void {
  if (!el) throw new Error("no field");
  el.value = text;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

const HOME = String.raw`C:\Users\me`;
const FOLDERS = new Map<string, string | null>([["", null], ["C:\\", ""], [HOME, "C:\\"]]);
const browser = {
  scoped: false,
  list: (path: string): Promise<FsListResult> => {
    const parent = FOLDERS.get(path);
    return parent === undefined ? Promise.reject(new BrowseError("not-found", "gone")) : Promise.resolve({ path, parent, entries: [], more: 0, access: "write" });
  },
  stat: () => Promise.reject(new BrowseError(null, "no stat")),
};

describe("a text area's height", () => {
  const area = (keep?: string) => draw(() => createComponent(TextArea, { label: "Notes", value: "", keep })).querySelector("textarea");

  it("is kept when the person's drag ends, and put back when drawn again", () => {
    const el = area("notes");
    if (!el) throw new Error("no area");
    el.style.height = "180.4px";
    el.dispatchEvent(new PointerEvent("pointerup"));
    expect(keptKeys()).toEqual(["papote.ui.element:notes#height"]);
    expect(area("notes")?.style.height).toBe("180px");
  });

  it("is not kept with no name, nor read back out of bounds", () => {
    const el = area();
    if (el) el.style.height = "180px";
    el?.dispatchEvent(new PointerEvent("pointerup"));
    expect(keptKeys()).toEqual([]);
    expect(area()?.style.height).toBe("");
    expect([readHeight(120), readHeight(0), readHeight(1.5), readHeight(20_000)]).toEqual([120, undefined, undefined, undefined]);
  });
});

describe("text typed and not committed", () => {
  it("in a tag input is kept until it becomes a tag", () => {
    const onChange = vi.fn();
    const tags = (keep?: string) => draw(() => createComponent(TagInput, { label: "Tags", value: [], maxTags: 5, keep, onChange })).querySelector("input");
    type(tags("labels"), "half");
    expect(keptKeys()).toEqual(["papote.ui.element:labels#draft"]);
    const field = tags("labels");
    expect(field?.value).toBe("half");
    field?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(onChange).toHaveBeenCalledWith(["half"]);
    expect(keptKeys()).toEqual([]);
    type(tags(), "lost");
    expect(keptKeys()).toEqual([]);
    expect(tags()?.value).toBe("");
  });

  it("in a path field is kept, and its dialog's folder too", async () => {
    const field = (keep?: string) => draw(() => createComponent(PathField, { label: "Folder", mode: "folder", browser, value: "", keep })).querySelector("input");
    type(field("out"), String.raw`C:\half`);
    expect(keptKeys()).toEqual(["papote.ui.element:out#draft"]);
    expect(field("out")?.value).toBe(String.raw`C:\half`);
    type(field(), "lost");
    expect(field()?.value).toBe("");
    // The dialog opens at the folder last browsed to, before its start.
    const dialog = (start?: string) => draw(() => createComponent(FileDialog, { open: true, mode: "folder", browser, start, keep: "pick", onChoose: () => undefined, onClose: () => undefined }));
    const path = () => document.body.querySelector<HTMLInputElement>('[data-part="file-dialog-path"]')?.value;
    dialog(HOME);
    await vi.waitFor(() => { expect(path()).toBe(HOME); });
    dialog("C:\\");
    await vi.waitFor(() => { expect(path()).toBe(HOME); });
  });

  it("in a number field is kept until committed", () => {
    const onChange = vi.fn();
    const number = (keep?: string) => draw(() => createComponent(NumberField, { label: "Size", value: 3, keep, onChange })).querySelector("input");
    type(number("size"), "4.5");
    expect(keptKeys()).toEqual(["papote.ui.element:size#draft"]);
    const field = number("size");
    expect(field?.value).toBe("4.5");
    field?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(onChange).toHaveBeenCalledWith(4.5);
    expect(keptKeys()).toEqual([]);
    type(number(), "9");
    expect(number()?.value).toBe("3");
  });
});

describe("preferences of this machine", () => {
  const stored = () => Object.keys(localStorage).filter((k) => k.startsWith("papote.ui.lib.")).sort();

  it("keep the file dialog's Show hidden files", async () => {
    const dialog = () => draw(() => createComponent(FileDialog, { open: true, mode: "folder", browser, start: HOME, onChoose: () => undefined, onClose: () => undefined }));
    dialog();
    const box = () => document.body.querySelector<HTMLInputElement>('[data-action="file-dialog-hidden"]') ?? document.body.querySelector<HTMLInputElement>('[data-action="file-dialog-hidden"] input');
    await vi.waitFor(() => { expect(box()).not.toBeNull(); });
    box()?.click();
    expect(stored()).toEqual(["papote.ui.lib.fileDialog.hidden"]);
    dialog();
    await vi.waitFor(() => { expect(box()?.checked).toBe(true); });
  });

  it("keep the sketch's tool and colour", () => {
    const sketch = () => draw(() => createComponent(SketchModal, {
      picture: document.createElement("canvas"), density: 1, copy: () => Promise.resolve(), onCopyFailed: () => undefined, onDone: () => undefined, onCancel: () => undefined,
    }));
    let host = sketch();
    // The canvas carries the tool in use too: the buttons are the ones pressed.
    host.querySelector<HTMLElement>("button[data-tool=arrow]")?.click();
    host.querySelector<HTMLElement>("button[data-pen=blue]")?.click();
    expect(stored()).toEqual(["papote.ui.lib.sketch.pen", "papote.ui.lib.sketch.tool"]);
    host = sketch();
    expect(host.querySelector("button[data-tool=arrow]")?.getAttribute("aria-pressed")).toBe("true");
    expect(host.querySelector("button[data-pen=blue]")?.getAttribute("aria-pressed")).toBe("true");
  });
});
