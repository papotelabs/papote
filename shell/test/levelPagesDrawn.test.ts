// @vitest-environment jsdom
// Settings › Agents › Risk sizes and This workspace › Approval levels, drawn: a change keeps the
// rows (they are not drawn again) and the focus on the control the person used; the level cannot
// be switched while a save runs, and a save's answer never shows under another level; a row the
// server refuses keeps its typed value; a plugin tool picked gets its own row, which overrides
// the size its plugin declares.

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { DeclaredSize, LevelEntry, LevelOverride, LevelView, RiskSizesView, SizeRow } from "../src/api/levelWire";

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

import { RiskSizes } from "../src/ui/settings/RiskSizes";
import { WorkspaceLevels } from "../src/ui/settings/WorkspaceLevels";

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

describe("a workspace's approval levels", () => {
  const workspace = { slug: "w1", name: "Docs" } as unknown as Workspace;
  const level = (id: string, items: string[]): LevelEntry => ({
    id, name: id.toUpperCase(), description: "", rules: items.map((item) => ({ item, state: "ask" })), everythingElse: "allow", builtIn: false, locked: [],
  });
  const levels = [level("important-only", ["program:bash", "network:*"]), level("mine", ["program:cargo"])];
  /** Level `id`, or the first one. */
  const levelOf = (id: string): LevelEntry => {
    const found = levels.find((l) => l.id === id) ?? levels[0];
    if (found === undefined) throw new Error("no level");
    return found;
  };
  let saved: LevelOverride | null = null;
  /** The level as the workspace sees it: its added rows first, its states changed. */
  const merged = (id: string): LevelEntry => {
    const base = levelOf(id);
    if (saved?.level !== id) return base;
    const change = saved;
    const rules = base.rules.map((r) => ({ ...r, state: change.states.find((s) => s.item === r.item)?.state ?? r.state }));
    return { ...base, rules: [...change.added, ...rules] };
  };

  async function mount(): Promise<HTMLElement> {
    saved = null;
    handlers.set("settings.levels", () => ({ levels }));
    handlers.set("settings.level", (p): LevelView => {
      const id = String(p.level);
      const level = p.workspace === undefined ? levelOf(id) : merged(id);
      return { level: structuredClone(level), neverUsed: [] };
    });
    handlers.set("settings.saveLevelOverride", (p) => { saved = structuredClone(p.change as LevelOverride); return { change: saved }; });
    const host = mountIn(() => createComponent(WorkspaceLevels, { workspace }));
    await settle();
    return host;
  }

  it("keeps the rows and the focus on the state just changed", async () => {
    const host = await mount();
    const row = q(host, '[data-row="inherited"][data-rule-item="program:bash"]');
    const deny = q(row, '[data-value="deny"]');
    deny.focus();
    deny.click();
    deny.blur();
    await settle();
    expect(saved?.states).toEqual([{ item: "program:bash", state: "deny" }]);
    expect(q(host, '[data-row="inherited"][data-rule-item="program:bash"]')).toBe(row);
    expect(row.querySelector('[data-action="revert-row"]')).not.toBeNull();
    expect(document.activeElement).toBe(deny);
  });

  it("cannot switch the level while a save runs, and shows the saved level's rows", async () => {
    const host = await mount();
    let answer: (() => void) | undefined;
    handlers.set("settings.saveLevelOverride", (p) => new Promise((resolve) => {
      answer = () => { saved = structuredClone(p.change as LevelOverride); resolve({ change: saved }); };
    }));
    q(q(host, '[data-row="inherited"][data-rule-item="network:*"]'), '[data-value="allow"]').click();
    await settle();
    const select = q(host, '[data-field="workspace-level"]');
    expect(select.hasAttribute("disabled")).toBe(true);
    answer?.();
    await settle();
    expect(select.hasAttribute("disabled")).toBe(false);
    expect(q(host, "[data-level]").getAttribute("data-level")).toBe("important-only");
  });

  it("clears the rows of the level left, so another level never shows them", async () => {
    const host = await mount();
    const answerMine: (() => void)[] = [];
    const read = handlers.get("settings.level");
    handlers.set("settings.level", (p) => (String(p.level) === "mine"
      ? new Promise((resolve) => { answerMine.push(() => { resolve(read?.(p)); }); })
      : read?.(p)));
    const select = q(host, '[data-field="workspace-level"]') as HTMLSelectElement;
    select.value = "mine";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(host.querySelector('[data-rule-item="program:bash"]')).toBeNull();
    for (const answer of answerMine) answer();
    await settle();
    expect(q(host, "[data-level]").getAttribute("data-level")).toBe("mine");
    expect(host.querySelector('[data-row="inherited"][data-rule-item="program:cargo"]')).not.toBeNull();
  });

  it("keeps the typed row when the server refuses it, and refuses one added twice", async () => {
    const host = await mount();
    handlers.set("settings.saveLevelOverride", () => { throw new Error("refused"); });
    type(host, '[data-part="add-here"] [data-field="row-target"]', "cargo");
    (q(host, '[data-part="add-here"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect((q(host, '[data-part="add-here"] [data-field="row-target"]') as HTMLInputElement).value).toBe("cargo");

    handlers.set("settings.saveLevelOverride", (p) => { saved = structuredClone(p.change as LevelOverride); return { change: saved }; });
    (q(host, '[data-part="add-here"]') as HTMLFormElement).requestSubmit();
    await settle();
    expect(saved?.added.map((r) => r.item)).toEqual(["program:cargo"]);
    expect((q(host, '[data-part="add-here"] [data-field="row-target"]') as HTMLInputElement).value).toBe("");
    type(host, '[data-part="add-here"] [data-field="row-target"]', "cargo");
    (q(host, '[data-part="add-here"]') as HTMLFormElement).requestSubmit();
    await settle();
    const error = q(host, '[data-part="add-here"] [role="alert"]');
    expect(error.textContent).toContain("added here already");
    expect(q(host, '[data-part="add-here"] [data-field="row-target"]').getAttribute("aria-describedby")).toBe(error.id);
  });
});
