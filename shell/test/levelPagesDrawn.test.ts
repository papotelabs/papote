// @vitest-environment jsdom
// Settings › Security › Risk sizes and Approval levels, drawn. Risk sizes: a change keeps the rows
// (they are not drawn again) and the focus on the control the person used; a row the server
// refuses keeps its typed value; a plugin tool picked gets its own row, which overrides the size
// its plugin declares. Approval levels: a workspace's page (or, with `?template=1`, the
// template's) draws the locked rows, Always deny and the levels in that order, each call naming
// the scope; Always deny adds and removes items, keeps a refused one typed, and its row is marked
// when Try it answers with it; a change to Always deny drops that answer, and one still on its way.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { DeclaredSize, LevelEntry, LevelView, RiskSizesView, SizeRow, Verdict } from "../src/api/levelWire";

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

/** The address's query the page reads (`?ws=…[&template=1]`), set by each test. */
const search = vi.hoisted(() => ({ value: "" }));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  currentSearch: () => search.value,
}));
// The workspace picker reads the workspaces' list, which this test does not serve: a chip stands in.
vi.mock("../src/ui/settings/WorkspaceScope", () => ({
  WorkspaceScope: () => {
    const chip = document.createElement("button");
    chip.dataset.action = "switch-settings-workspace";
    return chip;
  },
}));

import { RiskSizes } from "../src/ui/settings/RiskSizes";
import { ApprovalLevelsPage } from "../src/ui/settings/AgentsPages";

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
});

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
}

function q(host: ParentNode, sel: string): HTMLElement {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el;
}

function type(host: ParentNode, sel: string, value: string): void {
  const el = q(host, sel);
  if (!(el instanceof HTMLInputElement)) throw new Error(`${sel} is not a field`);
  el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

function mountIn(draw: () => ReturnType<typeof createComponent>): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}

describe("Risk sizes", () => {
  const shipped: SizeRow[] = [{ item: "program:bash", size: "large" }, { item: "network:*", size: "large" }];
  let rows: SizeRow[] = [];
  let declared: DeclaredSize[] = [];
  const view = (): RiskSizesView => ({ rows: structuredClone(rows), shipped, declared: structuredClone(declared) });

  async function mount(props: Parameters<typeof RiskSizes>[0] = {}): Promise<HTMLElement> {
    rows = structuredClone(shipped);
    handlers.set("settings.riskSizes", view);
    handlers.set("settings.saveRiskSizes", (p) => { rows = structuredClone(p.rows as SizeRow[]); return view(); });
    const host = mountIn(() => createComponent(RiskSizes, props));
    await settle();
    return host;
  }

  it("keeps every row and the focus on the size just changed", async () => {
    const host = await mount();
    const row = q(host, '[data-size-row="program:bash"]');
    const other = q(host, '[data-size-row="network:*"]');
    const small = q(row, '[data-value="small"]');
    small.focus();
    small.click();
    // While the save runs the control is disabled, which drops the focus to the page in a browser.
    small.blur();
    await settle();
    expect(rows.find((r) => r.item === "program:bash")?.size).toBe("small");
    expect(q(host, '[data-size-row="program:bash"]')).toBe(row);
    expect(q(host, '[data-size-row="network:*"]')).toBe(other);
    expect(q(row, '[data-value="small"]').getAttribute("aria-pressed")).toBe("true");
    expect(document.activeElement).toBe(small);
    expect(row.querySelector('[data-part="lowered"]')?.textContent).toBe("Papote rates this large.");
  });

  it("draws the Add forms, then a filter, above the rows, all in plain words, and filters by an item or its words", async () => {
    const host = await mount();
    const parts = [...host.querySelectorAll('[data-part^="add-"], [data-field="sizes-filter"], [data-size-group]')];
    expect(parts.map((el) => el.getAttribute("data-part") ?? el.getAttribute("data-field") ?? el.getAttribute("data-size-group"))).toEqual(["add-size", "add-tool-size", "sizes-filter", "program", "network"]);
    expect(q(host, '[data-size-group="program"] h3').textContent).toBe("Programs");
    const row = q(host, '[data-size-row="program:bash"]');
    expect(row.textContent).toContain("Runs bashprogram:bash");
    expect([...row.querySelectorAll("[data-value]")].map((b) => b.textContent)).toEqual(["Small", "Medium", "Large"]);
    expect([...host.querySelectorAll<HTMLOptionElement>('[data-part="add-size"] option')].slice(0, 2).map((o) => [o.value, o.textContent])).toEqual([["program", "Run a program"], ["files.read", "Read files"]]);
    type(host, '[data-field="sizes-filter"]', "connects");
    expect([...host.querySelectorAll("[data-size-group]")].map((g) => g.getAttribute("data-size-group"))).toEqual(["network"]);
    type(host, '[data-field="sizes-filter"]', "nothing such");
    expect(q(host, '[data-part="sizes-none"]').textContent).toBe("No size matches “nothing such”.");
    q(host, '[data-field="sizes-filter"]').dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(host.querySelectorAll("[data-size-group]")).toHaveLength(2);
    // An item that has a row already is sent to the list, which is under the form, not above it.
    type(host, '[data-part="add-size"] [data-field="row-target"]', "bash");
    (q(host, '[data-part="add-size"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect(q(host, '[data-part="add-size"] [role="alert"]').textContent).toBe("program:bash has a row already: change its size in the list.");
  });

  it("keeps the typed row when the server refuses it", async () => {
    const host = await mount();
    handlers.set("settings.saveRiskSizes", () => { throw new Error("too many rows"); });
    type(host, '[data-part="add-size"] [data-field="row-target"]', "cargo");
    (q(host, '[data-part="add-size"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect((q(host, '[data-part="add-size"] [data-field="row-target"]') as HTMLInputElement).value).toBe("cargo");
    expect(q(host, '[data-view-error="risk-sizes"]').textContent).toContain("too many rows");
  });

  it("adds a row for a plugin tool picked, which overrides the declared size and keeps the focus", async () => {
    declared = [{ plugin: "git", tool: "push", size: "medium" }];
    handlers.set("plugin.details", (p) => {
      expect(p).toEqual({ plugin: "git", workspace: "w1" });
      return { details: { tools: [{ name: "push", size: "medium" }, { name: "status", size: "small" }] } };
    });
    const host = await mount({ workspace: "w1", plugins: [{ id: "git", name: "Git" }] });
    expect(q(host, '[data-size-group="tool"] [data-size-declared="git.push"]').textContent).toContain("declared by git");

    const pick = q(host, '[data-field="tool-pick"]') as HTMLSelectElement;
    expect([...pick.querySelectorAll("optgroup[label=Git] option")].map((o) => o.textContent)).toEqual(["push", "status"]);
    pick.value = "tool:git.push";
    pick.dispatchEvent(new Event("change", { bubbles: true }));
    q(host, '[data-part="add-tool-size"] [data-value="large"]').click();
    const add = q(host, '[data-action="add-tool-size"]');
    add.focus();
    add.click();
    add.blur();
    await settle();

    expect(rows.at(-1)).toEqual({ item: "tool:git.push", size: "large" });
    const row = q(host, '[data-size-group="tool"] [data-size-row="tool:git.push"]');
    expect(q(row, '[data-value="large"]').getAttribute("aria-pressed")).toBe("true");
    expect(q(row, '[data-part="overrides"]').textContent).toBe("Overrides the medium that git declares.");
    expect(row.textContent).toContain("Yours");
    expect(host.querySelector('[data-size-declared="git.push"]')).toBeNull();
    // The tool has a row now: it cannot be picked again, and the focus stays on Add.
    expect((q(host, '[data-field="tool-pick"] option[value="tool:git.push"]') as HTMLOptionElement).disabled).toBe(true);
    expect(document.activeElement).toBe(add);
  });
});

describe("Approval levels, a workspace's or the template's", () => {
  const snapshot = { workspace: { slug: "w1", name: "Docs" } } as unknown as WorkspaceSnapshot;
  const LOCKED = [{ item: "plugin.grant:*", size: "large" as const, state: "ask" as const }, { item: "workspace.delete:*", state: "ask" as const }];
  const level = (id: string, items: string[]): LevelEntry => ({
    id, name: id.toUpperCase(), description: "", rules: items.map((item) => ({ item, state: "ask" })), everythingElse: "allow", builtIn: id === "important-only", locked: LOCKED,
  });
  let denied: string[] = [];

  /** Serves one scope's levels and Always deny list; every call must name `scope`. */
  function serve(scope: unknown): void {
    denied = ["program:docker"];
    const levels = [level("important-only", ["program:bash", "network:*"]), level("mine", ["program:cargo"])];
    const named = (p: Record<string, unknown>) => { expect(p.scope).toEqual(scope); };
    handlers.set("settings.levels", (p) => { named(p); return { levels }; });
    handlers.set("settings.level", (p): LevelView => {
      named(p);
      const found = levels.find((l) => l.id === p.level) ?? levels[0];
      if (found === undefined) throw new Error("no level");
      return { level: structuredClone(found), neverUsed: [] };
    });
    handlers.set("settings.alwaysDeny", (p) => { named(p); return { items: [...denied] }; });
    handlers.set("settings.saveAlwaysDeny", (p) => { named(p); denied = [...(p.items as string[])]; return { items: [...denied] }; });
  }

  async function mount(template: boolean): Promise<HTMLElement> {
    search.value = template ? "?ws=w1&template=1" : "?ws=w1";
    const host = mountIn(() => createComponent(ApprovalLevelsPage, { snapshot }));
    await settle();
    return host;
  }

  /** The page's sections, top to bottom. */
  const sections = (host: ParentNode) => [...host.querySelectorAll("section[data-part]")].map((s) => s.getAttribute("data-part"));

  it("draws the workspace's locked rows, Always deny and levels, in that order, every call naming the workspace", async () => {
    serve({ workspace: "w1" });
    const host = await mount(false);
    expect(q(host, "[data-settings-scope]").getAttribute("data-settings-scope")).toBe("workspace");
    expect(sections(host)).toEqual(["locked-rows", "always-deny", "approval-levels"]);
    expect([...host.querySelectorAll('[data-row="locked"]')].map((r) => [r.querySelector("span span")?.textContent, r.querySelector(".font-mono")?.textContent]))
      .toEqual([["Adds any permission to any plugin", "plugin.grant:*"], ["Deletes a workspace", "workspace.delete:*"]]);
    // A rule and the kind selects read in plain words too; the form's own "Deny" is gone, and Try it's field is one line.
    expect(q(host, '[data-rule-item="network:*"]').textContent).toContain("Connects anywherenetwork:*");
    expect([q(host, '[data-part="add-rule"] option').textContent, q(host, '[data-part="add-always-deny"]').textContent]).toEqual(["Run a program", expect.not.stringContaining("Deny")]);
    expect(q(host, '[data-part="try-it"]').className).toContain("[&>.ui-field]:flex-[1_1_14rem]");
    // The locked rows are drawn once, above, not again in the level's table.
    expect(q(host, '[data-part="level-rules"]').querySelector('[data-row="locked"]')).toBeNull();
    expect(q(host, "#always-deny").querySelector('[data-deny-item="program:docker"]')).not.toBeNull();
    expect(q(host, '[data-action="levels-to-template"]').getAttribute("href")).toBe("/settings/agents/approval-levels?ws=w1&template=1");
  });

  it("edits the template with the same sections, saying it changes only workspaces created later", async () => {
    serve("template");
    const host = await mount(true);
    expect(q(host, "[data-settings-scope]").getAttribute("data-settings-scope")).toBe("template");
    expect(host.querySelector('[data-action="switch-settings-workspace"]')).toBeNull();
    expect(q(host, "[data-settings-page]").textContent).toContain("only the workspaces created later");
    expect(sections(host)).toEqual(["locked-rows", "always-deny", "approval-levels"]);
    expect(q(host, '[data-action="levels-to-workspace"]').getAttribute("href")).toBe("/settings/agents/approval-levels?ws=w1");
  });

  it("adds an item to Always deny and removes one, saving the whole list", async () => {
    serve({ workspace: "w1" });
    const host = await mount(false);
    type(host, '[data-part="add-always-deny"] [data-field="row-target"]', "rm");
    (q(host, '[data-part="add-always-deny"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect(denied).toEqual(["program:docker", "program:rm"]);
    expect((q(host, '[data-part="add-always-deny"] [data-field="row-target"]') as HTMLInputElement).value).toBe("");
    // The same item twice is refused here, before asking.
    type(host, '[data-part="add-always-deny"] [data-field="row-target"]', "rm");
    (q(host, '[data-part="add-always-deny"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect(q(host, '[data-part="add-always-deny"] [role="alert"]').textContent).toContain("always denied already");

    q(q(host, '[data-deny-item="program:docker"]'), '[data-action="remove-always-deny"]').click();
    await settle();
    expect(denied).toEqual(["program:rm"]);
    expect(host.querySelector('[data-deny-item="program:docker"]')).toBeNull();
  });

  it("keeps the typed item when the server refuses it", async () => {
    serve({ workspace: "w1" });
    const host = await mount(false);
    handlers.set("settings.saveAlwaysDeny", () => { throw new Error("more than 200"); });
    type(host, '[data-part="add-always-deny"] [data-field="row-target"]', "rm");
    (q(host, '[data-part="add-always-deny"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect((q(host, '[data-part="add-always-deny"] [data-field="row-target"]') as HTMLInputElement).value).toBe("rm");
    expect(q(host, '[data-view-error="always-deny"]').textContent).toContain("more than 200");
  });

  it("marks the Always deny row Try it answers with, and names its item", async () => {
    serve({ workspace: "w1" });
    const host = await mount(false);
    handlers.set("settings.tryLevel", (p) => {
      expect(p).toEqual({ scope: { workspace: "w1" }, level: "important-only", act: "program:docker" });
      return { state: "deny", onceATurn: false, matched: { row: "always-deny", index: 0 } };
    });
    type(host, "#level-try-act", "program:docker");
    (q(host, '[data-part="try-it"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect(q(host, '[data-part="try-answer"]').textContent).toBe("Deny: answered by “Runs docker” in Always deny.");
    const row = q(host, '[data-deny-item="program:docker"]');
    expect(row.className).toContain("bg-accent-soft");
  });

  /** Types `act` into Try it and presses Try. */
  async function tryAct(host: ParentNode, act: string): Promise<void> {
    type(host, "#level-try-act", act);
    (q(host, '[data-part="try-it"]') as HTMLFormElement).requestSubmit();
    await settle();
  }
  async function denyToo(host: ParentNode, act: string): Promise<void> {
    type(host, '[data-part="add-always-deny"] [data-field="row-target"]', act);
    (q(host, '[data-part="add-always-deny"]') as HTMLFormElement).requestSubmit();
    await settle();
  }
  const docker: Verdict = { state: "deny", onceATurn: false, matched: { row: "always-deny", index: 0 } };

  it("drops Try it's answer and marked row when Always deny changes, keeping the act", async () => {
    serve({ workspace: "w1" });
    const host = await mount(false);
    handlers.set("settings.tryLevel", () => docker);
    await tryAct(host, "program:docker");
    expect(host.querySelector('[data-part="try-answer"]')).not.toBeNull();
    await denyToo(host, "rm");
    expect(denied).toEqual(["program:docker", "program:rm"]);
    expect(host.querySelector('[data-part="try-answer"]')).toBeNull();
    expect(q(host, '[data-deny-item="program:docker"]').className).not.toContain("bg-accent-soft");
    expect((q(host, "#level-try-act") as HTMLInputElement).value).toBe("program:docker");
  });

  it("drops an answer that lands after the lists changed, and an older press's answer after a newer one", async () => {
    serve({ workspace: "w1" });
    const host = await mount(false);
    const waiting: ((v: Verdict) => void)[] = [];
    handlers.set("settings.tryLevel", () => new Promise<Verdict>((resolve) => { waiting.push(resolve); }));
    await tryAct(host, "program:docker");
    await denyToo(host, "rm");
    waiting[0]?.(docker);
    await settle();
    expect(host.querySelector('[data-part="try-answer"]')).toBeNull();
    expect(q(host, '[data-deny-item="program:docker"]').className).not.toContain("bg-accent-soft");

    await tryAct(host, "program:docker");
    await tryAct(host, "program:cargo");
    waiting[2]?.({ state: "allow", onceATurn: false, matched: { row: "everything-else" } });
    await settle();
    waiting[1]?.(docker);
    await settle();
    expect(q(host, '[data-part="try-answer"]').textContent).toContain("Allow");
    expect(q(host, '[data-deny-item="program:docker"]').className).not.toContain("bg-accent-soft");
  });
});
