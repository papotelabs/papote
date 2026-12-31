// @vitest-environment jsdom
// Adding the starters the New workspace dialog showed (state/starterAdd.ts): only a plan that is
// what was shown is added, with the items left unticked declined; a plan that differs is not added
// and comes back as a new ask; one at a time, one failure not stopping the others.

import type { AddPlan } from "@bindings/AddPlan";
import type { RequestView } from "@bindings/RequestView";
import { describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { addStarter, addStarters, askedOf, failureLine, isAlreadyAdded, planIsShown, type StarterDeps } from "../src/state/starterAdd";
import { details, planOf, planned } from "./starterFixtures";

const files = askedOf(details("files"));
const git = askedOf(details("git"));

function deps(plans: Record<string, AddPlan | Error>, add: StarterDeps["addPlugin"] = () => Promise.resolve([])): StarterDeps & { addPlugin: ReturnType<typeof vi.fn> } {
  return {
    planAdd: (_ws, id) => {
      const p = plans[id];
      return p instanceof Error || p === undefined ? Promise.reject(p ?? new Error("none")) : Promise.resolve(p);
    },
    addPlugin: vi.fn(add),
    explain: (e) => `explained: ${e instanceof Error ? e.message : String(e)}`,
  };
}

describe("planIsShown", () => {
  const d = details("files");
  const write: RequestView = { item: "files.write:${workspace}", words: "Writes in the workspace", size: "medium", glob: false };
  const rg: RequestView = { item: "program:rg", words: "Runs `rg` as you", size: "large", glob: false, optional: true };
  it("holds for the same single plugin, whatever the order of its items", () => {
    expect(d.requests).toEqual([write, rg]);
    const same = planned(d, { requests: [rg, write] });
    expect(planIsShown(planOf(same), files)).toBe(true);
  });

  it.each([
    ["another version", planOf(planned(d, { version: "2.0.0" }))],
    ["another backend", planOf(planned(d, { backend: "native" }))],
    ["a power plugin now", planOf(planned(d, { power: true }))],
    ["an item of another size", planOf(planned(d, { requests: [{ ...write, size: "large" }, rg] }))],
    ["an optional item made required", planOf(planned(d, { requests: [write, { ...rg, optional: false }] }))],
    ["an item with scopes", planOf(planned(d, { requests: [...(d.requests ?? []), { item: "account:google", words: "x", size: "large", glob: false, scopes: ["mail"] }] }))],
    ["a permission more", planOf(planned(d, { permissions: { ...d.permissions, network: ["https://x.example"] } }))],
    ["a root it cannot use", planOf(planned(d, { unusableHere: [{ root: "${workspace}", reason: "noFolder" }] }))],
    ["a requirement before it", planOf(planned(details("git")), planned(d))],
    ["another plugin", planOf(planned(details("git")))],
    ["a ui claim", planOf(planned(d, { ui: { slots: [] } as never }))],
    ["a tool more", planOf(planned(d, { tools: [{ name: "grep", size: "small" }] }))],
  ])("fails for %s", (_what, plan) => {
    expect(planIsShown(plan, files)).toBe(false);
  });

  it("compares the tools by name and size, whatever their order", () => {
    const tools = [{ name: "grep", size: "small" as const }, { name: "write", size: "medium" as const }];
    const shown = askedOf(details("files", { tools }));
    expect(planIsShown(planOf(planned(d, { tools: [...tools].reverse() })), shown)).toBe(true);
    expect(planIsShown(planOf(planned(d, { tools: [{ name: "grep", size: "small" }, { name: "write", size: "large" }] })), shown)).toBe(false);
    expect(planIsShown(planOf(planned(d, { tools: [{ name: "grep", size: "small" }, { name: "delete", size: "medium" }] })), shown)).toBe(false);
    expect(planIsShown(planOf(planned(d, { tools: [] })), shown)).toBe(false);
  });
});

describe("isAlreadyAdded", () => {
  const refusal = (id: string, reason = "already-added") => new RpcFailure({ code: codes.conflict, message: "x", data: { reason, plugin: { id }, plugins: [id] } });
  it("holds only for the core's already-added refusal naming that plugin", () => {
    expect(isAlreadyAdded(refusal("files"), "files")).toBe(true);
    expect(isAlreadyAdded(refusal("git"), "files")).toBe(false);
    expect(isAlreadyAdded(refusal("files", "changed"), "files")).toBe(false);
    expect(isAlreadyAdded(new RpcFailure({ code: codes.busy, message: "files is already added" }), "files")).toBe(false);
    expect(isAlreadyAdded(new Error("already-added"), "files")).toBe(false);
  });

  it("an add whose answer was lost is done on the next try, by the plan or by the add", async () => {
    const byPlan = deps({ files: refusal("files") });
    expect(await addStarter("ws", files, [], byPlan)).toEqual({ kind: "added" });
    expect(byPlan.addPlugin).not.toHaveBeenCalled();
    const byAdd = deps({ files: planOf(planned(details("files"))) }, () => Promise.reject(refusal("files")));
    expect(await addStarter("ws", files, [], byAdd)).toEqual({ kind: "added" });
    const other = deps({ files: refusal("git") });
    expect(await addStarter("ws", files, [], other)).toEqual({ kind: "failed", message: "explained: x" });
  });
});

describe("failureLine", () => {
  it("names the plugin, once", () => {
    expect(failureLine("Git", "Papote is not connected.")).toBe("Git: Papote is not connected.");
    expect(failureLine("Git", "Git can't start on this computer.")).toBe("Git can't start on this computer.");
  });
});

describe("addStarter", () => {
  it("adds the plan shown, declining the items left unticked", async () => {
    const d = deps({ files: planOf(planned(details("files"))) });
    expect(await addStarter("ws", files, ["program:rg"], d)).toEqual({ kind: "added" });
    const sent = d.addPlugin.mock.calls[0]?.[2] as AddPlan;
    expect(d.addPlugin.mock.calls[0]?.slice(0, 2)).toEqual(["ws", "files"]);
    expect(sent.plugins[0]?.declined).toEqual(["program:rg"]);
  });

  it("does not add a plan that differs: it comes back as the new ask", async () => {
    const d = deps({ files: planOf(planned(details("files"), { version: "2.0.0" })) });
    const out = await addStarter("ws", files, [], d);
    expect(out.kind).toBe("changed");
    expect(out.kind === "changed" ? out.asked.version : null).toBe("2.0.0");
    expect(d.addPlugin).not.toHaveBeenCalled();
  });

  it("says a plugin the core judges it cannot start, or one now needing others, without adding it", async () => {
    const noFolder = deps({ files: planOf(planned(details("files"), { unusableHere: [{ root: "${workspace}", reason: "noFolder" }] })) });
    const a = await addStarter("ws", files, [], noFolder);
    expect(a).toEqual({ kind: "failed", message: expect.stringContaining("needs the workspace's folder") as unknown });
    const os = deps({ files: planOf(planned(details("files"), { unusableHere: [{ root: "/opt", reason: "os" }] })) });
    expect(await addStarter("ws", files, [], os)).toEqual({ kind: "failed", message: "Files can't start on this computer." });
    const others = deps({ files: planOf(planned(details("git")), planned(details("files"))) });
    expect(await addStarter("ws", files, [], others)).toEqual({ kind: "failed", message: expect.stringContaining("needs other plugins") as unknown });
    expect(noFolder.addPlugin).not.toHaveBeenCalled();
    expect(others.addPlugin).not.toHaveBeenCalled();
  });

  it("explains a failed plan or add", async () => {
    expect(await addStarter("ws", files, [], deps({ files: new Error("busy") }))).toEqual({ kind: "failed", message: "explained: busy" });
    const refused = deps({ files: planOf(planned(details("files"))) }, () => Promise.reject(new Error("refused")));
    expect(await addStarter("ws", files, [], refused)).toEqual({ kind: "failed", message: "explained: refused" });
  });
});

describe("addStarters", () => {
  it("adds one at a time, and a failure does not stop the next", async () => {
    let running = 0;
    let most = 0;
    const terminal = askedOf(details("terminal"));
    const d = deps({ terminal: new Error("down"), files: planOf(planned(details("files"))), git: planOf(planned(details("git"))) }, async () => {
      running += 1;
      most = Math.max(most, running);
      await Promise.resolve();
      running -= 1;
      return [];
    });
    const started: string[] = [];
    const out = await addStarters("ws", [{ asked: terminal, declined: [] }, { asked: files, declined: [] }, { asked: git, declined: [] }], d, (p) => started.push(p.id));
    expect(started).toEqual(["terminal", "files", "git"]);
    expect(out).toEqual({ terminal: { kind: "failed", message: "explained: down" }, files: { kind: "added" }, git: { kind: "added" } });
    expect(d.addPlugin).toHaveBeenCalledTimes(2);
    expect(most).toBe(1);
  });

  it("keeps only the fields shown of a plugin's details", () => {
    const asked = askedOf(details("files", { ui: { slots: [] } as never }));
    expect(Object.keys(asked).sort()).toEqual(["backend", "hostFlags", "id", "name", "permissions", "power", "programFlags", "requests", "tools", "ui", "unusableHere", "version"]);
  });
});
