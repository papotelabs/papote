// @vitest-environment jsdom
// Small settings controls, drawn: a tangram piece picked with Enter or Space (a toggle button that
// keeps its promise, Space not scrolling the dialog); a plugin logo that failed once trying the next
// image; and the Remove dialog, which cannot be closed while its request runs, so a refusal is seen.

import type { AvatarPlace } from "@bindings/AvatarPlace";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const removePlugin = vi.hoisted(() => vi.fn<(workspace: string, plugin: string) => Promise<void>>());
vi.mock("../src/state/plugins", async (importOriginal) => ({ ...(await importOriginal<object>()), removePlugin }));

import { AvatarBoard } from "../src/ui/settings/AvatarBoard";
import { PluginChangeButton, createPluginChange } from "../src/ui/settings/PluginChangeButton";
import { PluginChangeDialog } from "../src/ui/settings/PluginChangeDialog";
import { PluginLogo } from "../src/ui/settings/PluginLogo";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  removePlugin.mockReset();
});

function mount(draw: () => Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw(), host);
  return host;
}

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
}

describe("a tangram piece", () => {
  it("is picked with Enter and with Space, and Space does not scroll", () => {
    const onSelect = vi.fn<(index: number) => void>();
    const places: AvatarPlace[] = Array.from({ length: 7 }, () => ({ x: 1, y: 1, angle: 0, mirrored: false }));
    const host = mount(() => createComponent(AvatarBoard, { places, colouring: "fig", selected: null, describedBy: "", onSelect, onPlace: () => undefined }) as Element);
    const piece = host.querySelectorAll<SVGPolygonElement>('polygon[role="button"]')[2];
    if (!piece) throw new Error("no piece");
    piece.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    const space = new KeyboardEvent("keydown", { key: " ", bubbles: true, cancelable: true });
    piece.dispatchEvent(space);
    expect(onSelect.mock.calls).toEqual([[2], [2]]);
    expect(space.defaultPrevented).toBe(true);
  });
});

describe("a plugin's logo", () => {
  it("tries the next image after one failed", () => {
    const [src, setSrc] = createSignal<string | null>("data:image/png;base64,AAAA");
    const host = mount(() => createComponent(PluginLogo, { plugin: "git", name: "Git", logo: null, size: "md", get src() { return src(); } }) as Element);
    host.querySelector("img")?.dispatchEvent(new Event("error"));
    expect(host.querySelector("img")).toBeNull();
    setSrc("data:image/png;base64,BBBB");
    expect(host.querySelector("img")?.getAttribute("src")).toBe("data:image/png;base64,BBBB");
  });
});

describe("the Remove dialog", () => {
  it("stays open through Escape while removing, and shows the refusal", async () => {
    let refuse: ((err: Error) => void) | undefined;
    removePlugin.mockImplementation(() => new Promise<void>((_, reject) => { refuse = reject; }));
    const onClose = vi.fn<() => void>();
    const change = { mode: "remove" as const, workspace: "dev", workspaceName: "Dev", plugin: "git", name: "Git", nameOf: (id: string) => id };
    const host = mount(() => createComponent(PluginChangeDialog, { change, onClose }) as Element);
    await settle();
    host.querySelector<HTMLButtonElement>('[data-action="confirm-remove"]')?.click();
    await settle();
    host.querySelector("dialog")?.dispatchEvent(new Event("cancel", { cancelable: true }));
    expect(onClose).not.toHaveBeenCalled();
    refuse?.(new Error("docker requires it"));
    await settle();
    expect(onClose).not.toHaveBeenCalled();
    expect(host.querySelector('[data-change-error="true"]')?.textContent).toContain("docker requires it");
  });
});

describe("a card's Add or Remove, opened from its menu", () => {
  it("opens the same confirmation as the button, and closes the control when the button goes", async () => {
    const control = createPluginChange();
    const change = { mode: "remove" as const, workspace: "dev", workspaceName: "Dev", plugin: "git", name: "Git", nameOf: (id: string) => id };
    const host = mount(() => createComponent(PluginChangeButton, { change, control }) as Element);
    expect(host.querySelector('[data-dialog="plugin-remove"]')).toBeNull();
    control.open();
    await settle();
    expect(host.querySelector('[data-dialog="plugin-remove"]')).not.toBeNull();
    // The card goes (the button with it): the control does not stay open for the next button.
    dispose?.();
    dispose = undefined;
    expect(control.opened()).toBe(false);
  });
});
