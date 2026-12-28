// @vitest-environment jsdom
// A screenshot's last step. The sketch modal's button says "Copy", which is what it does
// (ui/lib/capture/SketchModal.tsx); a failed copy keeps the modal open with the reason. The modal
// closes on a copy that worked, so the bridge of `ui-capture` (ui/plugins/RemoteCapture.tsx) says
// "Copied to the clipboard" in a toast signed by the plugin (capture/copied.ts); a cancel and an
// error say nothing. The bridge is drawn with a stand-in for the library's widget.

import { createComponent } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ElementNode } from "../src/plugins/tree";
import { toasts } from "../src/state/toasts";
import type { CaptureProps } from "../src/ui/lib/capture/Capture";
import { SketchModal } from "../src/ui/lib/capture/SketchModal";
import { Capture } from "../src/ui/plugins/RemoteCapture";
import type { Ctx } from "../src/ui/plugins/remoteCtx";

/** The workspace's plugins as the shell read them (none: not read yet), and what the widget was given. */
const world = vi.hoisted<{ plugins?: Record<string, { name: string; host: string[] }>; given: unknown }>(() => ({ given: null }));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.plugins ? { plugins: world.plugins } : undefined }),
}));
vi.mock("../src/ui/lib/capture/Capture", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/ui/lib/capture/Capture")>()),
  Capture: (props: CaptureProps) => { world.given = props; return null; },
}));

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
  world.plugins = undefined;
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

const shown = () => toasts.list.flatMap((t) => (t.kind === "view" ? [t.view] : []));

describe("the screenshot editor's Copy", () => {
  function sketch(copy: () => Promise<void>) {
    const said = { onDone: vi.fn<() => void>(), onCancel: vi.fn<(reason: "escape" | "button") => void>(), onCopyFailed: vi.fn<(message: string) => void>() };
    dispose = render(() => createComponent(SketchModal, { picture: document.createElement("canvas"), density: 1, copy, ...said }), document.body);
    const button = document.querySelector<HTMLButtonElement>("[data-action=copy]");
    if (!button) throw new Error("no Copy button");
    return { button, ...said };
  }

  it("is labelled by what it does: it copies the picture, then tells its caller it is done", async () => {
    const copy = vi.fn(() => Promise.resolve());
    const s = sketch(copy);
    expect([s.button.textContent, s.button.title]).toEqual(["Copy", "Copy to the clipboard, to paste into a conversation"]);
    s.button.click();
    expect(s.button.textContent).toBe("Copying…");
    await vi.waitFor(() => { expect(s.onDone).toHaveBeenCalledTimes(1); });
    expect(copy).toHaveBeenCalledTimes(1);
    expect(s.onCopyFailed).not.toHaveBeenCalled();
  });

  it("stays open with the reason when the copy fails, and is not done", async () => {
    const s = sketch(() => Promise.reject(new Error("The clipboard said no.")));
    s.button.click();
    await vi.waitFor(() => { expect(s.onCopyFailed).toHaveBeenCalledWith("The clipboard said no."); });
    expect(document.querySelector("[role=alert]")?.textContent).toBe("The clipboard said no.");
    expect(s.button.textContent).toBe("Copy");
    expect(s.onDone).not.toHaveBeenCalled();
  });
});

describe("a view's capture, ended", () => {
  it("says a copy worked in one toast signed by the plugin, and nothing of a cancel or an error; the view is told of each", () => {
    const events: string[] = [];
    const [node] = createStore<ElementNode>({ id: "cap", kind: "element", tag: "ui-capture", props: { open: true }, events: [], children: [] });
    const rt = { event: (_node: string, name: string) => { events.push(name); }, tree: { local: () => undefined } };
    dispose = render(() => createComponent(Capture, { node, ctx: { rt, workspace: "w", plugin: "shot" } as unknown as Ctx }), document.body);
    const widget = world.given as CaptureProps;
    widget.onError("clipboard-failed", "The clipboard said no.");
    widget.onCancel("button");
    expect(shown()).toEqual([]);
    // The plugins are not read yet: the toast is signed by the plugin's id.
    widget.onDone();
    expect(shown().map((t) => t.from)).toEqual(["shot"]);
    // A second copy's toast replaces the first's.
    world.plugins = { shot: { name: "Screenshot", host: ["capture.window", "clipboard.write"] } };
    widget.onDone();
    expect(shown()).toEqual([{ text: "Copied to the clipboard", tone: "success", action: null, from: "Screenshot" }]);
    expect(events).toEqual(["error", "cancel", "done", "done"]);
  });
});
