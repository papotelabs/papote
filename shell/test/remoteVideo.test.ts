// @vitest-environment jsdom
// A view's `ui-video` (RemoteVideo.tsx): the shell fetches the bytes itself through the view's own
// plugin's handler, checks them (WebM, base64, cap), draws a looping muted <video> on a data: URL,
// does not autoplay under reduced motion, and shows a clear line when the bytes fail.

import { MAX_VIDEO_BYTES } from "@papote/plugin";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure } from "../src/api/rpc";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { HANDLER_ERROR } from "../src/plugins/runtimeErrors";
import { heightOf } from "../src/ui/plugins/RemoteVideo";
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
  answer = () => Promise.resolve(webm("AAAA"));
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.unstubAllGlobals(); });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
const webm = (data: string) => ({ mime: "video/webm", data });
const b64 = (n: number): string => "AAAA".repeat(Math.floor(n / 3)) + (["", "AA==", "AAA="][n % 3] ?? "");

async function mount(props: Record<string, unknown>): Promise<void> {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "qa", pluginName: "QA", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: [
    { op: "insert", parent: "~", index: 0, node: { id: "v", kind: "element", tag: "ui-video", props, events: ["load", "error"], children: [] } },
  ] });
  await flush();
}
const box = () => host.querySelector<HTMLElement>(".ui-video[data-node=v]");
const video = () => host.querySelector("video");
const events = (name: string) => worker.posted
  .filter((m): m is { t: string; node: string; name: string; payload: unknown } => (m as { t?: string }).t === "event" && (m as { name?: string }).name === name)
  .map((m) => m.payload);

const CLIP = { label: "Checkout flow", source: "evidence", args: { path: "runs/r1/a.webm" } };

describe("ui-video draws a clip fetched through the plugin's handler", () => {
  it("calls source with args, draws a looping muted autoplaying video named by the label, and sends load", async () => {
    await mount(CLIP);
    expect(call).toHaveBeenCalledWith("evidence", { path: "runs/r1/a.webm" });
    const el = video();
    expect(el?.getAttribute("src")).toBe("data:video/webm;base64,AAAA");
    expect(el?.getAttribute("aria-label")).toBe("Checkout flow");
    expect([el?.loop, el?.muted, el?.controls, el?.autoplay]).toEqual([true, true, true, true]);
    expect(el?.style.maxHeight).toBe("240px");
    expect(box()?.dataset.phase).toBe("loading");
    expect(host.querySelector("output")?.textContent).toBe("Loading the video…");
    Object.defineProperty(el, "videoWidth", { configurable: true, value: 640 });
    Object.defineProperty(el, "videoHeight", { configurable: true, value: 360 });
    el?.dispatchEvent(new Event("loadeddata"));
    await flush();
    expect(box()?.dataset.phase).toBe("ready");
    expect(events("load")).toEqual([{ width: 640, height: 360 }]);
  });

  it("takes the flags and the maximum height from its props", async () => {
    await mount({ ...CLIP, loop: false, muted: false, autoplay: false, controls: false, maxHeight: 100 });
    const el = video();
    expect([el?.loop, el?.muted, el?.controls, el?.autoplay]).toEqual([false, false, false, false]);
    expect(el?.style.maxHeight).toBe("100px");
  });

  it("does not autoplay when the person prefers reduced motion", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), media: query }));
    await mount(CLIP);
    expect(video()?.autoplay).toBe(false);
    expect(video()?.loop).toBe(true);
  });

  it("bounds the maximum height", () => {
    expect([heightOf(undefined), heightOf(5), heightOf(99999), heightOf(120.4), heightOf(Number.NaN)]).toEqual([240, 40, 1200, 120, 240]);
  });
});

describe("ui-video shows a clear line when the bytes fail", () => {
  const refused = async (reply: unknown, code: string) => {
    answer = () => Promise.resolve(reply);
    await mount(CLIP);
    expect(video()).toBeNull();
    expect(box()?.dataset.phase).toBe("failed");
    expect(host.querySelector("[role=note]")?.textContent).toMatch(/^Checkout flow could not be shown\./);
    expect(events("error")).toEqual([expect.objectContaining({ code })]);
  };

  it("refuses another type", async () => { await refused({ mime: "video/mp4", data: "AAAA" }, "bad-mime"); });
  it("refuses data that is not base64", async () => { await refused(webm("AA\"onerror=alert(1)"), "bad-base64"); });
  it("refuses a clip over the cap", async () => { await refused(webm(b64(MAX_VIDEO_BYTES + 1)), "too-large"); });
  it("refuses an answer that is not { mime, data }", async () => { await refused("AAAA", "bad-answer"); });

  it("refuses props with no label", async () => {
    await mount({ source: "evidence" });
    expect(call).not.toHaveBeenCalled();
    expect(events("error")).toEqual([expect.objectContaining({ code: "bad-props" })]);
  });

  it("passes on the handler's own error", async () => {
    answer = () => Promise.reject(new RpcFailure({ code: HANDLER_ERROR, message: "handler failed", data: { code: "not-found", message: "No such file." } }));
    await mount(CLIP);
    expect(box()?.dataset.phase).toBe("failed");
    expect(host.querySelector("[role=note]")?.textContent).toContain("No such file.");
    expect(events("error")).toEqual([expect.objectContaining({ code: "not-found" })]);
  });

  it("falls back when the browser cannot decode the clip", async () => {
    await mount(CLIP);
    video()?.dispatchEvent(new Event("error"));
    await flush();
    expect(video()).toBeNull();
    expect(events("error")).toEqual([expect.objectContaining({ code: "decode" })]);
  });
});

describe("ui-video fetches again", () => {
  it("when rev or args change, not when the label does, and drops a late answer", async () => {
    const slow: ((v: unknown) => void)[] = [];
    answer = () => new Promise((resolve) => { slow.push(resolve); });
    await mount(CLIP);
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "v", name: "label", value: "Other" }] });
    await flush();
    expect(call).toHaveBeenCalledTimes(1);
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "v", name: "rev", value: 2 }] });
    await flush();
    expect(call).toHaveBeenCalledTimes(2);
    slow[1]?.(webm("CCCC"));
    await flush();
    slow[0]?.(webm("AAAA"));
    await flush();
    expect(video()?.getAttribute("src")).toBe("data:video/webm;base64,CCCC");
    expect(video()?.getAttribute("aria-label")).toBe("Other");
  });
});
