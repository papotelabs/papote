// @vitest-environment jsdom
// In a browser tab (no app) the server's policy is `frame-src 'none'`: nothing makes an iframe. A
// fenced block is drawn as plain code, a page view and a frame view as a short "not available in
// the browser" line (state/frames.ts `framesAvailable`).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bmt } from "../src/state/browserModeStrings";
import { drawInFrame, framesAvailable } from "../src/state/frames";
import { FrameDiagram } from "../src/ui/lib/diagrams/MarkdownDiagram";
import { BrowserUnavailable } from "../src/ui/plugins/BrowserUnavailable";
import { PageView, type PageViewProps } from "../src/ui/plugins/PageView";
import { RemoteFrame } from "../src/ui/plugins/RemoteFrame";

let dispose: (() => void) | undefined;
function mount(ui: () => import("solid-js").JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(ui, host);
  return host;
}

/** A production page served over http(s) with no app: browser mode. */
function inBrowser(): void {
  vi.stubEnv("DEV", false);
}

beforeEach(() => {
  inBrowser();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe("framesAvailable", () => {
  it("is false in a browser tab, true in the desktop app and in the dev loop", () => {
    expect(framesAvailable()).toBe(false);
    vi.stubGlobal("isTauri", true);
    expect(framesAvailable()).toBe(true);
    vi.stubGlobal("isTauri", undefined);
    vi.stubEnv("DEV", true);
    expect(framesAvailable()).toBe(true);
  });

  it("makes no frame for a fenced block in a browser tab: the draw is refused", async () => {
    await expect(drawInFrame({ workspace: "w", plugin: "diagrams", frame: "frame.js" }, { lang: "mermaid", source: "graph TD", theme: "light" } as never)).rejects.toThrow(bmt("frame.refused"));
    expect(document.querySelector("iframe")).toBeNull();
  });
});

describe("a fenced block in a browser tab", () => {
  it("is plain code: its source as text, no picture, no reason, no frame", () => {
    const source = "graph TD; A-->B; <script>alert(1)</script>";
    const host = mount(() => createComponent(FrameDiagram, { lang: "mermaid", source, drawer: { workspace: "w", plugin: "diagrams", frame: "frame.js" } }));
    const code = host.querySelector("pre code");
    expect(code?.textContent).toBe(source);
    expect(host.querySelector("pre")?.getAttribute("data-lang")).toBe("mermaid");
    expect(host.querySelector("figure, [data-diagram], [data-diagram-failed], iframe, script")).toBeNull();
    expect(host.querySelector("p")).toBeNull();
  });
});

describe("a page view and a frame view in a browser tab", () => {
  it("shows a short 'not available' line for a page view, mounts nothing, and tells a replacement", () => {
    const onFailed = vi.fn();
    const host = mount(() => createComponent(PageView, { pluginName: "Notes", onFailed } as unknown as PageViewProps));
    expect(host.querySelector("[data-browser-unavailable=view]")).not.toBeNull();
    expect(host.textContent).toContain(bmt("view.title"));
    expect(host.textContent).toContain(bmt("view.text", { plugin: "Notes" }));
    expect(host.querySelector("papote-view, iframe, [data-view-runtime=page]")).toBeNull();
    expect(onFailed).toHaveBeenCalledExactlyOnceWith(bmt("view.reason", { plugin: "Notes" }));
  });

  it("shows the same for a frame view, with no iframe", () => {
    const host = mount(() => createComponent(RemoteFrame, { node: { id: "n", props: { src: "https://example.com" } }, ctx: {} } as never));
    expect(host.querySelector("[data-browser-unavailable=frame]")).not.toBeNull();
    expect(host.textContent).toContain(bmt("frame.text"));
    expect(host.querySelector("iframe")).toBeNull();
  });

  it("needs no callback", () => {
    const host = mount(() => createComponent(BrowserUnavailable, { what: "view" }));
    expect(host.textContent).toContain(bmt("view.title"));
  });
});
