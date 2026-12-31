// @vitest-environment jsdom
// The lightbox of a small picture (lib/diagrams/ZoomableImg.tsx, ImageViewer.tsx): the focus goes
// back to the picture that opened it, and the picture's referrer policy reaches its probe and <img>.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ZoomableImg } from "../src/ui/lib/diagrams/ZoomableImg";

const SRC = "data:image/png;base64,AAAA";

/** An image that "loads" at once at 300×200; records the referrer policy it held when its address was set. */
class FakeImage {
  static all: FakeImage[] = [];
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  naturalWidth = 300;
  naturalHeight = 200;
  referrerPolicy: string | undefined;
  policyAtSrc: string | undefined | null = null;
  constructor() { FakeImage.all.push(this); }
  set src(_value: string) {
    this.policyAtSrc = this.referrerPolicy;
    queueMicrotask(() => { this.onload?.(); });
  }
}

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("Image", FakeImage);
  // As a browser's: a modal dialog takes the focus to its first control.
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
    this.setAttribute("open", "");
    this.querySelector<HTMLElement>("button, [tabindex]")?.focus();
  };
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  FakeImage.all = [];
});

function mount(props: { referrerpolicy?: "no-referrer" } = {}): HTMLImageElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ZoomableImg, { src: SRC, alt: "A chart", ...props }), host);
  return host.querySelector("img") as HTMLImageElement;
}
async function open(img: HTMLImageElement): Promise<HTMLDialogElement> {
  img.focus();
  img.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  await vi.waitFor(() => { expect(document.querySelector("dialog[data-image-lightbox]")).not.toBeNull(); });
  return document.querySelector("dialog[data-image-lightbox]") as HTMLDialogElement;
}

describe("the lightbox's focus", () => {
  it("returns to the picture that opened it when Close is pressed", async () => {
    const img = mount();
    const dialog = await open(img);
    dialog.querySelector<HTMLButtonElement>('button[aria-label="Close"]')?.click();
    await vi.waitFor(() => { expect(document.querySelector("dialog")).toBeNull(); });
    await vi.waitFor(() => { expect(document.activeElement).toBe(img); });
  });

  it("returns to the picture that opened it when the dialog is cancelled (Escape)", async () => {
    const img = mount();
    const dialog = await open(img);
    dialog.dispatchEvent(new Event("cancel", { cancelable: true }));
    await vi.waitFor(() => { expect(document.querySelector("dialog")).toBeNull(); });
    await vi.waitFor(() => { expect(document.activeElement).toBe(img); });
  });
});

describe("the lightbox's referrer policy", () => {
  it("sets no-referrer on the probe before its address, and on the lightbox's <img>", async () => {
    const dialog = await open(mount({ referrerpolicy: "no-referrer" }));
    expect(FakeImage.all.length).toBeGreaterThan(0);
    for (const probe of FakeImage.all) expect(probe.policyAtSrc).toBe("no-referrer");
    expect(dialog.querySelector("img")?.getAttribute("referrerpolicy")).toBe("no-referrer");
  });

  it("sets none on the probe or the <img> when the picture has none", async () => {
    const dialog = await open(mount());
    expect(FakeImage.all.length).toBeGreaterThan(0);
    for (const probe of FakeImage.all) expect(probe.policyAtSrc ?? "").toBe("");
    expect(dialog.querySelector("img")?.hasAttribute("referrerpolicy")).toBe(false);
  });
});
