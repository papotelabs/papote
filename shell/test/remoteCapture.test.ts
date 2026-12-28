// @vitest-environment jsdom
// The bridge of `ui-capture` (ui/plugins/RemoteCapture.tsx) as a capture ends: done closes the
// node, says "Copied to the clipboard" in a toast signed by the plugin (the modal is gone) and
// tells the view; a cancel and an error tell the view and say nothing. The widget itself is
// captureCopy.test.ts's: here a stand-in hands over what the bridge gave it.

import { createComponent } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ElementNode } from "../src/plugins/tree";
import type { CaptureProps } from "../src/ui/lib/capture/Capture";
import type { Ctx } from "../src/ui/plugins/remoteCtx";

/** The workspace's plugins as the shell read them (none: not read yet), and what the widget was given. */
interface World {
  plugins: Record<string, { name: string; host: string[] }> | undefined;
  given: unknown;
}
const world = vi.hoisted<World>(() => ({ plugins: undefined, given: null }));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.plugins ? { plugins: world.plugins } : undefined }),
}));
vi.mock("../src/ui/lib/capture/Capture", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/ui/lib/capture/Capture")>()),
  Capture: (props: CaptureProps) => { world.given = props; return null; },
}));

const { Capture } = await import("../src/ui/plugins/RemoteCapture");
const { toasts } = await import("../src/state/toasts");

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  world.plugins = undefined;
  world.given = null;
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

/** The bridge drawn for an open `ui-capture` of plugin `shot`; `widget` is what it gave the library's widget. */
function draw() {
  const events: [string, unknown][] = [];
  const locals: [string, unknown][] = [];
  const [node] = createStore<ElementNode>({ id: "cap", kind: "element", tag: "ui-capture", props: { open: true }, events: [], children: [] });
  const rt = {
    event: (_node: string, name: string, payload: unknown) => { events.push([name, payload]); },
    tree: { local: (_node: string, prop: string, value: unknown) => { locals.push([prop, value]); } },
  };
  const ctx = { rt, workspace: "w", plugin: "shot" } as unknown as Ctx;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Capture, { node, ctx }), host);
  const widget = world.given as CaptureProps | null;
  if (!widget) throw new Error("the widget was not drawn");
  return { widget, events, locals };
}

const shown = () => toasts.list.flatMap((t) => (t.kind === "view" ? [t.view] : []));
const CLOSED: [string, unknown][] = [["open", false], ["handle", undefined]];

describe("a view's capture, ended", () => {
  it("done: closes, says it was copied in a toast signed by the plugin's name, and tells the view", () => {
    world.plugins = { shot: { name: "Screenshot", host: ["capture.window", "clipboard.write"] } };
    const c = draw();
    expect(c.widget.open).toBe(true);
    c.widget.onDone();
    expect(c.locals).toEqual(CLOSED);
    expect(shown()).toEqual([{ text: "Copied to the clipboard", tone: "success", action: null, from: "Screenshot" }]);
    expect(c.events).toEqual([["done", { copied: true }]]);
  });

  it("done, the plugins not read: the toast is signed by the plugin's id", () => {
    const c = draw();
    c.widget.onDone();
    expect(shown().map((t) => t.from)).toEqual(["shot"]);
  });

  it("cancel: closes and tells the view why, with no toast", () => {
    const c = draw();
    c.widget.onCancel("button");
    expect(c.locals).toEqual(CLOSED);
    expect(c.events).toEqual([["cancel", { reason: "button" }]]);
    expect(shown()).toEqual([]);
  });

  it("error: tells the view with no toast, and stays open only for a copy that failed", () => {
    const c = draw();
    c.widget.onError("clipboard-failed", "The clipboard said no.");
    expect(c.locals).toEqual([]);
    c.widget.onError("capture-failed", "Nothing was captured.");
    expect(c.locals).toEqual(CLOSED);
    expect(c.events).toEqual([
      ["error", { code: "clipboard-failed", message: "The clipboard said no." }],
      ["error", { code: "capture-failed", message: "Nothing was captured." }],
    ]);
    expect(shown()).toEqual([]);
  });
});
