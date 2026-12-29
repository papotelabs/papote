// @vitest-environment jsdom
// The robot of the top bar drawn in a page (ui/frame/AgentsMenu.tsx, AgentsList.tsx): its count and
// dot, its name, the dropdown's groups and rows, the scope toggle, its keys, where a row leads, and
// the loading, error, not connected and empty states.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { AgentsScope } from "../src/state/agentsMenu";
import { navigate } from "../src/state/router";
import { AGENT_ROWS } from "../src/ui/frame/AgentsList";
import { AGENTS_POP_ID, AgentsMenu, type AgentsMenuProps } from "../src/ui/frame/AgentsMenu";
import { conversation } from "./runningFixtures";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

type Shown = Omit<AgentsMenuProps, "onScope" | "onOpen">;
const byId = (rows: Conversation[]) => Object.fromEntries(rows.map((c) => [c.id, c]));
const titled = (c: Conversation, title: string, more: Partial<Conversation> = {}): Conversation => ({ ...c, title, ...more });

/** One needs you and two work in Dev, one needs you in Diet plan, one works outside any workspace. */
const ROWS = byId([
  titled(conversation("n1", "dev", "needs-you"), "Fix the login", { createdAt: 3 }),
  titled(conversation("w1", "dev", "working"), "Write the tests", { createdAt: 2 }),
  titled(conversation("w2", "dev", "working"), "", { createdAt: 1 }),
  titled(conversation("n2", "diet", "needs-you"), "Weekly menu", { createdAt: 5 }),
  titled(conversation("w3", "dev", "working"), "Loose end", { workspace: null, createdAt: 0 }),
  conversation("idle", "dev", "your-turn"),
]);

function mount(initial: Partial<Shown> = {}) {
  const [shown, setShown] = createSignal<Shown>({
    workspace: "dev",
    workspaces: [{ slug: "dev", name: "Dev" }, { slug: "diet", name: "Diet plan" }],
    scope: "workspace",
    status: "ready",
    error: null,
    conversations: ROWS,
    connected: true,
    open: false,
    ...initial,
  });
  const scopes: AgentsScope[] = [];
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () =>
      createComponent(AgentsMenu, {
        get workspace() { return shown().workspace; },
        get workspaces() { return shown().workspaces; },
        get scope() { return shown().scope; },
        get status() { return shown().status; },
        get error() { return shown().error; },
        get conversations() { return shown().conversations; },
        get connected() { return shown().connected; },
        get open() { return shown().open; },
        onOpen: (open: boolean) => { setShown((s) => ({ ...s, open })); },
        onScope: (scope: AgentsScope) => { scopes.push(scope); setShown((s) => ({ ...s, scope })); },
      }),
    host,
  );
  const button = host.querySelector<HTMLButtonElement>('[data-action="open-agents"]');
  if (!button) throw new Error("the robot drew no button");
  const pop = () => document.getElementById(AGENTS_POP_ID);
  return {
    host,
    button,
    scopes,
    pop,
    set: (next: Partial<Shown>) => { setShown((s) => ({ ...s, ...next })); },
    part: (name: string) => (pop() ?? host).querySelector<HTMLElement>(`[data-part="${name}"]`),
    rows: () => [...(pop()?.querySelectorAll<HTMLAnchorElement>(AGENT_ROWS) ?? [])],
    group: (state: string) => pop()?.querySelector<HTMLElement>(`[data-group="${state}"]`) ?? null,
  };
}

/** Lets the overlay's frame (focus) and the effects run. */
async function drawn(): Promise<void> {
  await new Promise((resolve) => { requestAnimationFrame(() => { resolve(null); }); });
  await Promise.resolve();
}

const key = (name: string) => {
  const e = new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true });
  (document.activeElement ?? document.body).dispatchEvent(e);
  return e;
};

describe("the robot's button", () => {
  it("has neither count nor dot while nothing waits or works", () => {
    const t = mount({ conversations: byId([conversation("idle", "dev", "done")]) });
    expect(t.button.getAttribute("aria-label")).toBe("Active conversations");
    expect(t.button.querySelector('[data-icon="bot"]')).not.toBeNull();
    expect(t.part("agents-need")).toBeNull();
    expect(t.part("agents-working")).toBeNull();
    expect(t.button.getAttribute("aria-haspopup")).toBe("dialog");
    expect(t.button.getAttribute("aria-expanded")).toBe("false");
    expect(t.button.hasAttribute("aria-controls")).toBe(false);
  });

  it("has one dot and no number: the need one while any waits, else the working one; its name keeps the counts", () => {
    const t = mount();
    expect(t.part("agents-need")?.textContent).toBe("");
    expect(t.part("agents-need")?.getAttribute("aria-hidden")).toBe("true");
    expect(t.part("agents-working")).toBeNull();
    expect(t.button.getAttribute("aria-label")).toBe("Active conversations: 1 needs you and 2 working");
    expect(t.button.dataset.needsYou).toBe("1");
    expect(t.button.dataset.working).toBe("2");
    t.set({ scope: "all" });
    expect(t.button.getAttribute("aria-label")).toBe("Active conversations: 2 need you and 3 working");
    t.set({ conversations: byId([conversation("n", "dev", "needs-you")]) });
    expect(t.part("agents-need")).not.toBeNull();
    expect(t.part("agents-working")).toBeNull();
    t.set({ conversations: byId([conversation("w", "dev", "working")]) });
    expect(t.part("agents-need")).toBeNull();
    expect(t.part("agents-working")).not.toBeNull();
  });

  it("pulses its dot only where motion is welcome", () => {
    const t = mount({ conversations: byId([conversation("w", "dev", "working")]) });
    expect(t.part("agents-working")?.className).toContain("motion-safe:animate-pulse");
    expect(t.part("agents-working")?.className).not.toMatch(/(^|\s)animate-pulse/);
  });
});

describe("the robot's dropdown", () => {
  it("opens on a press with focus in it, and lists the workspace's conversations in two groups", async () => {
    const t = mount();
    expect(t.pop()).toBeNull();
    t.button.focus();
    t.button.click();
    await drawn();
    const pop = t.pop();
    expect(pop?.getAttribute("role")).toBe("dialog");
    // The popover says what it lists, as the robot, its heading and its Close do.
    expect(pop?.getAttribute("aria-label")).toBe("Active conversations");
    expect(pop?.querySelector("h3")?.textContent).toBe("Active conversations");
    expect(pop?.querySelector('[data-action="agents-close"]')?.getAttribute("aria-label")).toBe("Close the list");
    expect(t.button.getAttribute("aria-expanded")).toBe("true");
    expect(t.button.getAttribute("aria-controls")).toBe(AGENTS_POP_ID);
    expect(pop?.contains(document.activeElement)).toBe(true);
    const needs = t.group("needs-you");
    const working = t.group("working");
    expect(needs?.querySelector("h4")?.textContent).toBe("Needs you · 1");
    expect(needs?.getAttribute("aria-labelledby")).toBe(needs?.querySelector("h4")?.id);
    expect(working?.querySelector("h4")?.textContent).toBe("Working · 2");
    expect(t.rows().map((r) => `${String(r.dataset.state)} ${String(r.dataset.conversation)}`)).toEqual(["needs-you n1", "working w1", "working w2"]);
    // The title, "Untitled conversation" without one, and no workspace beside it: they are all this one's.
    expect(t.rows().map((r) => r.textContent.trim())).toEqual(["⏸Fix the login", "◐Write the tests", "◐Untitled conversation"]);
  });

  it("says which working conversation waits for a place, in words and with a mark that stands still", async () => {
    const waiting = titled(conversation("w1", "dev", "working"), "Write the tests", { createdAt: 2, waitingForPlaceSince: 50 });
    const t = mount({ open: true, conversations: { ...ROWS, w1: waiting } });
    await drawn();
    const row = (id: string) => t.rows().find((r) => r.dataset.conversation === id);
    // Still in Working, counted with it, and opened as any row.
    expect(t.group("working")?.querySelector("h4")?.textContent).toBe("Working · 2");
    expect(t.button.dataset.working).toBe("2");
    expect(row("w1")?.dataset.state).toBe("working");
    expect(row("w1")?.dataset.waiting).toBe("place");
    expect(row("w1")?.getAttribute("href")).toBe(row("w2")?.getAttribute("href")?.replace("w2", "w1"));
    expect(row("w1")?.querySelector('[data-part="agents-waiting"]')?.textContent).toBe("Waiting for a place");
    expect(row("w1")?.textContent.trim().startsWith("◌Write the tests")).toBe(true);
    expect(row("w1")?.querySelector('[aria-hidden="true"]')?.innerHTML).not.toContain("animate");
    // A working row that runs keeps its turning mark and says nothing more; so does one that needs the person.
    expect(row("w2")?.textContent.trim()).toBe("◐Untitled conversation");
    expect(row("w2")?.hasAttribute("data-waiting")).toBe(false);
    expect(row("w2")?.querySelector('[aria-hidden="true"]')?.innerHTML).toContain("animate");
    expect(row("n1")?.querySelector('[data-part="agents-waiting"]')).toBeNull();
    // The wait over: the row itself, back to Working's mark.
    const before = row("w1");
    t.set({ conversations: ROWS });
    expect(row("w1")).toBe(before);
    expect(row("w1")?.textContent.trim()).toBe("◐Write the tests");
    expect(row("w1")?.hasAttribute("data-waiting")).toBe(false);
  });

  it("never cuts a title on its line: it wraps on three lines at most, whole in its title", async () => {
    const long = "Needs your answer about the release checklist before the build goes on";
    const t = mount({ open: true, scope: "all", conversations: byId([titled(conversation("n1", "dev", "needs-you"), long)]) });
    await drawn();
    const title = t.rows()[0]?.querySelector<HTMLElement>("[title]");
    expect(title?.textContent).toBe(long);
    expect(title?.title).toBe(long);
    const classes = title?.className.split(/\s+/) ?? [];
    expect(classes).toEqual(expect.arrayContaining(["line-clamp-3", "[overflow-wrap:anywhere]"]));
    expect(classes).not.toContain("truncate");
    // Its workspace's name is under it, in the same column, so it takes none of the title's width.
    expect(title?.parentElement?.lastElementChild?.textContent).toBe("Dev");
    expect(title?.parentElement?.className).toContain("flex-col");
  });

  it("names each row's workspace when every workspace shows", async () => {
    const t = mount({ scope: "all", open: true, workspaces: [{ slug: "dev", name: "Dev" }] });
    await drawn();
    const text = (id: string) => t.rows().find((r) => r.dataset.conversation === id)?.textContent ?? "";
    expect(text("n1")).toContain("Dev");
    // A workspace the list does not know yet goes by its slug.
    expect(text("n2")).toContain("diet");
    expect(text("w3")).toContain("Outside any workspace");
    expect(t.rows().map((r) => r.dataset.conversation)).toEqual(["n2", "n1", "w1", "w2", "w3"]);
  });

  it("switches between this workspace and all with its toggle, which a page outside any workspace lacks", async () => {
    const t = mount({ open: true });
    await drawn();
    const chip = (scope: string) => t.pop()?.querySelector<HTMLButtonElement>(`[data-scope="${scope}"]`);
    expect(chip("workspace")?.textContent).toBe("This workspace");
    expect(chip("workspace")?.getAttribute("aria-pressed")).toBe("true");
    expect(chip("all")?.getAttribute("aria-pressed")).toBe("false");
    chip("all")?.click();
    expect(t.scopes).toEqual(["all"]);
    expect(chip("all")?.getAttribute("aria-pressed")).toBe("true");
    expect(t.rows()).toHaveLength(5);
    chip("workspace")?.click();
    expect(t.scopes).toEqual(["all", "workspace"]);
    expect(t.rows()).toHaveLength(3);
    t.set({ workspace: null, scope: "all" });
    expect(chip("all")).toBeFalsy();
    expect(t.rows()).toHaveLength(5);
  });

  it("closes on Escape, on its Close and on a press outside, with focus back on the robot", async () => {
    const t = mount();
    t.button.focus();
    t.button.click();
    await drawn();
    key("Escape");
    await drawn();
    expect(t.pop()).toBeNull();
    expect(document.activeElement).toBe(t.button);

    t.button.click();
    await drawn();
    t.pop()?.querySelector<HTMLButtonElement>('[data-action="agents-close"]')?.click();
    await drawn();
    expect(t.pop()).toBeNull();
    expect(document.activeElement).toBe(t.button);

    t.button.click();
    await drawn();
    // A press in it is not outside it.
    t.pop()?.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(t.pop()).not.toBeNull();
    document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    await drawn();
    expect(t.pop()).toBeNull();
    // A second press on the robot closes it too.
    t.button.click();
    t.button.click();
    await drawn();
    expect(t.pop()).toBeNull();
  });

  it("moves among its rows with the arrows, Home and End, around its ends", async () => {
    const t = mount();
    t.button.focus();
    t.button.click();
    await drawn();
    const at = () => (document.activeElement as HTMLElement).dataset.conversation;
    // From the head, ↓ reaches the first row.
    expect(at()).toBeUndefined();
    expect(key("ArrowDown").defaultPrevented).toBe(true);
    expect(at()).toBe("n1");
    key("ArrowDown");
    expect(at()).toBe("w1");
    key("End");
    expect(at()).toBe("w2");
    key("ArrowDown");
    expect(at()).toBe("n1");
    key("ArrowUp");
    expect(at()).toBe("w2");
    key("Home");
    expect(at()).toBe("n1");
    // Any other key is left alone.
    expect(key("a").defaultPrevented).toBe(false);
    expect(at()).toBe("n1");
    // From the head, ↑ reaches the last row.
    t.pop()?.querySelector<HTMLButtonElement>('[data-action="agents-close"]')?.focus();
    key("ArrowUp");
    expect(at()).toBe("w2");
    // With no row, the arrows do nothing.
    t.set({ conversations: {} });
    t.pop()?.querySelector<HTMLButtonElement>('[data-action="agents-close"]')?.focus();
    expect(key("ArrowDown").defaultPrevented).toBe(false);
  });

  it("opens a row's conversation and closes; a press for a new tab leaves it open", async () => {
    navigate("/w/dev/files?pane=tree");
    const t = mount({ scope: "all", open: true });
    await drawn();
    const row = (id: string) => t.pop()?.querySelector<HTMLAnchorElement>(`[data-conversation="${id}"]`);
    // In place on the tab shown for this workspace's; the other's own address; Home outside any.
    expect(row("n1")?.getAttribute("href")).toBe("/w/dev/files?pane=tree&c=n1");
    expect(row("n2")?.getAttribute("href")).toBe("/w/diet?c=n2");
    expect(row("w3")?.getAttribute("href")).toBe("/?c=w3");

    // The browser's own press: nothing here follows it. (jsdom opens no tab: its default is stopped after.)
    const stop = (e: Event) => { e.preventDefault(); };
    window.addEventListener("click", stop);
    row("n1")?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: true }));
    window.removeEventListener("click", stop);
    expect(t.pop()).not.toBeNull();
    expect(window.location.search).toBe("?pane=tree");

    row("n1")?.click();
    await drawn();
    expect(t.pop()).toBeNull();
    expect(`${window.location.pathname}${window.location.search}`).toBe("/w/dev/files?pane=tree&c=n1");
    navigate("/");
  });

  it("keeps a row while its conversation's header changes, and drops it when its state does", async () => {
    const t = mount({ open: true });
    await drawn();
    const row = () => t.pop()?.querySelector(`[data-conversation="w1"]`);
    const before = row();
    t.set({ conversations: { ...ROWS, w1: titled(conversation("w1", "dev", "working"), "Write more tests", { createdAt: 2, updatedAt: 99 }) } });
    expect(row()).toBe(before);
    expect(before?.textContent).toContain("Write more tests");
    t.set({ conversations: { ...ROWS, w1: conversation("w1", "dev", "done"), w2: null } });
    expect(row()).toBeNull();
    // One group left empty says so under its heading.
    expect(t.group("working")?.querySelector("h4")?.textContent).toBe("Working · 0");
    expect(t.group("working")?.querySelector('[data-part="agents-none"]')?.textContent).toBe("No conversation is working.");
    t.set({ conversations: byId([conversation("w", "dev", "working")]) });
    expect(t.group("needs-you")?.querySelector('[data-part="agents-none"]')?.textContent).toBe("No conversation is waiting on you.");
  });
});

describe("the dropdown's other states", () => {
  it("says nothing runs or waits, and where", async () => {
    const t = mount({ open: true, conversations: {} });
    await drawn();
    expect(t.part("agents-empty")?.querySelector("b")?.textContent).toBe("Nothing running, nothing waiting on you");
    expect(t.part("agents-empty")?.querySelector("p")?.textContent).toBe("In Dev. All workspaces shows the others.");
    expect(t.group("working")).toBeNull();
    t.set({ scope: "all" });
    expect(t.part("agents-empty")?.querySelector("p")?.textContent).toBe("In any workspace.");
  });

  it("names the workspace shown now when it changes while the dropdown stays open", async () => {
    const t = mount({ open: true, conversations: {} });
    await drawn();
    t.set({ workspace: "diet" });
    expect(t.part("agents-empty")?.querySelector("p")?.textContent).toBe("In Diet plan. All workspaces shows the others.");
  });

  it("says the headers load, with no count meanwhile", async () => {
    const t = mount({ open: true, status: "loading", conversations: undefined });
    await drawn();
    expect(t.part("agents-loading")?.textContent).toContain("Loading conversations…");
    expect(t.host.querySelector('[data-part="agents-need"]')).toBeNull();
    expect(t.part("agents-empty")).toBeNull();
  });

  it("says why the headers could not be listed, with Investigate", async () => {
    const t = mount({ open: true, status: "error", error: "no such workspace", conversations: undefined });
    await drawn();
    const alert = t.part("agents-error");
    expect(alert?.getAttribute("role")).toBe("alert");
    expect(alert?.textContent).toContain("The conversations could not be listed: no such workspace");
    expect(alert?.querySelector('[data-action="investigate"]')).not.toBeNull();
  });

  it("says the list may be out of date while the backend is not connected", async () => {
    const t = mount({ open: true, connected: false });
    await drawn();
    expect(t.part("agents-offline")?.textContent).toBe("Not connected to Papote's backend: this list may be out of date.");
    expect(t.rows()).toHaveLength(3);
    t.set({ connected: true });
    expect(t.part("agents-offline")).toBeNull();
  });
});
