// @vitest-environment jsdom
// The screenshot editor's last step (ui/lib/capture/SketchModal.tsx): its button says "Copy", which
// is what it does, and a copy that worked is confirmed by a toast (capture/copied.ts), since the
// modal closes on it. A failed copy keeps the modal open with the reason and says nothing more; a
// cancel copies nothing.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { copiedToast } from "../src/capture/copied";
import { toasts } from "../src/state/toasts";
import { SketchModal } from "../src/ui/lib/capture/SketchModal";

let dispose: (() => void) | undefined;

beforeAll(() => {
  // jsdom draws no canvas, and its <dialog> may lack the modal calls: a plain open is enough here.
  HTMLCanvasElement.prototype.getContext = (() => null) as HTMLCanvasElement["getContext"];
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

function sketch(copy: (painted: HTMLCanvasElement) => Promise<void>) {
  const onDone = vi.fn<() => void>();
  const onCancel = vi.fn<(reason: "escape" | "button") => void>();
  const onCopyFailed = vi.fn<(message: string) => void>();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SketchModal, { picture: document.createElement("canvas"), density: 1, copy, onDone, onCancel, onCopyFailed }), host);
  const button = (action: string) => {
    const b = host.querySelector<HTMLButtonElement>(`[data-action=${action}]`);
    if (!b) throw new Error(`no ${action} button`);
    return b;
  };
  return { host, button, onDone, onCancel, onCopyFailed };
}

describe("the screenshot editor's Copy", () => {
  it("is labelled by what it does", () => {
    const s = sketch(() => Promise.resolve());
    expect(s.button("copy").textContent).toBe("Copy");
    expect(s.button("copy").title).toBe("Copy to the clipboard, to paste into a conversation");
    expect(s.host.textContent).not.toContain("OK");
  });

  it("copies the picture, then tells its caller it is done", async () => {
    const copy = vi.fn<(painted: HTMLCanvasElement) => Promise<void>>(() => Promise.resolve());
    const s = sketch(copy);
    s.button("copy").click();
    expect(s.button("copy").textContent).toBe("Copying…");
    await vi.waitFor(() => { expect(s.onDone).toHaveBeenCalledTimes(1); });
    expect(copy).toHaveBeenCalledTimes(1);
    expect(s.onCopyFailed).not.toHaveBeenCalled();
  });

  it("stays open with the reason when the copy fails, and is not done", async () => {
    const s = sketch(() => Promise.reject(new Error("The clipboard said no.")));
    s.button("copy").click();
    await vi.waitFor(() => { expect(s.onCopyFailed).toHaveBeenCalledWith("The clipboard said no."); });
    expect(s.host.querySelector("[role=alert]")?.textContent).toBe("The clipboard said no.");
    expect(s.button("copy").textContent).toBe("Copy");
    expect(s.onDone).not.toHaveBeenCalled();
  });

  it("copies nothing on Cancel", () => {
    const copy = vi.fn<(painted: HTMLCanvasElement) => Promise<void>>(() => Promise.resolve());
    const s = sketch(copy);
    s.button("cancel").click();
    expect(s.onCancel).toHaveBeenCalledWith("button");
    expect(copy).not.toHaveBeenCalled();
    expect(s.onDone).not.toHaveBeenCalled();
  });
});

describe("the toast of a copied screenshot", () => {
  const shown = () => toasts.list.flatMap((t) => (t.kind === "view" ? [t.view] : []));

  it("says it is on the clipboard, signed by the plugin", () => {
    copiedToast("Screenshot");
    expect(shown()).toEqual([{ text: "Copied to the clipboard", tone: "success", action: null, from: "Screenshot" }]);
  });

  it("is shown once however many copies follow each other", () => {
    copiedToast("Screenshot");
    copiedToast("Screenshot");
    expect(shown()).toHaveLength(1);
  });
});
