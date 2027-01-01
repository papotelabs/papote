// @vitest-environment jsdom
// A tab's pane and its page take turns in a narrow work area (ui/frame/WorkArea.tsx, paneTurns.ts,
// state/paneTurn.ts): QA saw the Changes and Review panes stacked above the diff at 400px, leaving
// it a strip of 18 to 57px. The address decides the turn; a pane's view opening a file shows the
// page, the focus following; the page's button back, the open pane's rail button and a page's
// route naming the pane bring the list back, the focus on the row it came from; what stays in the
// list moves nothing. Wide, both stand side by side and the rail closes the pane as before. jsdom
// lays nothing out: the work area's width is given, and the views are stand-ins that keep their
// `navigate`.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { NavigateMessage } from "../src/plugins/protocol";

const views = vi.hoisted(() => ({ nav: new Map<string, (m: NavigateMessage) => void>() }));
vi.mock("../src/ui/plugins/RemoteView", () => ({
  RemoteView: (p: { slot: string; onNavigate: (m: NavigateMessage) => void }) => {
    views.nav.set(p.slot, p.onNavigate);
    const row = document.createElement("button");
    row.dataset.view = p.slot;
    row.textContent = p.slot === "shell.pane" ? "a.txt" : "diff";
    return row;
  },
}));
vi.mock("../src/ui/plugins/WandButton", () => ({ WandButton: () => document.createElement("span") }));

const grant = { plugin: "git" } as unknown as PluginGrant;
const git: PluginView = {
  id: "git", name: "Git", version: "0.1.0", description: "", added: grant, state: "running", keepAlive: false, error: null,
  keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [{ id: "git", title: "Git", view: "tab.js" }], status: [], cards: [],
  panes: [{ id: "changes", title: "Changes", bar: "tab:git", view: "c.js" }, { id: "review", title: "Review", bar: "tab:git", view: "r.js" }],
  commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
};
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: { git } } }),
}));

const { WorkArea } = await import("../src/ui/frame/WorkArea");
const { navigate, paneParam, route } = await import("../src/state/router");
const { paneTurn } = await import("../src/state/paneTurn");

let width = 400;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get(this: HTMLElement) { return this.dataset.part === "work-box" ? width : 0; } });
});
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; views.nav.clear(); width = 400; });

function mount(address: string): HTMLElement {
  navigate(address, { exact: true });
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(WorkArea, { slug: "ws", name: "WS" }), host);
  return host;
}
const pane = (host: HTMLElement) => host.querySelector<HTMLElement>("#tab-pane");
const page = (host: HTMLElement) => host.querySelector<HTMLElement>('[data-part="work-page"]');
const back = (host: HTMLElement) => host.querySelector<HTMLElement>('[data-action="pane-back"]');
const paneRow = (host: HTMLElement) => host.querySelector<HTMLElement>('#tab-pane [data-view="shell.pane"]');
const paneNav = (m: Omit<NavigateMessage, "t">) => { views.nav.get("shell.pane")?.({ t: "navigate", ...m }); };
const pageNav = (m: Omit<NavigateMessage, "t">) => { views.nav.get("shell.tab")?.({ t: "navigate", ...m }); };

describe("a narrow work area", () => {
  it("shows the pane's list when the address opens nothing, the page laid aside, with no way back to draw", () => {
    const host = mount("/w/ws/git");
    expect(paneTurn()).toBe("list");
    expect(page(host)?.hasAttribute("data-turn-away")).toBe(true);
    expect(page(host)?.className).toContain("@max-[40rem]/page:invisible");
    expect(pane(host)?.hasAttribute("data-turn-away")).toBe(false);
    expect(back(host)).toBeNull();
    // The page stays mounted: its view and what was typed in it are kept.
    expect(host.querySelector('[data-view="shell.tab"]')).not.toBeNull();
  });

  it("shows the page when the address names a file", () => {
    const host = mount("/w/ws/git/src/a.txt");
    expect(paneTurn()).toBe("page");
    expect(pane(host)?.hasAttribute("data-turn-away")).toBe(true);
    expect(page(host)?.hasAttribute("data-turn-away")).toBe(false);
    expect(back(host)?.textContent).toBe("Back to Changes");
  });

  it("shows the page with the focus when the pane opens a file, and the list with the focus on its row from the button back", async () => {
    const host = mount("/w/ws/git");
    paneRow(host)?.focus();
    paneNav({ route: "/w/ws/git/src/a.txt" });
    expect(route()).toMatchObject({ tab: "git", path: ["src", "a.txt"] });
    expect(paneTurn()).toBe("page");
    await vi.waitFor(() => { expect(document.activeElement?.id).toBe("work-area"); });
    back(host)?.click();
    expect(paneTurn()).toBe("list");
    await vi.waitFor(() => { expect(document.activeElement).toBe(paneRow(host)); });
    // The same file chosen again shows the page again, though the address does not move.
    paneNav({ route: "/w/ws/git/src/a.txt" });
    expect(paneTurn()).toBe("page");
  });

  it("leads from the pane's head to the tab's own page with nothing open (Git's History), and back", async () => {
    const host = mount("/w/ws/git");
    const show = host.querySelector<HTMLElement>('#tab-pane [data-action="pane-show-page"]');
    expect(show?.textContent).toBe("Show Git");
    // Drawn only while the two take turns, in the place of the lender's name. Not by a plain
    // `hidden`, which the button's own `inline-flex` beats.
    expect(show?.className).toContain("@min-[40rem]/page:hidden");
    expect(show?.classList.contains("hidden")).toBe(false);
    expect(host.querySelector("[data-pane-lender]")?.className).toContain("@max-[40rem]/page:hidden");
    show?.focus();
    show?.click();
    expect(paneTurn()).toBe("page");
    expect(route()).toMatchObject({ tab: "git", path: [] });
    await vi.waitFor(() => { expect(document.activeElement?.id).toBe("work-area"); });
    back(host)?.click();
    expect(paneTurn()).toBe("list");
    await vi.waitFor(() => { expect(document.activeElement).toBe(show); });
  });

  it("takes the focus along when the address alone turns it away (Back, a link)", async () => {
    const host = mount("/w/ws/git/src/a.txt");
    host.querySelector<HTMLElement>('[data-view="shell.tab"]')?.focus();
    navigate("/w/ws/git", { exact: true });
    expect(paneTurn()).toBe("list");
    // Into the list (no row was left: its first control).
    await vi.waitFor(() => { expect(document.activeElement?.closest("#tab-pane")).toBe(pane(host)); });
    navigate("/w/ws/git/src/a.txt", { exact: true });
    expect(paneTurn()).toBe("page");
    await vi.waitFor(() => { expect(document.activeElement?.id).toBe("work-area"); });
  });

  it("stays on the list for what the pane does there: nothing navigated, or no file named", () => {
    mount("/w/ws/git");
    paneNav({ route: "/w/ws/git?view=review" });
    expect(paneTurn()).toBe("list");
  });

  it("brings the list back when the page's route names a pane (Show the list of files)", () => {
    mount("/w/ws/git/src/a.txt?pane=git:review");
    expect(paneTurn()).toBe("page");
    pageNav({ path: ["src", "b.txt"] });
    expect(paneTurn()).toBe("page");
    pageNav({ route: "/w/ws/git/src/b.txt?pane=git:review" });
    expect(paneTurn()).toBe("list");
  });

  it("brings the list back from the open pane's rail button, rather than close the pane", () => {
    const host = mount("/w/ws/git/src/a.txt");
    const button = host.querySelector<HTMLElement>('[data-slot="shell.panes"] [aria-pressed="true"]');
    button?.click();
    expect(paneTurn()).toBe("list");
    expect(paneParam()).not.toBe("none");
    // Another pane's button opens that pane's list.
    paneNav({ route: "/w/ws/git/src/a.txt" });
    expect(paneTurn()).toBe("page");
    const other = host.querySelector<HTMLElement>('[data-slot="shell.panes"] [aria-pressed="false"]');
    expect(other).not.toBeNull();
    other?.click();
    expect(paneParam()).toBe("git:review");
    expect(paneTurn()).toBe("list");
  });
});

describe("a wide work area", () => {
  it("shows both side by side, moving no focus, and the open pane's rail button closes it as before", async () => {
    width = 900;
    const host = mount("/w/ws/git");
    const row = paneRow(host);
    row?.focus();
    paneNav({ route: "/w/ws/git/src/a.txt" });
    await Promise.resolve();
    await Promise.resolve();
    expect(document.activeElement).toBe(row);
    host.querySelector<HTMLElement>('[data-slot="shell.panes"] [aria-pressed="true"]')?.click();
    expect(paneParam()).toBe("none");
    expect(page(host)?.hasAttribute("data-turn-away")).toBe(false);
  });
});
