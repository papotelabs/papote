import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const openUrl = vi.hoisted(() => vi.fn<(url: string) => Promise<void>>());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

import { isTauri, onExternalClick, openExternal } from "../src/state/external";

const windowOpen = vi.fn();

function click(init: { button?: number; ctrlKey?: boolean } = {}) {
  let prevented = false;
  const event = {
    button: init.button ?? 0,
    ctrlKey: init.ctrlKey ?? false,
    preventDefault: () => { prevented = true; },
  } as unknown as MouseEvent;
  return { event, prevented: () => prevented };
}

beforeEach(() => {
  openUrl.mockReset();
  openUrl.mockResolvedValue(undefined);
  windowOpen.mockReset();
  vi.stubGlobal("window", { open: windowOpen });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

const REFUSED = [
  "http://example.com/",
  "javascript:alert(1)",
  "JaVaScRiPt:alert(1)",
  "file:///C:/Windows/system32/calc.exe",
  "data:text/html,<script>alert(1)</script>",
  "https://user:pass@example.com/",
  "https://user@example.com/",
  "not a url",
  "",
  `https://example.com/${"x".repeat(3000)}`,
];

describe("openExternal", () => {
  it("refuses anything but a well-formed https address, in a browser and in Tauri", async () => {
    for (const tauri of [false, true]) {
      if (tauri) vi.stubGlobal("isTauri", true);
      for (const url of REFUSED) {
        expect(await openExternal(url), url).toBe("refused");
      }
    }
    expect(openUrl).not.toHaveBeenCalled();
    expect(windowOpen).not.toHaveBeenCalled();
  });

  it("opens a new window with no opener in a browser", async () => {
    expect(isTauri()).toBe(false);
    expect(await openExternal("https://papote.dev/docs")).toBe("browser");
    expect(windowOpen).toHaveBeenCalledWith("https://papote.dev/docs", "_blank", "noopener,noreferrer");
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("goes through the opener plugin in Tauri, with the parsed address", async () => {
    vi.stubGlobal("isTauri", true);
    expect(isTauri()).toBe(true);
    expect(await openExternal(" https://PAPOTE.dev/a b ")).toBe("tauri");
    expect(openUrl).toHaveBeenCalledWith("https://papote.dev/a%20b");
    expect(windowOpen).not.toHaveBeenCalled();
  });

  it("says when the plugin fails, without throwing", async () => {
    vi.stubGlobal("isTauri", true);
    openUrl.mockRejectedValueOnce(new Error("not allowed by capability"));
    const log = vi.spyOn(console, "error").mockImplementation(() => undefined);
    expect(await openExternal("https://papote.dev/")).toBe("failed");
    expect(log).toHaveBeenCalledOnce();
    log.mockRestore();
  });

  it("does not take a truthy isTauri that is not true", () => {
    vi.stubGlobal("isTauri", "yes");
    expect(isTauri()).toBe(false);
  });
});

describe("onExternalClick", () => {
  it("lets the link act in a browser, modified clicks included", () => {
    for (const init of [{}, { ctrlKey: true }, { button: 1 }]) {
      const c = click(init);
      onExternalClick(c.event, "https://papote.dev/");
      expect(c.prevented()).toBe(false);
    }
    expect(openUrl).not.toHaveBeenCalled();
    expect(windowOpen).not.toHaveBeenCalled();
  });

  it("opens through the plugin in Tauri for left and middle clicks, modified or not", async () => {
    vi.stubGlobal("isTauri", true);
    for (const init of [{}, { ctrlKey: true }, { button: 1 }]) {
      const c = click(init);
      onExternalClick(c.event, "https://papote.dev/");
      expect(c.prevented()).toBe(true);
    }
    await vi.waitFor(() => { expect(openUrl).toHaveBeenCalledTimes(3); });
    expect(windowOpen).not.toHaveBeenCalled();
  });

  it("leaves the right button's menu alone", () => {
    vi.stubGlobal("isTauri", true);
    const c = click({ button: 2 });
    onExternalClick(c.event, "https://papote.dev/");
    expect(c.prevented()).toBe(false);
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("opens nothing for a refused address, anywhere", () => {
    for (const tauri of [false, true]) {
      if (tauri) vi.stubGlobal("isTauri", true);
      const c = click();
      onExternalClick(c.event, "javascript:alert(1)");
      expect(c.prevented()).toBe(true);
    }
    expect(openUrl).not.toHaveBeenCalled();
    expect(windowOpen).not.toHaveBeenCalled();
  });
});
