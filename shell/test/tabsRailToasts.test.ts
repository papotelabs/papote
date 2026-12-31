// @vitest-environment jsdom
// The tabs rail keeps the toast stack clear of it: its <nav> is registered with `toastsBeside`
// (ui/frame/toastAnchor.ts), so a stack in the bottom-left corner stands to the rail's right.
// jsdom lays nothing out: the boxes are given.

import type { PluginView } from "@bindings/PluginView";
import { createComponent, createRoot } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const world = vi.hoisted((): { snapshot: unknown } => ({ snapshot: undefined }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
}));

import { navigate } from "../src/state/router";
import { updatePrefs } from "../src/state/notificationPrefs";
import { TabsRail } from "../src/ui/frame/TabsRail";
import { placeToasts, toastsBelow } from "../src/ui/frame/toastAnchor";

function plugin(id: string): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [{ id, title: id, view: "v.js" }], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  };
}

const RAIL_WIDTH = 176;
const box = (left: number, top: number, width: number, height: number) =>
  ({ left, top, right: left + width, bottom: top + height, width, height, x: left, y: top }) as DOMRect;

// eslint-disable-next-line @typescript-eslint/unbound-method -- restored below with the element as `this`
const realRect = Element.prototype.getBoundingClientRect;
let dispose: (() => void) | undefined;
const disposers: (() => void)[] = [];

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  HTMLElement.prototype.setPointerCapture = () => undefined;
  if (typeof (globalThis as { CSS?: { escape?: unknown } }).CSS?.escape !== "function") vi.stubGlobal("CSS", { escape: (s: string) => s.replace(/["\\]/g, "\\$&") });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  for (const d of disposers.splice(0)) d();
  Element.prototype.getBoundingClientRect = realRect;
  updatePrefs((p) => { p.toastPosition = "bottom-left"; });
  document.body.innerHTML = "";
  navigate("/");
});

describe("the tabs rail and the toast stack", () => {
  it("keeps the stack in the bottom-left corner clear of the rail's width", async () => {
    updatePrefs((p) => { p.toastPosition = "bottom-left"; });
    world.snapshot = { plugins: Object.fromEntries(["wiki", "git", "files"].map((id) => [id, plugin(id)])) };
    navigate("/w/dev/git");
    Element.prototype.getBoundingClientRect = function boxOf(this: Element): DOMRect {
      const el = this as HTMLElement;
      if (el.dataset.part === "tabs-rail") return box(0, 40, RAIL_WIDTH, 660);
      if (el.dataset.testRole === "bar") return box(0, 0, 1000, 40);
      if (el.dataset.testRole === "stack") return box(0, 500, 400, 200);
      return realRect.call(this);
    };
    const bar = document.createElement("header");
    bar.dataset.testRole = "bar";
    const stack = document.createElement("section");
    stack.dataset.testRole = "stack";
    document.body.append(bar, stack);
    disposers.push(createRoot((d) => { placeToasts(stack); toastsBelow(bar); return d; }));
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(TabsRail, { slug: "dev" }), host);
    expect(host.querySelector('nav[data-part="tabs-rail"]')).not.toBeNull();
    window.dispatchEvent(new Event("resize"));
    // 176px of rail and the stack's 12px margin.
    await vi.waitFor(() => {
      expect(parseFloat(stack.style.getPropertyValue("--toast-x"))).toBeGreaterThanOrEqual(RAIL_WIDTH + 12);
    });
  });
});
