// @vitest-environment jsdom
// A view's `ui-image` (RemoteImage.tsx): the shell fetches the bytes itself through the view's own
// plugin's handler, again when `rev` changes; checks the answer (type, base64, cap); draws an SVG
// only as an <img>; tells the view `load` with the natural size and `error` with a code.

import { MAX_IMAGE_BYTES } from "@papote/plugin";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure } from "../src/api/rpc";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { HANDLER_ERROR } from "../src/plugins/runtimeErrors";
import { FakeWorker } from "./fakes";

let worker = new FakeWorker();
type Answer = (handler: string, args: Record<string, unknown>) => Promise<unknown>;
let answer: Answer = () => Promise.resolve(null);
const call = vi.fn<Answer>((handler, args) => answer(handler, args));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => worker,
    call: (handler, args) => call(handler, args),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
let host: HTMLElement;
beforeEach(() => {
  worker = new FakeWorker();
  call.mockClear();
  answer = () => Promise.resolve(png("AAAA"));
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
const png = (data: string) => ({ mime: "image/png", data });
/** `n` zero bytes as padded base64. */
const b64 = (n: number): string => "AAAA".repeat(Math.floor(n / 3)) + (["", "AA==", "AAA="][n % 3] ?? "");
const toBase64 = (text: string) => btoa(text);

async function mount(props: Record<string, unknown>, listened: string[] = ["load", "error"]): Promise<void> {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "files", pluginName: "Files", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: [
    { op: "insert", parent: "~", index: 0, node: { id: "i", kind: "element", tag: "ui-image", props, events: listened, children: [] } },
  ] });
  await flush();
}
const setProp = async (name: string, value: unknown) => {
  worker.emit({ t: "mutations", records: [{ op: "prop", id: "i", name, value }] });
  await flush();
};
const box = () => host.querySelector<HTMLElement>(".ui-image[data-node=i]");
const img = () => host.querySelector("img");
/** The browser drew the image: its natural size, then `load`. */
const decode = async (width: number, height: number) => {
  const el = img();
  if (!el) throw new Error("no img");
  Object.defineProperty(el, "naturalWidth", { configurable: true, value: width });
  Object.defineProperty(el, "naturalHeight", { configurable: true, value: height });
  el.dispatchEvent(new Event("load"));
  await flush();
};
const events = (name: string) => worker.posted
  .filter((m): m is { t: string; node: string; name: string; payload: unknown } => (m as { t?: string }).t === "event" && (m as { name?: string }).name === name)
  .map((m) => m.payload);

const FILE = { label: "logo.png", source: "preview.image", args: { path: "img/logo.png" }, rev: "v1" };

describe("ui-image fetches through the plugin's handler", () => {
  it("calls source with args, draws a data: URL with the label as alt, and sends load with the natural size", async () => {
    await mount(FILE);
    expect(call).toHaveBeenCalledTimes(1);
    expect(call).toHaveBeenCalledWith("preview.image", { path: "img/logo.png" });
    expect(img()?.getAttribute("src")).toBe("data:image/png;base64,AAAA");
    expect(img()?.getAttribute("alt")).toBe("logo.png");
    // While it decodes: the quiet line, the image held back.
    expect(box()?.dataset.phase).toBe("loading");
    expect(host.querySelector("output")?.textContent).toBe("Loading the image…");
    await decode(640, 480);
    expect(box()?.dataset.phase).toBe("ready");
    expect(host.querySelector("output")).toBeNull();
    expect(events("load")).toEqual([{ width: 640, height: 480 }]);
    expect(events("error")).toEqual([]);
  });

  it("fetches again when rev changes, not when the label does, and tells load for the same bytes too", async () => {
    await mount(FILE);
    await decode(10, 10);
    await setProp("label", "Logo");
    expect(call).toHaveBeenCalledTimes(1);
    expect(img()?.getAttribute("alt")).toBe("Logo");

    answer = () => Promise.resolve(png("BBBB"));
    await setProp("rev", "v2");
    expect(call).toHaveBeenCalledTimes(2);
    expect(img()?.getAttribute("src")).toBe("data:image/png;base64,BBBB");
    await decode(20, 30);
    expect(events("load")).toEqual([{ width: 10, height: 10 }, { width: 20, height: 30 }]);

    await setProp("rev", 3);
    expect(call).toHaveBeenCalledTimes(3);
    expect(events("load")).toEqual([{ width: 10, height: 10 }, { width: 20, height: 30 }, { width: 20, height: 30 }]);
  });

  it("fetches again when args change, and drops an answer that came too late", async () => {
    const slow: ((v: unknown) => void)[] = [];
    answer = () => new Promise((resolve) => { slow.push(resolve); });
    await mount(FILE);
    await setProp("args", { path: "img/other.png" });
    expect(call).toHaveBeenLastCalledWith("preview.image", { path: "img/other.png" });
    slow[1]?.(png("CCCC"));
    await flush();
    slow[0]?.(png("AAAA"));
    await flush();
    expect(img()?.getAttribute("src")).toBe("data:image/png;base64,CCCC");
  });
});

describe("ui-image refuses what it cannot show safely", () => {
  const refused = async (reply: unknown, code: string) => {
    answer = () => Promise.resolve(reply);
    await mount(FILE);
    expect(img()).toBeNull();
    expect(box()?.dataset.phase).toBe("failed");
    expect(host.querySelector("[role=note]")?.textContent).toMatch(/^logo\.png could not be shown\./);
    expect(events("error")).toEqual([expect.objectContaining({ code })]);
    expect(events("load")).toEqual([]);
  };

  it("refuses a type that is not one of the five", async () => {
    await refused({ mime: "text/html", data: toBase64("<b>hi</b>") }, "bad-mime");
  });

  it("refuses data that is not base64", async () => {
    await refused(png("AA\"onerror=alert(1)"), "bad-base64");
  });

  it("refuses an image over the cap", async () => {
    await refused(png(b64(MAX_IMAGE_BYTES + 1)), "too-large");
  });

  it("refuses an answer that is not { mime, data }", async () => {
    await refused("AAAA", "bad-answer");
  });

  it("passes on the handler's own error code", async () => {
    answer = () => Promise.reject(new RpcFailure({ code: HANDLER_ERROR, message: "handler failed", data: { code: "not-found", message: "No such file." } }));
    await mount(FILE);
    expect(events("error")).toEqual([{ code: "not-found", message: "No such file." }]);
    expect(host.querySelector("[role=note]")?.textContent).toBe("logo.png could not be shown. No such file.");
  });

  it("tells decode when the browser cannot draw the bytes", async () => {
    await mount(FILE);
    img()?.dispatchEvent(new Event("error"));
    await flush();
    expect(img()).toBeNull();
    expect(events("error")).toEqual([{ code: "decode", message: "The image could not be decoded." }]);
  });

  it("calls nothing for props that cannot fetch", async () => {
    await mount({ label: "x", source: "../etc" });
    expect(call).not.toHaveBeenCalled();
    expect(events("error")).toEqual([expect.objectContaining({ code: "bad-props" })]);
  });
});

describe("an SVG", () => {
  it("is drawn only as an <img> of a data: URL, never inlined", async () => {
    const svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"><script>alert(2)</script><rect width=\"4\" height=\"4\"/></svg>";
    answer = () => Promise.resolve({ mime: "image/svg+xml", data: toBase64(svg) });
    await mount({ ...FILE, label: "diagram.svg", backdrop: "checker" });
    expect(img()?.getAttribute("src")).toBe(`data:image/svg+xml;base64,${toBase64(svg)}`);
    expect(host.querySelector("svg, script, rect, [onload]")).toBeNull();
    expect(host.innerHTML).not.toContain("<script");
    await decode(4, 4);
    expect(events("load")).toEqual([{ width: 4, height: 4 }]);
  });
});

describe("the pointer on the image", () => {
  /** The image drawn at half its natural size, at 10, 20 on the page. */
  const placed = async () => {
    await decode(800, 400);
    const el = img();
    if (!el) throw new Error("no img");
    el.getBoundingClientRect = () => ({ left: 10, top: 20, width: 400, height: 200, right: 410, bottom: 220, x: 10, y: 20, toJSON: () => ({}) });
    return el;
  };
  const fire = (el: HTMLElement, type: string, x: number, y: number) => {
    const e = new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true, cancelable: true });
    Object.defineProperty(e, "pointerId", { value: 1 });
    el.dispatchEvent(e);
  };

  it("sends a view that listens a click, a drag and a wheel step in the image's own pixels", async () => {
    await mount(FILE, ["load", "click", "drag", "dragend", "wheel"]);
    const el = await placed();
    expect(el.dataset.pointer).toBe("drag");
    expect(el.getAttribute("alt")).toBe("logo.png");
    fire(el, "pointerdown", 110, 70);
    fire(el, "pointerup", 110, 70);
    fire(el, "pointerdown", 110, 70);
    fire(el, "pointermove", 160, 70);
    await vi.waitFor(() => { expect(el.dataset.dragging).toBe("true"); });
    fire(el, "pointerup", 170, 60);
    const wheel = new WheelEvent("wheel", { deltaY: 3, clientX: 210, clientY: 120, cancelable: true });
    el.dispatchEvent(wheel);
    expect(wheel.defaultPrevented).toBe(true);
    const keys = { shift: false, ctrl: false, alt: false, meta: false };
    expect(events("click")).toEqual([{ x: 200, y: 100, button: 0, ...keys }]);
    expect(events("drag")).toEqual([{ x: 300, y: 100, dx: 100, dy: 0, ...keys }]);
    expect(events("dragend")).toEqual([{ x: 320, y: 80, dx: 120, dy: -20, ...keys }]);
    expect(events("wheel")).toEqual([{ x: 400, y: 200, deltaY: 1, ...keys }]);
    expect(el.dataset.dragging).toBeUndefined();
  });

  it("shows no drag on the image that replaces one taken away mid-drag", async () => {
    await mount(FILE, ["load", "error", "drag", "dragend"]);
    const startDrag = async () => {
      const el = await placed();
      fire(el, "pointerdown", 110, 70);
      fire(el, "pointermove", 160, 70);
      await vi.waitFor(() => { expect(el.dataset.dragging).toBe("true"); });
      return el;
    };
    // Other args: the image shown goes, another comes.
    const first = await startDrag();
    await setProp("args", { path: "img/other.png" });
    const second = img();
    expect(second).not.toBe(first);
    expect(second?.dataset.pointer).toBe("drag");
    expect(second?.dataset.dragging).toBeUndefined();

    // A request that fails mid-drag, then one that answers.
    await startDrag();
    answer = () => Promise.reject(new Error("gone"));
    await setProp("rev", "v2");
    expect(img()).toBeNull();
    answer = () => Promise.resolve(png("BBBB"));
    await setProp("rev", "v3");
    expect(img()).not.toBeNull();
    expect(img()?.dataset.dragging).toBeUndefined();
    expect(events("dragend")).toEqual([]);
  });

  it("is left alone for a view that does not listen", async () => {
    await mount(FILE);
    const el = await placed();
    expect(el.dataset.pointer).toBeUndefined();
    fire(el, "pointerdown", 110, 70);
    fire(el, "pointerup", 110, 70);
    const wheel = new WheelEvent("wheel", { deltaY: 3, cancelable: true });
    el.dispatchEvent(wheel);
    expect(wheel.defaultPrevented).toBe(false);
    expect(worker.posted.filter((m) => (m as { t?: string }).t === "event").map((m) => (m as { name: string }).name)).toEqual(["load"]);
  });
});

describe("fit and backdrop", () => {
  it("contains by default; at its own size it scrolls, takes focus and is named", async () => {
    await mount(FILE);
    await decode(1, 1);
    expect(box()?.dataset.fit).toBe("contain");
    expect(box()?.dataset.backdrop).toBe("plain");
    expect(img()?.parentElement?.getAttribute("tabindex")).toBeNull();
    await setProp("fit", "none");
    await setProp("backdrop", "checker");
    expect(box()?.dataset.fit).toBe("none");
    expect(box()?.dataset.backdrop).toBe("checker");
    const stage = img()?.parentElement;
    expect(stage?.getAttribute("tabindex")).toBe("0");
    expect(stage?.getAttribute("aria-label")).toBe("logo.png");
    expect(stage?.className).toContain("overflow-auto");
    expect(call).toHaveBeenCalledTimes(1);
  });
});

describe("zoom", () => {
  const viewer = () => host.querySelector("figure[data-image-viewer]");

  it("draws no viewer unless the view asks for zoom: the image stays as it was", async () => {
    await mount(FILE);
    await decode(640, 480);
    expect(viewer()).toBeNull();
    expect(img()?.closest("[hidden]")).toBeNull();
  });

  it("shows the image in a zoomable figure once it is drawn, the loading <img> held back", async () => {
    await mount({ ...FILE, zoom: true, backdrop: "checker" });
    expect(viewer()).toBeNull();
    await decode(640, 480);
    expect(viewer()?.querySelector("img")?.getAttribute("src")).toBe("data:image/png;base64,AAAA");
    expect(viewer()?.querySelector("img")?.getAttribute("width")).toBe("640");
    expect(viewer()?.querySelector("img")?.className).toContain("repeating-conic-gradient");
    expect(host.querySelector("button[aria-label='Maximise']")).not.toBeNull();
    expect(host.querySelector("div[hidden] img")).not.toBeNull();
    expect(events("load")).toEqual([{ width: 640, height: 480 }]);
  });

  it("is not a zoom when the prop is not true", async () => {
    await mount({ ...FILE, zoom: "yes" });
    await decode(640, 480);
    expect(viewer()).toBeNull();
  });
});
