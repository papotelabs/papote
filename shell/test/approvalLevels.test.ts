// @vitest-environment jsdom
// Settings › Security › Approval levels, drawn for a workspace: another level starts with no Try it answer and no
// marked row; Move up keeps the focus on the moved rule's button once the save is over (rows are
// drawn by place, not redrawn); a cleared name shows the saved one again; and a level asked for
// earlier, answering late, never replaces the one asked for last.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ApprovalLevel, LevelEntry, LevelRule, LevelView, Verdict } from "../src/api/levelWire";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
// The real connection, with only its requests answered here.
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});

import { ApprovalLevels } from "../src/ui/settings/ApprovalLevels";
import { resetKept } from "./keptReset";

/** The locked rows, as the server sends them with every level. */
const LOCKED: LevelRule[] = [{ item: "plugin.grant:*", size: "large", state: "ask" }, { item: "workspace.delete:*", state: "ask" }];
const level = (id: string, name: string, items: string[]): LevelEntry => ({
  id, name, description: "", rules: items.map((item) => ({ item, state: "ask" })), everythingElse: "allow", builtIn: id === "important-only", locked: LOCKED,
});

/** The levels the fake server keeps, saved ones included. */
let stored: LevelEntry[] = [];
const viewOf = (id: string): LevelView => ({ level: stored.find((l) => l.id === id) ?? stored[0] as LevelEntry, neverUsed: [] });

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
  resetKept();
});

/** Lets the fake server's answers, and what they set off, land. */
async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
}

async function mount(): Promise<HTMLElement> {
  stored = [level("important-only", "Only most important", ["program:bash", "tool:git.*", "network:*"]), level("mine", "Mine", ["program:cargo", "program:npm"])];
  handlers.set("settings.levels", (p) => { expect(p.scope).toEqual({ workspace: "w1" }); return { levels: stored }; });
  handlers.set("settings.level", (p) => viewOf(String(p.level)));
  handlers.set("settings.alwaysDeny", () => ({ items: [] }));
  handlers.set("settings.saveLevel", (p) => {
    expect(p.scope).toEqual({ workspace: "w1" });
    const sent = structuredClone(p.level as ApprovalLevel);
    expect(Object.keys(sent).sort()).toEqual(["description", "everythingElse", "id", "name", "rules"]);
    const saved: LevelEntry = { ...sent, builtIn: sent.id === "important-only", locked: LOCKED };
    stored = stored.map((l) => (l.id === saved.id ? saved : l));
    return { level: saved };
  });
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ApprovalLevels, { workspace: "w1" }), host);
  await settle();
  return host;
}

function q(host: ParentNode, sel: string): HTMLElement {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el;
}
function field(host: ParentNode, sel: string): HTMLInputElement {
  const el = q(host, sel);
  if (!(el instanceof HTMLInputElement)) throw new Error(`${sel} is not a field`);
  return el;
}

describe("the approval levels editor", () => {
  it("draws the locked rows and Reset or Delete as the server says, and saves only the level's fields", async () => {
    const host = await mount();
    const locked = () => [...host.querySelectorAll('[data-row="locked"]')].map((r) => r.querySelector(".font-mono")?.textContent);
    expect(locked()).toEqual(["plugin.grant:*", "workspace.delete:*"]);
    expect(host.querySelector('[data-action="reset-level"]')).not.toBeNull();
    // A level the server marks as the person's own, with another locked row: no shell table decides.
    stored = stored.map((l) => (l.id === "mine" ? { ...l, locked: [...LOCKED, { item: "secret.read:*", state: "ask" }] } : l));
    q(host, '[data-level-id="mine"]').click();
    await settle();
    expect(locked()).toEqual(["plugin.grant:*", "workspace.delete:*", "secret.read:*"]);
    expect(host.querySelector('[data-action="reset-level"]')).toBeNull();
    expect(host.querySelector('[data-action="delete-level"]')).not.toBeNull();
    const third = q(host, '[data-row="rule"][data-index="1"]');
    q(third, '[data-action="move-up"]').click();
    await settle();
    expect(request).toHaveBeenCalledWith("settings.saveLevel", expect.anything());
    // What it is for: a field of several lines, saved when a change is committed.
    const what = q(host, 'textarea[data-part="level-description"]') as HTMLTextAreaElement;
    what.value = "For careful work.";
    what.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(stored.find((l) => l.id === "mine")?.description).toBe("For careful work.");
  });

  it("starts another level with no Try it answer and no marked row", async () => {
    const host = await mount();
    const verdict: Verdict = { state: "ask", onceATurn: false, matched: { row: "rule", index: 1 } };
    handlers.set("settings.tryLevel", () => verdict);
    const act = field(host, "#level-try-act");
    act.value = "tool:git.push";
    act.dispatchEvent(new InputEvent("input", { bubbles: true }));
    (q(host, '[data-part="try-it"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect(host.querySelector('[data-part="try-answer"]')?.textContent).toContain("Ask");
    expect(q(host, '[data-row="rule"][data-index="1"]').className).not.toBe(q(host, '[data-row="rule"][data-index="0"]').className);

    q(host, '[data-level-id="mine"]').click();
    await settle();
    expect(q(host, '[data-part="level-rules"]').getAttribute("data-level")).toBe("mine");
    expect(host.querySelector('[data-part="try-answer"]')).toBeNull();
    expect(field(host, "#level-try-act").value).toBe("");
    expect(q(host, '[data-row="rule"][data-index="1"]').className).toBe(q(host, '[data-row="rule"][data-index="0"]').className);
  });

  it("drops Try it's answer and marked row when a rule moves, not when a save leaves the rows as they were", async () => {
    const host = await mount();
    handlers.set("settings.tryLevel", (): Verdict => ({ state: "ask", onceATurn: false, matched: { row: "rule", index: 1 } }));
    const act = field(host, "#level-try-act");
    act.value = "tool:git.push";
    act.dispatchEvent(new InputEvent("input", { bubbles: true }));
    (q(host, '[data-part="try-it"]') as HTMLFormElement).requestSubmit();
    await settle();
    const marked = () => q(host, '[data-row="rule"][data-index="1"]').className !== q(host, '[data-row="rule"][data-index="0"]').className;
    expect(q(host, '[data-part="try-answer"]').textContent).toContain("(rule 2)");
    expect(marked()).toBe(true);
    // A new name saves the level, read again as new objects with the same rows: the answer holds.
    const name = field(host, '[data-part="level-name"]');
    name.value = "Careful";
    name.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(stored[0]?.name).toBe("Careful");
    expect(host.querySelector('[data-part="try-answer"]')).not.toBeNull();
    expect(marked()).toBe(true);
    // Rule 2 moves up: "rule 2" is another row now, so the answer goes; the act stays to try again.
    q(host, '[data-row="rule"][data-index="1"] [data-action="move-up"]').click();
    await settle();
    expect(stored[0]?.rules.map((r) => r.item)).toEqual(["tool:git.*", "program:bash", "network:*"]);
    expect(host.querySelector('[data-part="try-answer"]')).toBeNull();
    expect(marked()).toBe(false);
    expect(field(host, "#level-try-act").value).toBe("tool:git.push");
  });

  it("keeps the rows through a save and the focus on the moved rule's Move up", async () => {
    const host = await mount();
    const third = q(host, '[data-row="rule"][data-index="2"]');
    const up = q(third, '[data-action="move-up"]');
    up.focus();
    up.click();
    await settle();
    expect(stored[0]?.rules.map((r) => r.item)).toEqual(["program:bash", "network:*", "tool:git.*"]);
    // The same row elements, now holding the moved rules: nothing was drawn again.
    expect(q(host, '[data-row="rule"][data-index="2"]')).toBe(third);
    expect(q(host, '[data-row="rule"][data-index="1"]').getAttribute("data-rule-item")).toBe("network:*");
    expect(document.activeElement).toBe(q(host, '[data-row="rule"][data-index="1"] [data-action="move-up"]'));
  });

  it("moves the focus to Move down when the rule reaches the top", async () => {
    const host = await mount();
    const up = q(host, '[data-row="rule"][data-index="1"] [data-action="move-up"]');
    up.focus();
    up.click();
    await settle();
    expect(document.activeElement).toBe(q(host, '[data-row="rule"][data-index="0"] [data-action="move-down"]'));
  });

  it("shows the saved name again when the field is cleared, and saves nothing", async () => {
    const host = await mount();
    const name = field(host, '[data-part="level-name"]');
    name.value = "   ";
    name.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(name.value).toBe("Only most important");
    expect(request.mock.calls.some(([m]) => m === "settings.saveLevel")).toBe(false);
  });

  it("drops an earlier level's late answer", async () => {
    const host = await mount();
    let answerFirst: (() => void) | undefined;
    handlers.set("settings.level", (p) => {
      const id = String(p.level);
      if (id === "important-only") return new Promise<LevelView>((resolve) => { answerFirst = () => { resolve(viewOf(id)); }; });
      return viewOf(id);
    });
    q(host, '[data-level-id="important-only"]').click();
    q(host, '[data-level-id="mine"]').click();
    await settle();
    answerFirst?.();
    await settle();
    expect(q(host, '[data-part="level-rules"]').getAttribute("data-level")).toBe("mine");
    expect(q(host, '[data-level-id="mine"]').getAttribute("aria-current")).toBe("true");
  });
});
