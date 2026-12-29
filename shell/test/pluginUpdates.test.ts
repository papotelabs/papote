// Plugin updates (row 203 step 10): `plugin.updatesChanged` off the wire, the offers' store (an
// older answer never over a newer one, review marks kept only for the offers still there), Update
// all (plans one after another, an added permission or a problem left out, installs one after
// another, a failure leaving the others installed, Undo of them all), the strip's words, the news
// split between the digest and its own toasts, and the permission change's words.

import type { UpdateOffer } from "@bindings/UpdateOffer";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { installed, offer, perms, plan, planResult } from "./pluginUpdateFakes";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const handlers = new Map<string, (params: unknown) => Promise<unknown>>();
  return {
    calls,
    handlers,
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        const h = handlers.get(method);
        return h ? h(params) : Promise.reject(new Error(`no answer for ${method}`));
      },
      onPluginInstalledChanged: () => () => {},
      onPluginUpdatesChanged: () => () => {},
      onPluginSourcesChanged: () => () => {},
      onReady: () => () => {},
    },
  };
});

// Papote's own update is no part of these tests (updateAllPapote.test.ts): none on offer.
vi.mock("../src/state/papoteUpdateStep", () => ({
  papoteUpdate: () => null,
  runPapoteUpdate: () => Promise.reject(new Error("no Papote update in these tests")),
  openGeneral: () => {},
}));

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  workspaces: { list: [] },
}));

// Remote marketplace and Updates on (Settings › Experimental): this file tests the features themselves.
const { takeFlags } = await import("../src/state/experimental");
takeFlags({ remoteMarketplace: true, updates: true });
const { parseIncoming } = await import("../src/api/incomingWire");
const { keptReview, loadUpdates, markReview, needsReview, newsMayBeTold, offerFor, pluginUpdates, SETTLE_WAIT_MS, withdrawnFor } = await import("../src/state/pluginUpdates");
const { addsPermission, allowAllUpdates, allowUpdate, batchLeft, batchOffers, batchProgress, batchTaken, cancelUpdateAll, confirmUpdateAll, startUpdateAll, updateBatch } = await import("../src/state/updateRun");
const { checkedLine, offerText, stripLine, updateAllLabel } = await import("../src/state/updateStrip");
const { newsOf, securityText, withdrawnText, withoutTold, newsReady } = await import("../src/state/pluginUpdateNews");
const { createDigestMemory, digestText, updateItems } = await import("../src/state/updateDigest");
const { diffText } = await import("../src/state/updateDiff");
const { toasts } = await import("../src/state/toasts");

const flush = () => new Promise((r) => setTimeout(r, 0));


beforeEach(async () => {
  // No offer and no review mark left from the test before.
  fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [], withdrawn: [], checkedAt: null }));
  await loadUpdates();
  fake.calls.length = 0;
  fake.handlers.clear();
  cancelUpdateAll();
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

describe("plugin.updatesChanged off the wire", () => {
  it("reads its count, and nothing malformed", () => {
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "plugin.updatesChanged", params: { count: 2 } }))).toEqual({ kind: "plugin-updates-changed", count: 2 });
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "plugin.updatesChanged", params: { count: -1 } }))).toBeNull();
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "plugin.updatesChanged", params: {} }))).toBeNull();
  });
});

describe("the offers' store", () => {
  it("reads the offers and the withdrawn versions, and finds them by plugin", async () => {
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [offer("git")], withdrawn: [{ plugin: "jira", version: "2.0.0", source: "acme" }], checkedAt: 5 }));
    await loadUpdates();
    expect(pluginUpdates.load).toEqual({ status: "ready" });
    expect(offerFor("git")?.offered).toBe("1.1.0");
    expect(offerFor("jira")).toBeNull();
    expect(withdrawnFor("jira")?.version).toBe("2.0.0");
    expect(pluginUpdates.checkedAt).toBe(5);
  });

  it("never lets an older answer replace a newer one", async () => {
    let first: (v: unknown) => void = () => {};
    fake.handlers.set("plugin.updates", () => new Promise((r) => { first = r; }));
    const older = loadUpdates();
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [], withdrawn: [], checkedAt: 9 }));
    await loadUpdates();
    first({ offers: [offer("old")], withdrawn: [], checkedAt: 1 });
    await older;
    expect(pluginUpdates.offers).toEqual([]);
    expect(pluginUpdates.checkedAt).toBe(9);
  });

  it("keeps a review mark only while its offer is the same", async () => {
    expect(keptReview({ "git@1.1.0": true, "gone@2.0.0": true }, [offer("git"), offer("gone", { offered: "2.1.0" })])).toEqual({ "git@1.1.0": true });
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [offer("git")], withdrawn: [], checkedAt: 1 }));
    await loadUpdates();
    markReview(offer("git"));
    expect(needsReview(offer("git"))).toBe(true);
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [offer("git", { offered: "1.2.0" })], withdrawn: [], checkedAt: 2 }));
    await loadUpdates();
    expect(needsReview(offer("git", { offered: "1.2.0" }))).toBe(false);
  });

  it("holds the boot's news until the server says it settled", async () => {
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [offer("git")], withdrawn: [], checkedAt: null, settled: false }));
    await loadUpdates();
    expect(pluginUpdates.settled).toBe(false);
    expect(newsMayBeTold()).toBe(false);
    expect(newsReady()).toBe(false);
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [offer("git")], withdrawn: [], checkedAt: 1, settled: true }));
    await loadUpdates();
    expect(pluginUpdates.settled).toBe(true);
    expect(newsMayBeTold()).toBe(true);
    expect(newsReady()).toBe(true);
    expect(SETTLE_WAIT_MS).toBeGreaterThan(0);
  });

  it("reads a server that answers no `settled` as unsettled", async () => {
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [], withdrawn: [], checkedAt: null }));
    await loadUpdates();
    expect(pluginUpdates.settled).toBe(false);
  });

  it("says a failure and keeps what was shown", async () => {
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [offer("git")], withdrawn: [], checkedAt: 1 }));
    await loadUpdates();
    fake.handlers.set("plugin.updates", () => Promise.reject(new Error("socket closed")));
    await loadUpdates();
    expect(pluginUpdates.load).toEqual({ status: "error", message: "socket closed" });
    expect(pluginUpdates.offers).toHaveLength(1);
  });
});

describe("Update all", () => {
  it("an added permission or a conflict is reviewed alone", () => {
    expect(addsPermission(plan("a"))).toBe(false);
    expect(addsPermission(plan("a", { permissions: { added: perms({ network: ["api.github.com"] }), removed: perms(), addedItems: ["network:api.github.com"], removedItems: [] } }))).toBe(true);
    expect(addsPermission(plan("a", { conflicts: [{ id: "b", name: "B" }] }))).toBe(true);
    // An added item the drawn block cannot say (a glob) still asks.
    const glob = { added: perms(), removed: perms(), addedItems: ["network:https://*.docker.io"], removedItems: [] };
    expect(addsPermission(plan("a", { permissions: glob }))).toBe(true);
    // A removed permission alone is no reason to ask.
    expect(addsPermission(plan("a", { permissions: { added: perms(), removed: perms({ network: ["x.org"] }), addedItems: [], removedItems: ["network:x.org"] } }))).toBe(false);
  });

  it("takes every offer, however many: those not known to need a review first, then the others", () => {
    const many = Array.from({ length: 20 }, (_, i) => offer(`p${i}`));
    const { take, review, planReview } = batchOffers(many, (o) => o.plugin === "p0");
    expect(review.map((o) => o.plugin)).toEqual(["p0"]);
    expect(take).toHaveLength(19);
    expect(take[0]?.plugin).toBe("p1");
    // The one to review is planned too, after the others.
    expect(planReview.map((o) => o.plugin)).toEqual(["p0"]);
    const few = batchOffers([offer("a"), offer("b")], (o) => o.plugin === "a");
    expect(few.take.map((o) => o.plugin)).toEqual(["b"]);
    expect(few.planReview.map((o) => o.plugin)).toEqual(["a"]);
  });

  it("plans one after another with the offered version, leaving out what adds a permission or cannot be", async () => {
    let planning = 0;
    let most = 0;
    fake.handlers.set("plugin.sourcePlan", async (params) => {
      planning += 1;
      most = Math.max(most, planning);
      await flush();
      planning -= 1;
      const { plugin } = params as { plugin: string };
      if (plugin === "files") return planResult(plan("files", { permissions: { added: perms({ programs: { always: ["git"], detect: [] } }), removed: perms(), addedItems: ["program:git"], removedItems: [] } }));
      if (plugin === "jira") return planResult(plan("jira", { problems: [{ kind: "incompatible", papote: "0.3.0", range: ">=0.4" }] }));
      if (plugin === "slack") throw new Error("offline");
      if (plugin === "docker") return planResult(plan("docker", { conflicts: [{ id: "podman", name: "Podman" }] }));
      return planResult(plan(plugin));
    });
    await startUpdateAll([offer("git"), offer("files"), offer("jira"), offer("slack"), offer("docker")], (id) => id.toUpperCase());
    expect(most).toBe(1);
    expect(fake.calls[0]).toEqual({ method: "plugin.sourcePlan", params: { source: "acme", plugin: "git", version: "1.1.0" } });
    expect(updateBatch.phase).toBe("confirm");
    expect(updateBatch.items.map((i) => [i.offer.plugin, i.status])).toEqual([["git", "ready"], ["files", "review"], ["jira", "refused"], ["slack", "refused"], ["docker", "conflict"]]);
    expect(updateBatch.items[3]?.message).toBe("offline");
    expect(updateBatch.items[4]?.message).toBe("it conflicts with Podman: review it on its card.");
    expect(needsReview(offer("files"))).toBe(true);
    expect(needsReview(offer("docker"))).toBe(true);
    // The one that adds a permission keeps its plan, to show what it adds, and is not taken until allowed.
    expect(updateBatch.items[1]?.plan?.permissions.addedItems).toEqual(["program:git"]);
    expect(batchTaken(updateBatch.items).map((i) => i.offer.plugin)).toEqual(["git"]);
    expect(batchLeft(updateBatch.items).map((i) => i.offer.plugin)).toEqual(["jira", "slack", "docker"]);
  });

  it("installs the ready ones one after another; a failure leaves the others, and Undo puts them all back", async () => {
    fake.handlers.set("plugin.sourcePlan", (params) => Promise.resolve(planResult(plan((params as { plugin: string }).plugin))));
    await startUpdateAll([offer("git"), offer("files"), offer("jira")], (id) => id);
    expect(batchProgress(updateBatch.items, updateBatch.phase)).toEqual({ done: 3, count: 3 });
    fake.handlers.set("plugin.install", (params) => {
      const { planId } = params as { planId: string };
      return planId === "plan-files" ? Promise.reject(new Error("disk full")) : Promise.resolve(installed(planId.slice(5)));
    });
    await confirmUpdateAll();
    expect(fake.calls.filter((c) => c.method === "plugin.install").map((c) => c.params)).toEqual([{ planId: "plan-git" }, { planId: "plan-files" }, { planId: "plan-jira" }]);
    expect(updateBatch.phase).toBe("idle");
    const [toast] = toasts.list;
    if (toast?.kind !== "view") throw new Error("expected the Update all toast");
    expect(toast.view).toMatchObject({ text: "2 updated; files failed: disk full", action: "Undo", tone: "danger" });
    fake.handlers.set("plugin.undoInstall", (params) => Promise.resolve(installed((params as { plugin: string }).plugin, null)));
    toasts.act(toast.id);
    await flush();
    await flush();
    expect(fake.calls.filter((c) => c.method === "plugin.undoInstall").map((c) => c.params)).toEqual([{ plugin: "jira" }, { plugin: "git" }]);
    const [after] = toasts.list;
    expect(after?.kind === "view" ? after.view.text : null).toBe("2 updates undone");
  });

  it("names every install that failed, not the first alone", async () => {
    fake.handlers.set("plugin.sourcePlan", (params) => Promise.resolve(planResult(plan((params as { plugin: string }).plugin))));
    await startUpdateAll([offer("git"), offer("files"), offer("security")], (id) => id);
    fake.handlers.set("plugin.install", (params) => {
      const { planId } = params as { planId: string };
      if (planId === "plan-files") return Promise.reject(new Error("disk full"));
      if (planId === "plan-security") return Promise.reject(new Error("offline"));
      return Promise.resolve(installed(planId.slice(5)));
    });
    await confirmUpdateAll();
    const [toast] = toasts.list;
    if (toast?.kind !== "view") throw new Error("expected the Update all toast");
    expect(toast.view).toMatchObject({ text: "1 updated; 2 failed. files: disk full · security: offline", action: "Undo", tone: "danger" });
  });

  const adds = (p: string) => plan(p, { permissions: { added: perms({ network: ["api.x.org"] }), removed: perms(), addedItems: ["network:api.x.org"], removedItems: [] } });

  it("leaves out what adds a permission while it is not allowed", async () => {
    fake.handlers.set("plugin.sourcePlan", (params) => {
      const { plugin } = params as { plugin: string };
      return Promise.resolve(planResult(plugin === "files" ? adds("files") : plan(plugin)));
    });
    await startUpdateAll([offer("git"), offer("files")], (id) => id);
    fake.handlers.set("plugin.install", (params) => Promise.resolve(installed((params as { planId: string }).planId.slice(5))));
    allowUpdate("files", true);
    allowUpdate("files", false);
    await confirmUpdateAll();
    expect(fake.calls.filter((c) => c.method === "plugin.install").map((c) => c.params)).toEqual([{ planId: "plan-git" }]);
    const [toast] = toasts.list;
    expect(toast?.kind === "view" ? toast.view.text : null).toBe("1 plugin updated");
  });

  it("installs an allowed one with the others, its own plan, in the same run with one Undo", async () => {
    // Files was found to add a permission before: it is planned again to show what it adds.
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [offer("git"), offer("files"), offer("jira")], withdrawn: [], checkedAt: 1 }));
    await loadUpdates();
    markReview(offer("files"));
    fake.handlers.set("plugin.sourcePlan", (params) => {
      const { plugin } = params as { plugin: string };
      return Promise.resolve(planResult(plugin === "git" ? plan("git") : adds(plugin)));
    });
    await startUpdateAll([offer("git"), offer("files"), offer("jira")], (id) => id);
    expect(fake.calls.filter((c) => c.method === "plugin.sourcePlan").map((c) => (c.params as { plugin: string }).plugin)).toEqual(["git", "jira", "files"]);
    expect(updateBatch.items.map((i) => [i.offer.plugin, i.status])).toEqual([["git", "ready"], ["jira", "review"], ["files", "review"]]);
    allowAllUpdates(true);
    expect(batchTaken(updateBatch.items)).toHaveLength(3);
    fake.handlers.set("plugin.install", (params) => Promise.resolve(installed((params as { planId: string }).planId.slice(5))));
    await confirmUpdateAll();
    expect(fake.calls.filter((c) => c.method === "plugin.install").map((c) => c.params)).toEqual([{ planId: "plan-git" }, { planId: "plan-jira" }, { planId: "plan-files" }]);
    expect(updateBatch.phase).toBe("idle");
    const [toast] = toasts.list;
    if (toast?.kind !== "view") throw new Error("expected the Update all toast");
    expect(toast.view).toMatchObject({ text: "3 plugins updated", action: "Undo", tone: "success" });
    fake.handlers.set("plugin.undoInstall", (params) => Promise.resolve(installed((params as { plugin: string }).plugin, null)));
    toasts.act(toast.id);
    for (let i = 0; i < 4; i += 1) await flush();
    expect(fake.calls.filter((c) => c.method === "plugin.undoInstall").map((c) => c.params)).toEqual([{ plugin: "files" }, { plugin: "jira" }, { plugin: "git" }]);
  });

  it("Cancel installs nothing, and a cancelled run's late plans change nothing", async () => {
    let answer: (v: unknown) => void = () => {};
    fake.handlers.set("plugin.sourcePlan", () => new Promise((r) => { answer = r; }));
    const run = startUpdateAll([offer("git")], (id) => id);
    cancelUpdateAll();
    answer(planResult(plan("git")));
    await run;
    expect(updateBatch).toMatchObject({ phase: "idle", items: [] });
    expect(fake.calls.some((c) => c.method === "plugin.install")).toBe(false);
  });
});

describe("the strip's words", () => {
  it("lists each offer, a security fix and a withdrawn version marked, and what needs a review", () => {
    const offers = [offer("git", { installed: "2.4.1", offered: "2.5.0" }), offer("security", { installed: "1.7.2", offered: "1.8.0", security: true }), offer("files", { activeYanked: true })];
    const names: Record<string, string> = { git: "Git", security: "Security", files: "Files" };
    expect(offerText(offers[1] as UpdateOffer, "Security")).toBe("Security 1.7.2 → 1.8.0, a security fix");
    expect(stripLine(offers, (id) => names[id] ?? id, (o) => o.plugin === "files")).toBe(
      "Git 2.4.1 → 2.5.0 · Security 1.7.2 → 1.8.0, a security fix · Files 1.0.0 → 1.1.0, 1.0.0 withdrawn by its source · each from the source it was installed from · Files adds a permission: review it on its card",
    );
  });

  it("marks an offer the policy applies by itself", () => {
    expect(offerText(offer("git", { installed: "1.0.0", offered: "1.0.1", automatic: true }), "Git")).toBe("Git 1.0.0 → 1.0.1, applied by the update policy");
    expect(offerText(offer("sec", { installed: "1.0.0", offered: "1.0.1", automatic: true, security: true }), "Sec")).toBe("Sec 1.0.0 → 1.0.1, a security fix, applied by the update policy");
    expect(offerText(offer("git", { installed: "1.0.0", offered: "1.1.0" }), "Git")).toBe("Git 1.0.0 → 1.1.0");
  });

  it("names the button by how many it takes", () => {
    expect(updateAllLabel(1)).toBe("Update");
    expect(updateAllLabel(2)).toBe("Update both");
    expect(updateAllLabel(5)).toBe("Update all");
  });

  it("says when a source was last checked and how many updates there are", () => {
    const ago = () => "4 minutes ago";
    expect(checkedLine(null, null, 0, ago)).toMatch(/No source has been checked yet/);
    expect(checkedLine(null, 1, 0, ago)).toMatch(/Last checked 4 minutes ago · no update\.$/);
    expect(checkedLine(1, 1, 1, ago)).toMatch(/Last checked 4 minutes ago · 1 update, listed above the plugins\.$/);
    expect(checkedLine(1, 2, 2, ago)).toMatch(/Last checked 4 minutes ago · 2 updates, listed above the plugins\.$/);
  });

  it("claims no outcome before the update check ran: the rows' read time alone", () => {
    const line = checkedLine(1, null, 0, () => "30 minutes ago");
    expect(line).toMatch(/Last checked 30 minutes ago\.$/);
    expect(line).not.toMatch(/update/i);
  });

  it("dates the update check's outcome by the check, not by a row's later read", () => {
    const ago = (ms: number) => (ms === 2 ? "1 minute ago" : "2 hours ago");
    expect(checkedLine(2, 1, 0, ago)).toMatch(/Last checked 1 minute ago · the update check 2 hours ago found no update\.$/);
    expect(checkedLine(2, 1, 3, ago)).toMatch(/Last checked 1 minute ago · the update check 2 hours ago found 3 updates, listed above the plugins\.$/);
  });
});

describe("what the plugin updates tell", () => {
  const nameOf = (id: string) => id.toUpperCase();
  it("puts a plain offer in the digest, a security fix and a withdrawn version in their own", () => {
    const news = newsOf([offer("git"), offer("sec", { security: true }), offer("old", { activeYanked: true, security: true })], [{ plugin: "jira", version: "2.0.0", source: "acme" }], nameOf, "ask");
    expect(news.digest).toEqual([{ name: "GIT", version: "1.1.0", plugin: "git" }]);
    expect(news.security).toEqual([{ name: "SEC", version: "1.1.0", plugin: "sec" }]);
    expect(news.withdrawn).toEqual([{ name: "OLD", version: "1.0.0", plugin: "old" }, { name: "JIRA", version: "2.0.0", plugin: "jira" }]);
    expect(securityText(news.security)).toBe("Security fix: SEC 1.1.0 is available");
    expect(withdrawnText(news.withdrawn)).toBe("2 plugin versions in use were withdrawn by their sources");
    expect(withdrawnText(news.withdrawn.slice(0, 1))).toBe("OLD 1.0.0, in use, was withdrawn by its source");
  });

  it("leaves out an offer the policy applies by itself, from the digest and the security notice", () => {
    const news = newsOf([offer("git", { automatic: true }), offer("sec", { security: true, automatic: true }), offer("files")], [], nameOf, "patch-security");
    expect(news.digest).toEqual([{ name: "FILES", version: "1.1.0", plugin: "files" }]);
    expect(news.security).toEqual([]);
    // A withdrawn version in use is still said.
    expect(newsOf([offer("old", { activeYanked: true, automatic: true })], [], nameOf, "ask").withdrawn).toHaveLength(1);
  });

  it("at boot folds everything into one digest, security fixes and withdrawn versions first", () => {
    const news = newsOf([offer("git"), offer("sec", { security: true }), offer("old", { activeYanked: true })], [{ plugin: "jira", version: "2.0.0", source: "acme" }], nameOf, "ask", true);
    expect(news.digest.map((i) => i.plugin)).toEqual(["sec", "old", "jira", "git"]);
    expect(news.security).toEqual([]);
    expect(news.withdrawn).toEqual([]);
    expect(digestText(news.digest)).toBe("4 updates are available");
  });

  it("later news leaves out what the boot digest told", () => {
    const later = newsOf([offer("git"), offer("sec", { security: true }), offer("new", { security: true })], [], nameOf, "ask");
    const left = withoutTold(later, new Set(["git@1.1.0", "sec@1.1.0"]));
    expect(left.digest).toEqual([]);
    expect(left.security.map((i) => i.plugin)).toEqual(["new"]);
  });

  it("tells nothing under the policy Never", () => {
    expect(newsOf([offer("git")], [{ plugin: "jira", version: "2.0.0", source: "acme" }], nameOf, "never")).toEqual({ digest: [], security: [], withdrawn: [] });
  });

  it("joins Papote's own update in one digest, each remembered by its id", () => {
    const papote = { status: { state: { kind: "available" as const, version: "0.3.0", notes: null, date: null } }, laterVersion: null };
    const items = updateItems(papote, [{ name: "Git", version: "1.1.0", plugin: "git" }]);
    expect(items.map((i) => i.name)).toEqual(["Papote", "Git"]);
    expect(digestText(items)).toBe("2 updates are available");
    const memory = createDigestMemory();
    expect(memory.fresh(items)).toBe(true);
    // Its name read later is the same news.
    expect(memory.fresh([{ name: "Papote", version: "0.3.0" }, { name: "git", version: "1.1.0", plugin: "git" }])).toBe(false);
    expect(memory.fresh([{ name: "Git", version: "1.2.0", plugin: "git" }])).toBe(true);
  });
});

describe("an update's permission change in words", () => {
  it("lists each row and its values", () => {
    expect(diffText([{ title: "Programs", values: ["git"] }, { title: "Network", values: ["api.github.com", "github.com"] }])).toBe("programs git; network api.github.com, github.com");
  });
});
