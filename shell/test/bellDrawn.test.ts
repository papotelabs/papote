// @vitest-environment jsdom
// The bell's list drawn: each chip counts what it lists ("+" while older entries are not loaded),
// the workspace filter is the library's picker, an entry's title and body sit on separate lines,
// and a refusal names its plugin as the workspace lists it.

import type { NotificationParams } from "@bindings/NotificationParams";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const NOW = 1_763_300_000_000;
const fake = vi.hoisted(() => ({ entries: [] as unknown[] }));
vi.mock("../src/state/notifications", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  bell: { state: { status: "ready", error: null, more: true, loadingMore: false, get entries() { return fake.entries; } }, markRead: () => Promise.resolve() },
  notificationClock: () => 1_763_300_000_000,
}));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  workspaces: { list: [{ slug: "dev", name: "Dev", plugins: [{ id: "gemini", name: "Gemini" }] }] },
}));

import { ALL_WORKSPACES } from "../src/state/bellRows";
import { BellList } from "../src/ui/frame/BellList";

const entry = (id: string, over: Partial<NotificationParams>): NotificationParams => ({ id, kind: "notice", title: "t", at: NOW - 33 * 60_000, read: false, workspace: "dev", ...over });

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

describe("the bell's list", () => {
  it("counts each chip, and draws a refusal's title, body, plugin and time on their own", () => {
    fake.entries = [
      entry("n_1", { title: "Gemini could not run gemini", body: "It is not among its permissions.", refused: { plugin: "gemini", resource: "program", target: "gemini" } }),
      entry("n_2", { kind: "needs-you", title: "Diet plan", read: true, conversation: "c_1" }),
      entry("n_3", { kind: "needs-you", title: "Old", read: true, settled: { status: "answered", at: NOW } }),
      entry("n_4", { kind: "turn-finished", title: "Tell me", workspace: "mkt" }),
    ];
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(BellList, { filter: "all", onFilter: () => undefined, workspace: "dev", onWorkspace: () => undefined, onDone: () => undefined }), host);
    const chip = (f: string) => host.querySelector(`[data-filter='${f}']`)?.textContent;
    expect([chip("all"), chip("unread"), chip("needs-you")]).toEqual(["All · 3+", "Unread · 1+", "Needs you · 1+"]);
    expect(host.querySelector("select")).toBeNull();
    expect(host.querySelector("[data-filter='workspace']")?.textContent).toContain("Dev");
    expect(ALL_WORKSPACES).not.toBe("dev");

    const refusal = host.querySelector("[data-entry='n_1']");
    expect(refusal?.querySelector("b")?.textContent).toBe("Gemini could not run gemini");
    expect(refusal?.querySelector("[data-part='entry-body']")?.textContent).toBe("It is not among its permissions.");
    expect(refusal?.querySelector("#bell-text-n_1")?.textContent).not.toContain(": ");
    expect(refusal?.querySelector("#bell-meta-n_1")?.textContent).toBe("Dev · Gemini · 33 min. ago");
    expect(refusal?.querySelector("[data-action='entry-plugin-settings']")?.textContent).toBe("Open Gemini settings");
    expect(host.querySelector("#bell-text-n_2")?.textContent).toBe("Diet plan needs you");
    expect(host.querySelector("#bell-text-n_3")?.textContent).toBe("Old needed you");
  });
});
