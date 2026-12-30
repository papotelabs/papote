// @vitest-environment jsdom
// The Activity pane drawn: one row per program run, a refusal's reason whole, every added plugin in
// the filter, counts that say "+" while older entries may exist, and a filter that loads its older
// page at once, telling a failed load with Try again instead of "none".

import type { ActivityEntry } from "@bindings/ActivityEntry";
import type { ActivityListParams } from "@bindings/ActivityListParams";
import type { ActivityListResult } from "@bindings/ActivityListResult";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  entries: [] as unknown[],
  plugin: (): string | null => null,
  calls: [] as { params: unknown; resolve: (r: unknown) => void; reject: (e: unknown) => void }[],
}));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useActivity: () => () => ({ status: "ready", error: null, data: { entries: fake.entries, capacity: 3 } }),
  listActivity: (params: ActivityListParams) => new Promise<ActivityListResult>((resolve, reject) => { fake.calls.push({ params, resolve: resolve as (r: unknown) => void, reject }); }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ data: { plugins: { git: { name: "Git" }, files: { name: "Files" }, dice: { name: "Dice" } } } }),
}));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), activityPluginParam: () => fake.plugin(), navigate: () => undefined }));

import { ActivityPane } from "../src/ui/frame/ActivityPane";

const run = (number: number, over: Partial<ActivityEntry>): ActivityEntry =>
  ({ number, at: 1_763_300_000_000 + number, workspace: "dev", plugin: "git", interface: "process", target: "git", outcome: "allowed", bytes: 0, count: 1, ...over });
const REASON = "rg is not among the programs granted to the Files plugin: add the plugin again to grant it";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; fake.calls.length = 0; });
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("the Activity pane", () => {
  it("merges a run's start into its end, shows a refusal's reason whole and loads a filter's older page", async () => {
    fake.entries = [run(1, { reason: "started" }), run(2, { reason: "exit 0" }), run(3, { plugin: "files", target: "rg", outcome: "refused", reason: REASON })];
    const [plugin, setPlugin] = createSignal<string | null>(null);
    fake.plugin = plugin;
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ActivityPane, { slug: "dev", settings: { activityKeepDays: 30, activityMaxEntries: 5000 } as WorkspaceSettings, onCollapse: () => undefined }), host);
    const rows = () => [...host.querySelectorAll<HTMLElement>("[data-activity-entry]")].map((r) => r.dataset.activityEntry);
    expect(rows()).toEqual(["3", "2"]);
    expect(host.querySelector("[data-activity-detail='warn']")?.textContent).toBe(REASON);
    expect([...host.querySelectorAll("[data-filter='plugin'] option")].map((o) => o.textContent)).toEqual(["All plugins", "Dice", "Files", "Git"]);
    // The window (3) is full: older refusals may exist.
    expect(host.querySelector("[data-activity-count='refused']")?.textContent).toBe("1+ refused");
    expect(fake.calls).toHaveLength(0);

    setPlugin("dice");
    expect(fake.calls[0]?.params).toEqual({ workspace: "dev", before: 1, limit: 200, plugin: "dice" });
    expect(host.textContent).not.toContain("No entry matches");
    fake.calls[0]?.reject(new Error("socket closed"));
    await settle();
    expect(host.querySelector("[data-activity-older] [role='alert']")?.textContent).toContain("socket closed");
    expect(host.textContent).not.toContain("No entry matches");
    // Not retried by itself: the person's Try again asks once more, and a short page is the end.
    expect(fake.calls).toHaveLength(1);
    host.querySelector<HTMLElement>("[data-action='load-older-activity']")?.click();
    fake.calls[1]?.resolve({ entries: [] });
    await settle();
    expect(host.textContent).toContain("No entry matches");
    expect(host.textContent).toContain("0 of 2+ entries");
  });

  it("draws the new kinds, links a conversation, and filters by type with the server's interface", async () => {
    fake.plugin = () => null;
    fake.entries = [
      run(1, { interface: "tool", plugin: "papote", target: "files.read", kind: "tool.call", conversation: "c_7" }),
      run(2, { interface: "event", plugin: "git", target: "", kind: "git.pull-request.merged", summary: "PR #4 merged" }),
      run(3, { interface: "user", plugin: "papote", target: "c_7", kind: "user.answer", data: { decision: "declined" } }),
    ];
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ActivityPane, { slug: "dev", settings: { activityKeepDays: 30, activityMaxEntries: 5000 } as WorkspaceSettings, onCollapse: () => undefined }), host);
    const row = (n: number) => host.querySelector<HTMLElement>(`[data-activity-entry='${n}']`);
    expect(row(2)?.textContent).toContain("PR #4 merged");
    expect(row(2)?.textContent).toContain("Git · Event · git.pull-request.merged");
    expect(row(3)?.textContent).toContain("You · user.answer · declined");
    expect(row(3)?.textContent).toContain("Declined a card");
    expect(row(3)?.textContent).not.toContain("c_7");
    expect(host.querySelector("aside > p")?.textContent).toContain("What happened in this workspace: plugins, models, agents' tool calls and requests, your actions and plugin events · the last 30 days");
    const link = row(1)?.querySelector("a[data-action='activity-open-conversation']");
    expect(link?.nextElementSibling?.tagName).toBe("TIME");
    expect(link?.previousElementSibling?.hasAttribute("data-activity-meta")).toBe(true);
    expect(row(1)?.textContent).toContain("Tool call · tool.call");
    expect(row(1)?.textContent).not.toContain("Papote ·");
    expect(row(1)?.querySelector("a[data-action='activity-open-conversation']")?.getAttribute("href")).toContain("c_7");
    expect(row(2)?.querySelector("a[data-action='activity-open-conversation']")).toBeNull();
    expect([...host.querySelectorAll("[data-filter='type'] option")].map((o) => o.textContent)).toEqual(["All types", "Plugin use", "Model", "Tool calls", "Requests", "Your actions", "Events"]);

    const select = host.querySelector<HTMLSelectElement>("[data-filter='type']");
    if (select === null) throw new Error("no type filter");
    select.value = "tool";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(fake.calls[0]?.params).toEqual({ workspace: "dev", before: 1, limit: 200, interface: "tool" });
    expect([...host.querySelectorAll<HTMLElement>("[data-activity-entry]")].map((r) => r.dataset.activityEntry)).toEqual(["1"]);
  });
});
