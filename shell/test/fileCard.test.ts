// @vitest-environment jsdom
// The `file` card (ui/cards/FileCard.tsx): the caption, the images as thumbnails that open larger,
// the other files as chips that save, and an image missing or failing to load.

import type { Card } from "@bindings/Card";
import type { FileCardData } from "@bindings/FileCardData";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const { get, download } = vi.hoisted(() => ({
  get: vi.fn<(conversation: string, attachment: string) => Promise<unknown>>(),
  download: vi.fn<(conversation: string, attachment: string, name: string, mime: string) => Promise<void>>(),
}));
vi.mock("../src/state/attach", async (importOriginal) => ({ ...(await importOriginal<object>()), attachmentCache: { get } }));
vi.mock("../src/state/shownFile", () => ({ downloadShownFile: download }));

import { CardView } from "../src/ui/cards/CardView";
import { fileCardLabel } from "../src/ui/cards/FileCard";

const shot = { attachment: "a_1", name: "shot.png", path: "out/shot.png", mime: "image/png", bytes: 2048, image: true };
const report = { attachment: "a_2", name: "report.pdf", path: "out/report.pdf", mime: "application/pdf", bytes: 3 * 1024 * 1024, image: false };

function fileCard(data: FileCardData): Card {
  return {
    id: "f1", conversationId: "conv", owner: "papote", toolCallId: null, turnId: "t", createdAt: 0, settledAt: null,
    kind: "file", status: null, data, outcome: null, fallback: "Files shown",
  };
}

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom has no modal dialogs: opening one only marks it open.
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.setAttribute("open", ""); };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.removeAttribute("open"); };
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; get.mockReset(); download.mockReset(); });

async function mount(card: Card): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CardView, { card, settings: null, workspace: null }), host);
  await vi.waitFor(() => { expect(host.querySelector("[data-loading]")).toBeNull(); });
  return host;
}

const find = (root: ParentNode, selector: string): HTMLElement => {
  const el = root.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`not drawn: ${selector}`);
  return el;
};

describe("the file card drawn", () => {
  it("shows the caption, an image thumbnail with alt text and a chip with name, type and size", async () => {
    get.mockResolvedValue({ kind: "ready", src: "data:image/png;base64,AA==" });
    const host = await mount(fileCard({ caption: "Before and after", files: [shot, report] }));
    expect(find(host, "[data-file-caption]").textContent).toBe("Before and after");
    expect(get).toHaveBeenCalledWith("conv", "a_1");
    const img = find(host, "[data-file-image] img");
    expect(img.getAttribute("alt")).toBe("shot.png");
    expect(img.getAttribute("src")).toBe("data:image/png;base64,AA==");
    const chip = find(host, "[data-file-chips] button");
    expect(chip.getAttribute("aria-label")).toBe("Save report.pdf");
    expect(chip.textContent).toContain("report.pdf");
    expect(chip.textContent).toContain("PDF, 3 MB");
    expect(chip.textContent).not.toContain("application/pdf");
    expect(find(host, "[data-file-card]").getAttribute("aria-label")).toBe("2 files shown by the agent");
  });

  it("names a card of one file for it, and draws no caption without one", async () => {
    get.mockResolvedValue({ kind: "ready", src: "data:image/png;base64,AA==" });
    const host = await mount(fileCard({ files: [shot] }));
    expect(find(host, "[data-file-card]").getAttribute("aria-label")).toBe("File shown by the agent: shot.png");
    expect(host.querySelector("[data-file-caption]")).toBeNull();
    expect(host.querySelector("[data-file-chips]")).toBeNull();
    expect(fileCardLabel([])).toBe("0 files shown by the agent");
  });

  it("opens the image larger on a click", async () => {
    get.mockResolvedValue({ kind: "ready", src: "data:image/png;base64,AA==" });
    const host = await mount(fileCard({ files: [shot] }));
    expect(document.querySelector('[data-dialog="image"] img')).toBeNull();
    // The dialog reads the picture's size before it draws it (ImageViewer.tsx's useImageSize): jsdom decodes nothing.
    const decoded = window.Image;
    window.Image = class { onload: (() => void) | null = null; naturalWidth = 40; naturalHeight = 30; set src(_: string) { queueMicrotask(() => { this.onload?.(); }); } } as unknown as typeof Image;
    try {
      find(host, "[data-file-image] button").click();
      await vi.waitFor(() => { expect(find(document.body, '[data-dialog="image"] img').getAttribute("src")).toBe("data:image/png;base64,AA=="); });
    } finally {
      window.Image = decoded;
    }
    expect(find(document.body, '[data-dialog="image"] img').getAttribute("alt")).toBe("shot.png");
    expect(find(document.body, '[data-dialog="image"] [aria-label="Zoom in"]')).toBeTruthy();
  });

  it("says an image is gone or could not be loaded, whether the cache said so or threw", async () => {
    get.mockResolvedValueOnce({ kind: "gone" }).mockResolvedValueOnce({ kind: "failed" }).mockRejectedValueOnce(new Error("boom"));
    const host = await mount(fileCard({ files: [shot, { ...shot, attachment: "a_3", name: "b.png" }, { ...shot, attachment: "a_4", name: "c.png" }] }));
    expect(find(host, '[data-file-image="a_1"]').textContent).toContain("shot.png: no longer available");
    expect(find(host, '[data-file-image="a_3"]').textContent).toContain("b.png: could not be loaded");
    expect(find(host, '[data-file-image="a_4"]').textContent).toContain("c.png: could not be loaded");
    expect(host.querySelector("[data-file-image] img")).toBeNull();
  });

  it("saves a file on a press, and says why when it could not", async () => {
    download.mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(undefined);
    const host = await mount(fileCard({ files: [report] }));
    find(host, "[data-action=\"file-save\"]").click();
    await vi.waitFor(() => { expect(find(host, "[role=\"alert\"]").textContent).toBe("report.pdf could not be saved: offline"); });
    expect(download).toHaveBeenCalledWith("conv", "a_2", "report.pdf", "application/pdf");
    find(host, "[data-action=\"file-save\"]").click();
    await vi.waitFor(() => { expect(host.querySelector("[role=\"alert\"]")).toBeNull(); });
    expect(download).toHaveBeenCalledTimes(2);
  });
});
