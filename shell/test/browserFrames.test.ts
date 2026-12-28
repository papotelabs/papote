// @vitest-environment jsdom
// In a browser tab (no app) the server's policy is `frame-src 'none'`: nothing makes an iframe. A
// fenced block is drawn as plain code, a page view and a frame view as a short "not available in
// the browser" line (state/frames.ts `framesAvailable`). Browser mode is decided when api/launch.ts
// is evaluated, so each test loads the shell's modules fresh, after the environment is set.

import type { JSX } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PageViewProps } from "../src/ui/plugins/PageView";

// Each test evaluates the shell's modules again, which takes seconds on a busy machine.
vi.setConfig({ testTimeout: 30_000 });

let dispose: (() => void) | undefined;

/** The shell's modules, evaluated now: a production page over http(s) with no app is browser mode; the options set the other places. */
async function load(place: { dev?: boolean; tauri?: boolean } = {}) {
  vi.resetModules();
  vi.stubEnv("DEV", place.dev === true);
  vi.stubGlobal("isTauri", place.tauri === true ? true : undefined);
  const { createComponent } = await import("solid-js");
  const { render } = await import("solid-js/web");
  const { bmt } = await import("../src/state/browserModeStrings");
  const frames = await import("../src/state/frames");
  const { FrameDiagram } = await import("../src/ui/lib/diagrams/MarkdownDiagram");
  const { BrowserUnavailable } = await import("../src/ui/plugins/BrowserUnavailable");
  const { PageView } = await import("../src/ui/plugins/PageView");
  const { RemoteFrame } = await import("../src/ui/plugins/RemoteFrame");
  function mount(ui: () => JSX.Element): HTMLElement {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(ui, host);
    return host;
  }
  return { createComponent, bmt, ...frames, FrameDiagram, BrowserUnavailable, PageView, RemoteFrame, mount };
}

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe("framesAvailable", () => {
  it("is false in a browser tab, true in the desktop app and in the dev loop", async () => {
    // Only the module under test, so three fresh loads stay quick on a busy machine.
    const framesIn = async (place: { dev?: boolean; tauri?: boolean }) => {
      vi.resetModules();
      vi.stubEnv("DEV", place.dev === true);
      vi.stubGlobal("isTauri", place.tauri === true ? true : undefined);
      return (await import("../src/state/frames")).framesAvailable();
    };
    expect(await framesIn({})).toBe(false);
    expect(await framesIn({ tauri: true })).toBe(true);
    expect(await framesIn({ dev: true })).toBe(true);
  }, 30_000);

  it("makes no frame for a fenced block in a browser tab: the draw is refused", async () => {
    const m = await load();
    await expect(m.drawInFrame({ workspace: "w", plugin: "diagrams", frame: "frame.js" }, { lang: "mermaid", source: "graph TD", theme: "light" } as never)).rejects.toThrow(m.bmt("frame.refused"));
    expect(document.querySelector("iframe")).toBeNull();
  });
});

describe("a fenced block in a browser tab", () => {
  it("is plain code: its source as text, no picture, no reason, no frame", async () => {
    const m = await load();
    const source = "graph TD; A-->B; <script>alert(1)</script>";
    const host = m.mount(() => m.createComponent(m.FrameDiagram, { lang: "mermaid", source, drawer: { workspace: "w", plugin: "diagrams", frame: "frame.js" } }));
    const code = host.querySelector("pre code");
    expect(code?.textContent).toBe(source);
    expect(host.querySelector("pre")?.getAttribute("data-lang")).toBe("mermaid");
    // A scrollable box the keyboard reaches, named for a screen reader.
    expect(host.querySelector("pre")?.getAttribute("tabindex")).toBe("0");
    expect(host.querySelector("pre")?.getAttribute("role")).toBe("group");
    expect(host.querySelector("pre")?.getAttribute("aria-label")).toBeTruthy();
    expect(host.querySelector("figure, [data-diagram], [data-diagram-failed], iframe, script")).toBeNull();
    expect(host.querySelector("p")).toBeNull();
  });
});

describe("a page view and a frame view in a browser tab", () => {
  let m: Awaited<ReturnType<typeof load>>;
  beforeEach(async () => {
    m = await load();
  });

  it("shows a short 'not available' line for a page view, mounts nothing, and tells a replacement", () => {
    const onFailed = vi.fn();
    const host = m.mount(() => m.createComponent(m.PageView, { pluginName: "Notes", onFailed } as unknown as PageViewProps));
    expect(host.querySelector("[data-browser-unavailable=view]")).not.toBeNull();
    expect(host.textContent).toContain(m.bmt("view.title"));
    expect(host.textContent).toContain(m.bmt("view.text", { plugin: "Notes" }));
    expect(host.querySelector("papote-view, iframe, [data-view-runtime=page]")).toBeNull();
    expect(onFailed).toHaveBeenCalledExactlyOnceWith(m.bmt("view.reason", { plugin: "Notes" }));
  });

  it("shows the same for a frame view, with no iframe", () => {
    const host = m.mount(() => m.createComponent(m.RemoteFrame, { node: { id: "n", props: { src: "https://example.com" } }, ctx: {} } as never));
    expect(host.querySelector("[data-browser-unavailable=frame]")).not.toBeNull();
    expect(host.textContent).toContain(m.bmt("frame.text"));
    expect(host.querySelector("iframe")).toBeNull();
  });

  it("needs no callback", () => {
    const host = m.mount(() => m.createComponent(m.BrowserUnavailable, { what: "view" }));
    expect(host.textContent).toContain(m.bmt("view.title"));
  });
});
