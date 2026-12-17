// @vitest-environment jsdom
// The chips of files that are not images, drawn (ui/dock/DraftFileStrip.tsx, MessageFiles.tsx), the
// New conversation form's staged files (stagedFiles.ts) and the drop and paste of files
// (imageDrop.ts).

import type { Block } from "@bindings/Block";
import { createComponent, createRoot, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FILE_LIMITS, type DraftFile, type FileAdmit } from "../src/state/draftFiles";
import { DraftFileStrip } from "../src/ui/dock/DraftFileStrip";
import { MessageFiles, fileBlocks } from "../src/ui/dock/MessageFiles";
import { createImageDrop } from "../src/ui/dock/imageDrop";
import { createStagedFiles } from "../src/ui/dock/stagedFiles";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.restoreAllMocks(); });

function mount(fn: () => ReturnType<typeof createComponent>): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(fn, host);
  return host;
}

const file = (over: Partial<DraftFile> = {}): DraftFile => ({
  key: "file-1", state: "ready", name: "report.pdf", size: 2048, received: 2048, attachment: null, path: "docs/report.pdf", error: null, ...over,
});

describe("DraftFileStrip", () => {
  beforeEach(() => {
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => { cb(0); return 0; });
  });

  it("draws a chip per file with its name, size and place on hover", () => {
    const host = mount(() => createComponent(DraftFileStrip, { files: [file(), file({ key: "file-2", name: "b.txt", path: null, size: 10 })], onRemove: () => undefined }));
    const chips = host.querySelectorAll<HTMLElement>("[data-draft-file]");
    expect(chips).toHaveLength(2);
    expect(chips[0]?.textContent).toContain("report.pdf");
    expect(chips[0]?.title).toBe("docs/report.pdf");
    expect(chips[1]?.title).toBe("b.txt");
    expect(host.querySelector("ul")?.getAttribute("aria-label")).toBe("Attached files");
  });

  it("shows a progress bar for an uploading file, rounded to a percent", () => {
    const host = mount(() => createComponent(DraftFileStrip, { files: [file({ state: "uploading", received: 1, size: 3 })], onRemove: () => undefined }));
    const bar = host.querySelector('[role="progressbar"]');
    expect(bar?.getAttribute("aria-valuenow")).toBe("33");
    expect(bar?.getAttribute("aria-label")).toBe("Uploading report.pdf");
  });

  it("shows no progress bar for a ready file", () => {
    const host = mount(() => createComponent(DraftFileStrip, { files: [file()], onRemove: () => undefined }));
    expect(host.querySelector('[role="progressbar"]')).toBeNull();
  });

  it("says why a file failed, on the chip and on hover", () => {
    const host = mount(() => createComponent(DraftFileStrip, { files: [file({ state: "failed", error: "Disk full" })], onRemove: () => undefined }));
    const chip = host.querySelector<HTMLElement>("[data-draft-file]");
    expect(chip?.dataset.state).toBe("failed");
    expect(chip?.title).toBe("report.pdf: Disk full");
    expect(host.querySelector('[role="alert"]')?.textContent).toBe("Disk full");
  });

  it("removes a file by its key from the ✕, named for it", () => {
    const onRemove = vi.fn();
    const host = mount(() => createComponent(DraftFileStrip, { files: [file()], onRemove }));
    const button = host.querySelector<HTMLElement>("[data-action=remove-file]");
    expect(button?.getAttribute("aria-label")).toBe("Remove report.pdf");
    button?.click();
    expect(onRemove).toHaveBeenCalledWith("file-1");
  });

  it("puts the focus on the next ✕ once one is removed, else back in the message box", () => {
    const [files, setFiles] = createSignal([file(), file({ key: "file-2", name: "b.txt" })]);
    const focusBox = vi.fn();
    const host = mount(() => createComponent(DraftFileStrip, {
      get files() { return files(); },
      onRemove: (key: string) => { setFiles((l) => l.filter((f) => f.key !== key)); },
      focusBox,
    }));
    host.querySelectorAll<HTMLElement>("[data-action=remove-file]")[0]?.click();
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Remove b.txt");
    host.querySelector<HTMLElement>("[data-action=remove-file]")?.click();
    expect(focusBox).toHaveBeenCalledOnce();
  });

  it("focuses the composer's box by default when the last file is gone", () => {
    const [files, setFiles] = createSignal([file()]);
    const input = document.createElement("textarea");
    input.id = "composer-input";
    document.body.append(input);
    const host = mount(() => createComponent(DraftFileStrip, { get files() { return files(); }, onRemove: () => { setFiles([]); } }));
    host.querySelector<HTMLElement>("[data-action=remove-file]")?.click();
    expect(document.activeElement).toBe(input);
  });
});

describe("MessageFiles", () => {
  const blocks = [
    { type: "text", text: "see" },
    { type: "file", attachment: "a_1", name: "report.pdf", path: "docs/report.pdf", size: 2048 },
    { type: "file", attachment: "a_2", name: "b.txt", path: "b.txt", size: 0 },
  ] as unknown as Block[];

  it("keeps the file blocks of a message, in order", () => {
    expect(fileBlocks(blocks).map((b) => b.attachment)).toEqual(["a_1", "a_2"]);
    expect(fileBlocks([])).toEqual([]);
  });

  it("draws a chip per file block with its name and its place on hover", () => {
    const host = mount(() => createComponent(MessageFiles, { blocks }));
    const chips = host.querySelectorAll<HTMLElement>("[data-file]");
    expect(Array.from(chips).map((c) => c.dataset.file)).toEqual(["a_1", "a_2"]);
    expect(chips[0]?.textContent).toContain("report.pdf");
    expect(chips[0]?.title).toBe("docs/report.pdf");
    expect(host.querySelector("ul")?.getAttribute("aria-label")).toBe("Files");
  });
});

describe("createStagedFiles", () => {
  const ok: FileAdmit = { ok: true };
  const blob = (name: string, size = 3) => new File([new Uint8Array(size)], name);
  const staged = (admit: () => FileAdmit) => createRoot((d) => ({ ...createStagedFiles(admit), d }));

  it("holds the files it takes, as ready chips that wait", () => {
    const s = staged(() => ok);
    s.add([blob("a.txt"), blob("b.txt", 5)]);
    expect(s.shown().map((f) => [f.name, f.size, f.state, f.attachment])).toEqual([["a.txt", 3, "ready", null], ["b.txt", 5, "ready", null]]);
    expect(s.blobs()).toHaveLength(2);
    expect(s.notice()).toBeNull();
    s.d();
  });

  it("takes nothing, and says nothing, for an empty list", () => {
    const s = staged(() => ({ ok: false, reason: "no" }));
    s.add([]);
    expect(s.list()).toEqual([]);
    expect(s.notice()).toBeNull();
    s.d();
  });

  it("refuses files whole, with the reason, when the form cannot take them", () => {
    const s = staged(() => ({ ok: false, reason: "Files only in a workspace" }));
    s.add([blob("a.txt")]);
    expect(s.list()).toEqual([]);
    expect(s.notice()).toBe("Files only in a workspace");
    s.d();
  });

  it("refuses a file over the size limit, naming it, and keeps the others", () => {
    const s = staged(() => ok);
    const big = new File([], "huge.bin");
    Object.defineProperty(big, "size", { value: FILE_LIMITS.bytes + 1 });
    s.add([big, blob("a.txt")]);
    expect(s.shown().map((f) => f.name)).toEqual(["a.txt"]);
    expect(s.notice()).toContain("huge.bin");
    s.d();
  });

  it("takes no more than the count limit, and says so", () => {
    const s = staged(() => ok);
    s.add(Array.from({ length: FILE_LIMITS.count + 2 }, (_, i) => blob(`f${String(i)}.txt`)));
    expect(s.list()).toHaveLength(FILE_LIMITS.count);
    expect(s.notice()).toContain(String(FILE_LIMITS.count));
    s.d();
  });

  it("removes a file by its key", () => {
    const s = staged(() => ok);
    s.add([blob("a.txt"), blob("b.txt")]);
    const [first] = s.list();
    s.remove(first?.key ?? "");
    expect(s.shown().map((f) => f.name)).toEqual(["b.txt"]);
    s.remove("unknown");
    expect(s.list()).toHaveLength(1);
    s.d();
  });

  it("has no refusal while empty, and the admit's reason once files wait and the form changed", () => {
    let admit: FileAdmit = ok;
    const s = staged(() => admit);
    admit = { ok: false, reason: "Moved outside a workspace" };
    expect(s.refused()).toBeNull();
    admit = ok;
    s.add([blob("a.txt")]);
    expect(s.refused()).toBeNull();
    admit = { ok: false, reason: "Moved outside a workspace" };
    expect(s.refused()).toBe("Moved outside a workspace");
    s.d();
  });
});

describe("createImageDrop", () => {
  const drag = (type: string, types: string[], files: File[] = []) => {
    const e = new Event(type, { cancelable: true }) as unknown as DragEvent;
    Object.defineProperty(e, "dataTransfer", { value: { types, files } });
    return e;
  };

  it("lights the highlight while files are dragged over, across the children it crosses", () => {
    const drop = createRoot(() => createImageDrop(() => undefined, () => undefined));
    const enter = drag("dragenter", ["Files"]);
    drop.onDragEnter(enter);
    expect(enter.defaultPrevented).toBe(true);
    expect(drop.dragging()).toBe(true);
    drop.onDragEnter(drag("dragenter", ["Files"]));
    drop.onDragLeave(drag("dragleave", ["Files"]));
    expect(drop.dragging()).toBe(true);
    drop.onDragOver(drag("dragover", ["Files"]));
    expect(drop.dragging()).toBe(true);
    drop.onDragLeave(drag("dragleave", ["Files"]));
    expect(drop.dragging()).toBe(false);
    drop.onDragLeave(drag("dragleave", ["Files"]));
    expect(drop.dragging()).toBe(false);
  });

  it("ignores a drag of text or a link", () => {
    const drop = createRoot(() => createImageDrop(() => undefined, () => undefined));
    const e = drag("dragenter", ["text/plain"]);
    drop.onDragEnter(e);
    expect(e.defaultPrevented).toBe(false);
    expect(drop.dragging()).toBe(false);
  });

  it("hands the dropped files on and puts the highlight out", () => {
    const dropped = vi.fn();
    const drop = createRoot(() => createImageDrop(dropped, () => undefined));
    drop.onDragEnter(drag("dragenter", ["Files"]));
    const a = new File(["a"], "a.txt");
    const e = drag("drop", ["Files"], [a]);
    drop.onDrop(e);
    expect(e.defaultPrevented).toBe(true);
    expect(dropped).toHaveBeenCalledWith([a]);
    expect(drop.dragging()).toBe(false);
  });

  it("leaves a drop that carries no files alone", () => {
    const dropped = vi.fn();
    const drop = createRoot(() => createImageDrop(dropped, () => undefined));
    const e = drag("drop", ["text/plain"]);
    drop.onDrop(e);
    expect(e.defaultPrevented).toBe(false);
    expect(dropped).not.toHaveBeenCalled();
  });

  it("hands a pasted file on instead of pasting text", () => {
    const pasted = vi.fn();
    const drop = createRoot(() => createImageDrop(() => undefined, pasted));
    const a = new File(["a"], "a.txt", { type: "text/plain" });
    const e = new Event("paste", { cancelable: true }) as unknown as ClipboardEvent;
    Object.defineProperty(e, "clipboardData", { value: { files: [a], getData: () => "" } });
    drop.onPaste(e);
    expect(e.defaultPrevented).toBe(true);
    expect(pasted).toHaveBeenCalledWith([a]);
  });

  it("lets a paste of text only, or without a clipboard, through", () => {
    const pasted = vi.fn();
    const drop = createRoot(() => createImageDrop(() => undefined, pasted));
    const text = new Event("paste", { cancelable: true }) as unknown as ClipboardEvent;
    Object.defineProperty(text, "clipboardData", { value: { files: [], getData: () => "hello" } });
    drop.onPaste(text);
    const none = new Event("paste", { cancelable: true }) as unknown as ClipboardEvent;
    Object.defineProperty(none, "clipboardData", { value: null });
    drop.onPaste(none);
    expect(text.defaultPrevented).toBe(false);
    expect(none.defaultPrevented).toBe(false);
    expect(pasted).not.toHaveBeenCalled();
  });
});
