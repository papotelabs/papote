// `openExternal`, `copyText` and a toast action's `open` (wiki: Remote rendering, "Leaving the
// view: an address, the clipboard"): what the view checks before it sends, and how the shell's
// `result` settles them.

import { describe, expect, it, vi } from "vitest";
import { COMPONENTS } from "../src/components";
import { COPY_TEXT_MAX_BYTES, copyTextBytes, hrefHost, httpsHref } from "../src/hostActs";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

function started() {
  const { port, posted, shell } = fakePort();
  const v = createView(port);
  shell(init);
  return { v, posted, shell };
}

describe("https addresses", () => {
  it("are the only ones a view may open, user and password refused", () => {
    expect(httpsHref("https://github.com/papotelabs")).toBe("https://github.com/papotelabs");
    expect(httpsHref(" https://a.dev ")).toBe("https://a.dev/");
    for (const url of ["http://a.dev", "javascript:alert(1)", "mailto:a@b.c", "https://u:p@a.dev", "https://", "a.dev", 3, null]) {
      expect(httpsHref(url)).toBeNull();
    }
    expect(hrefHost("https://github.com:8443/x")).toBe("github.com:8443");
    expect(hrefHost("http://github.com")).toBeNull();
  });
});

describe("openExternal", () => {
  it("refuses another scheme before sending anything", async () => {
    const { v, posted } = started();
    const before = posted.length;
    const refused = v.openExternal("http://example.com");
    await expect(refused).rejects.toBeInstanceOf(CallError);
    await expect(refused).rejects.toMatchObject({ code: "not-https" });
    expect(posted).toHaveLength(before);
  });

  it("sends open-external with the next call id and settles on the shell's result", async () => {
    const { v, posted, shell } = started();
    const opened = v.openExternal("https://github.com/papotelabs");
    expect(posted.at(-1)).toEqual({ t: "open-external", id: 1, url: "https://github.com/papotelabs" });
    shell({ t: "result", id: 1, ok: true, value: null });
    await expect(opened).resolves.toBeUndefined();
    const refused = v.openExternal("https://a.dev");
    shell({ t: "result", id: 2, ok: false, error: { code: "no-gesture", message: "Not within a press." } });
    await expect(refused).rejects.toMatchObject({ code: "no-gesture" });
  });
});

describe("copyText", () => {
  it("refuses a text over the limit as it travels, before sending it", async () => {
    const { v, posted } = started();
    const before = posted.length;
    await expect(v.copyText("x".repeat(COPY_TEXT_MAX_BYTES))).rejects.toMatchObject({ code: "too-large" });
    expect(posted).toHaveLength(before);
    expect(copyTextBytes("é\n")).toBe(2 + 2 + 2);
  });

  it("sends copy-text and rejects with the shell's code", async () => {
    const { v, posted, shell } = started();
    const copied = v.copyText("pid 42");
    expect(posted.at(-1)).toEqual({ t: "copy-text", id: 1, text: "pid 42" });
    shell({ t: "result", id: 1, ok: false, error: { code: "not-granted", message: "No clipboard.write." } });
    await expect(copied).rejects.toMatchObject({ code: "not-granted" });
    const waiting = v.copyText("a");
    shell({ t: "dispose" });
    await expect(waiting).rejects.toMatchObject({ code: "disposed" });
  });
});

describe("a toast action's open", () => {
  it("is sent beside the label, and runs nothing in the view when there is no run", () => {
    const { v, posted, shell } = started();
    v.toast("Released", { action: { label: "Notes", open: "https://github.com/x/releases" } });
    expect(posted.at(-1)).toMatchObject({ t: "toast", text: "Released", action: { label: "Notes", open: "https://github.com/x/releases" } });
    const run = vi.fn();
    const id = v.toast("Saved", { action: { label: "Undo", run, open: "https://a.dev/undo" } });
    shell({ t: "toast-action", id });
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("drops an open that is not https, with a warning, and the action with it when it has no run", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const { v, posted } = started();
    v.toast("Released", { action: { label: "Notes", open: "http://example.com" } });
    expect(posted.at(-1)).not.toHaveProperty("action");
    v.toast("Saved", { action: { label: "Undo", run: () => undefined, open: "javascript:x" } });
    expect(posted.at(-1)).toMatchObject({ action: { label: "Undo" } });
    expect(posted.at(-1)).not.toHaveProperty("action.open");
    expect(warn).toHaveBeenCalledTimes(2);
    warn.mockRestore();
  });
});

describe("ui-menu-item", () => {
  it("takes open and copyText", () => {
    expect(COMPONENTS["ui-menu-item"].props).toEqual(expect.arrayContaining(["open", "copyText"]));
  });
});
