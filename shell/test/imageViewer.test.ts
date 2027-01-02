// @vitest-environment jsdom
// The viewer a raster image gets (lib/diagrams/ImageViewer.tsx, ZoomableImg.tsx): zoom, fit and
// maximise on a figure, the lightbox of a small picture, and the controls in a dialog.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ImageInDialog, ImageLightbox, ImageViewer, useImageSize } from "../src/ui/lib/diagrams/ImageViewer";
import { ZoomableImg } from "../src/ui/lib/diagrams/ZoomableImg";

/** An image that "loads" at once at 300×200, or fails when its address holds "bad". */
class FakeImage {
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  naturalWidth = 300;
  naturalHeight = 200;
  set src(value: string) {
    queueMicrotask(() => { (value.includes("bad") ? this.onerror : this.onload)?.(); });
  }
}

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("Image", FakeImage);
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.setAttribute("open", ""); };
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
async function mount(view: () => unknown): Promise<void> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view as () => HTMLElement, host);
  await flush();
}
const button = (label: string, within: ParentNode = document) => within.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);
const stage = (within: ParentNode = document) => within.querySelector<HTMLElement>("[style*='scale(']");
const scaleOf = (el: HTMLElement | null) => Number(/scale\(([\d.]+)\)/.exec(el?.getAttribute("style") ?? "")?.[1]);

describe("ImageViewer", () => {
  it("draws the image in a figure with its natural size, once known, and a toolbar", async () => {
    await mount(() => createComponent(ImageViewer, { src: "data:image/png;base64,AAAA", label: "Shot" }));
    const figure = document.querySelector("figure[data-image-viewer]");
    expect(figure?.getAttribute("aria-label")).toBe("Shot");
    expect(figure?.querySelector("img")?.getAttribute("width")).toBe("300");
    expect(figure?.querySelector("img")?.getAttribute("alt")).toBe("Shot");
    for (const name of ["Zoom out", "Zoom in", "Fit", "Maximise"]) expect(button(name)).not.toBeNull();
  });

  it("draws nothing until the size is known, and uses the size it is given at once", async () => {
    await mount(() => createComponent(ImageViewer, { src: "data:image/png;base64,AAAA", label: "Shot", size: { w: 50, h: 40 } }));
    expect(document.querySelector("img")?.getAttribute("width")).toBe("50");
  });

  it("calls onBroken when the image cannot be decoded, and draws none", async () => {
    const onBroken = vi.fn();
    await mount(() => createComponent(ImageViewer, { src: "data:bad", label: "Shot", onBroken }));
    expect(onBroken).toHaveBeenCalledTimes(1);
    expect(document.querySelector("figure")).toBeNull();
  });

  it("zooms with the buttons and the keys, and fits again", async () => {
    await mount(() => createComponent(ImageViewer, { src: "data:image/png;base64,AAAA", label: "Shot" }));
    const before = scaleOf(stage());
    button("Zoom in")?.click();
    await flush();
    expect(scaleOf(stage())).toBeGreaterThan(before);
    const figure = document.querySelector<HTMLElement>("figure");
    figure?.dispatchEvent(new KeyboardEvent("keydown", { key: "-", bubbles: true }));
    await flush();
    expect(scaleOf(stage())).toBeCloseTo(before, 5);
    button("Zoom in")?.click();
    button("Fit")?.click();
    await flush();
    expect(scaleOf(stage())).toBeCloseTo(before, 5);
  });

  it("maximises into a dialog and closes it again, with the same toolbar plus 100% and Close", async () => {
    await mount(() => createComponent(ImageViewer, { src: "data:image/png;base64,AAAA", label: "Shot" }));
    button("Maximise")?.click();
    await flush();
    const dialog = document.querySelector("dialog");
    expect(dialog?.hasAttribute("open")).toBe(true);
    expect(dialog?.querySelector("img")?.getAttribute("src")).toBe("data:image/png;base64,AAAA");
    expect(button("Actual size (100%)", dialog ?? document)).not.toBeNull();
    // Escape asks the dialog to cancel: it closes and the figure is back.
    dialog?.dispatchEvent(new Event("cancel", { cancelable: true }));
    await flush();
    expect(document.querySelector("dialog")).toBeNull();
    expect(document.querySelector("figure[data-image-viewer] img")).not.toBeNull();
  });

  it("opens maximised on Enter and answers the keys inside the dialog", async () => {
    await mount(() => createComponent(ImageViewer, { src: "data:image/png;base64,AAAA", label: "Shot" }));
    document.querySelector("figure")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();
    const dialog = document.querySelector("dialog");
    expect(dialog).not.toBeNull();
    const before = scaleOf(stage(dialog ?? document));
    dialog?.dispatchEvent(new KeyboardEvent("keydown", { key: "+", bubbles: true }));
    await flush();
    expect(scaleOf(stage(dialog ?? document))).toBeGreaterThan(before);
    button("Actual size (100%)")?.click();
    await flush();
    expect(scaleOf(stage(dialog ?? document))).toBe(1);
    button("Close")?.click();
    await flush();
    expect(document.querySelector("dialog")).toBeNull();
  });
});

describe("ImageInDialog", () => {
  it("shows the image with its toolbar always on and no Maximise", async () => {
    await mount(() => createComponent(ImageInDialog, { src: "data:image/png;base64,AAAA", label: "Sent" }));
    expect(document.querySelector("figure[data-image-viewer=dialog] img")).not.toBeNull();
    expect(button("Zoom in")).not.toBeNull();
    expect(button("Maximise")).toBeNull();
    expect(document.querySelector("[role=toolbar]")?.className).not.toContain("opacity-0");
  });

  it("says it loads before the size is known", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ImageInDialog, { src: "data:image/png;base64,AAAA", label: "Sent" }), host);
    expect(host.textContent).toContain("Loading the image…");
    await flush();
  });
});

describe("ImageLightbox and ZoomableImg", () => {
  it("opens a picture large on a press, and closes it on Escape", async () => {
    await mount(() => createComponent(ZoomableImg, { src: "data:image/png;base64,AAAA", alt: "A chart" }));
    const small = document.querySelector("img");
    expect(small?.getAttribute("role")).toBe("button");
    expect(small?.getAttribute("aria-label")).toBe("Open A chart larger");
    small?.click();
    await flush();
    const dialog = document.querySelector("dialog[data-image-lightbox]");
    expect(dialog?.hasAttribute("open")).toBe(true);
    expect(dialog?.getAttribute("aria-label")).toBe("A chart");
    dialog?.dispatchEvent(new Event("cancel", { cancelable: true }));
    await flush();
    expect(document.querySelector("dialog")).toBeNull();
  });

  it("opens on Enter and Space, not on other keys, and names an unnamed picture", async () => {
    await mount(() => createComponent(ZoomableImg, { src: "data:image/png;base64,AAAA", alt: "" }));
    const small = document.querySelector("img");
    expect(small?.getAttribute("aria-label")).toBe("Open the image larger");
    small?.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true }));
    await flush();
    expect(document.querySelector("dialog")).toBeNull();
    small?.dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true }));
    await flush();
    expect(document.querySelector("dialog")?.getAttribute("aria-label")).toBe("Open the image larger");
  });

  it("zooms, pans keys and closes with the lightbox's own buttons", async () => {
    const onClose = vi.fn();
    await mount(() => createComponent(ImageLightbox, { src: "data:image/png;base64,AAAA", label: "Big", onClose }));
    const dialog = document.querySelector("dialog");
    const before = scaleOf(stage());
    dialog?.dispatchEvent(new KeyboardEvent("keydown", { key: "+", bubbles: true }));
    await flush();
    expect(scaleOf(stage())).toBeGreaterThan(before);
    dialog?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(onClose).not.toHaveBeenCalled();
    button("Close")?.click();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("leaves an image inside a link to the link", async () => {
    const link = document.createElement("a");
    link.href = "#x";
    document.body.append(link);
    dispose = render(() => createComponent(ZoomableImg, { src: "data:image/png;base64,AAAA", alt: "Logo" }), link);
    await flush();
    const small = link.querySelector("img");
    expect(small?.getAttribute("role")).toBeNull();
    small?.click();
    small?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();
    expect(document.querySelector("dialog")).toBeNull();
  });

  it("tells its owner when the picture is broken", async () => {
    const onBroken = vi.fn();
    await mount(() => createComponent(ZoomableImg, { src: "data:bad", alt: "Gone", onBroken }));
    document.querySelector("img")?.dispatchEvent(new Event("error"));
    expect(onBroken).toHaveBeenCalledTimes(1);
  });
});

describe("useImageSize", () => {
  it("reads the size again when the address changes, and takes a known size as it is", async () => {
    const [src, setSrc] = createSignal("data:a");
    const [known, setKnown] = createSignal<{ w: number; h: number } | null>(null);
    let size: () => { w: number; h: number } | null = () => null;
    await mount(() => { size = useImageSize(src, known); return document.createElement("i"); });
    expect(size()).toEqual({ w: 300, h: 200 });
    setKnown({ w: 5, h: 6 });
    await flush();
    expect(size()).toEqual({ w: 5, h: 6 });
    setKnown(null);
    setSrc("data:b");
    await flush();
    expect(size()).toEqual({ w: 300, h: 200 });
  });
});
