// @vitest-environment jsdom
// Settings › Approval levels as the person left it (ui/settings/levelKept.ts, keptPlace.ts,
// formDrafts.ts): the level shown is in the address and comes back after a switch of page; a kept
// level that is gone falls back to the default silently; the New level form, Add rule and Try it
// come back as typed, per level, and go when added or cancelled.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { LevelEntry, LevelView } from "../src/api/levelWire";
import { currentSearch, navigate } from "../src/state/router";
import { resetKept } from "./keptReset";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});

const { ApprovalLevels } = await import("../src/ui/settings/ApprovalLevels");

const level = (id: string, name: string): LevelEntry => ({
  id, name, description: "", rules: [{ item: "program:cargo", state: "ask" }], everythingElse: "allow", builtIn: id === "important-only", locked: [],
});
let stored: LevelEntry[] = [];

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
const unmount = () => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; };
afterEach(() => {
  unmount();
  handlers.clear();
  resetKept();
});

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
}

async function mount(levels: LevelEntry[]): Promise<void> {
  stored = levels;
  handlers.set("settings.levels", () => ({ levels: stored }));
  handlers.set("settings.level", (p): LevelView => ({ level: stored.find((l) => l.id === p.level) ?? stored[0] as LevelEntry, neverUsed: [] }));
  handlers.set("settings.alwaysDeny", () => ({ items: [] }));
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ApprovalLevels, { workspace: "w1" }), host);
  await settle();
}
/** Another Settings page, then this one: its address comes back without its parameters. */
async function switchPageAndBack(levels: LevelEntry[]): Promise<void> {
  unmount();
  navigate(window.location.pathname, { replace: true, exact: true });
  await mount(levels);
}

const shown = () => document.querySelector('[aria-current="true"][data-level-id]')?.getAttribute("data-level-id");
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
const el = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel);
function type(sel: string, value: string): void {
  const f = el<HTMLInputElement>(sel);
  if (f === null) throw new Error(`missing ${sel}`);
  f.value = value;
  f.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
const both = [level("important-only", "Only most important"), level("mine", "Mine")];

describe("the level shown", () => {
  it("is in the address, and comes back after a switch of page", async () => {
    await mount(both);
    el('[data-level-id="mine"]')?.click();
    await settle();
    expect(new URLSearchParams(currentSearch()).get("level")).toBe("mine");
    await switchPageAndBack(both);
    expect(shown()).toBe("mine");
  });

  it("falls back to the default, silently, when the kept one is gone", async () => {
    await mount(both);
    el('[data-level-id="mine"]')?.click();
    await settle();
    await switchPageAndBack([level("important-only", "Only most important")]);
    expect(shown()).toBe("important-only");
    expect(currentSearch()).not.toContain("level=");
    expect(el('[data-view-error="levels"]')).toBeNull();
  });
});

describe("the forms", () => {
  it("keeps the New level form open with its name until cancelled", async () => {
    await mount(both);
    el('[data-action="new-level"]')?.click();
    type('[data-part="approval-levels"] form input', "Careful");
    await switchPageAndBack(both);
    expect(el<HTMLInputElement>('[data-part="approval-levels"] form input')?.value).toBe("Careful");
    [...document.querySelectorAll<HTMLButtonElement>('[data-part="approval-levels"] form button')].find((b) => b.getAttribute("type") !== "submit")?.click();
    await switchPageAndBack(both);
    expect(el('[data-action="new-level"]')).not.toBeNull();
  });

  it("keeps Add rule and Try it as typed, for their own level only", async () => {
    await mount(both);
    type("#level-add-target", "cargo");
    type("#level-try-act", "program:npm");
    await switchPageAndBack(both);
    expect(el<HTMLInputElement>("#level-add-target")?.value).toBe("cargo");
    expect(el<HTMLInputElement>("#level-try-act")?.value).toBe("program:npm");
    el('[data-level-id="mine"]')?.click();
    await settle();
    expect(el<HTMLInputElement>("#level-add-target")?.value).toBe("");
    expect(el<HTMLInputElement>("#level-try-act")?.value).toBe("");
  });
});
