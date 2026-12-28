// `@papote/plugin/provider`: the status body, the incidents, a tab's section and the swap of a
// page, drawn with the SDK's `el` (which needs a view's Web Worker scope, stood in for).

import { describe, expect, it, vi } from "vitest";

vi.stubGlobal("postMessage", () => undefined);
vi.stubGlobal("addEventListener", () => undefined);

const { el } = await import("../src/view/index.js");
const { incidentItems, section, statusDetail, swapPage } = await import("../src/provider/index.js");

const incident = { name: "i", status: "open", impact: "low", url: null, updatedAt: null, latestUpdate: null };
const words = {
  t: (key: string, vars: Record<string, string | number> = {}) => [key, ...Object.values(vars)].join("|"),
  word: (_family: "inc", value: string) => value.toUpperCase(),
  time: (ms: number) => `t${ms}`,
  plural: (_key: "every", count: number) => `every ${count}`,
};
const text = (node: unknown) => JSON.stringify(node);

describe("status pieces", () => {
  const updatedAt = "2025-01-01T00:00:00Z";
  const open = { ...incident, name: "Outage", url: "https://i.example", impact: "", updatedAt, latestUpdate: "Fixing" };
  const stat = { indicator: "none", url: "https://s.example", components: [{ name: "svc-a", status: "operational" }], incidents: [open], updatedAt: null };
  const options = () => ({ overall: el("ui-text", {}, ["fine"]), service: (x: { name: string }) => el("ui-text", {}, [x.name]), every: 5 });

  it("lists the open incidents under their heading, nothing when there is none", () => {
    expect(incidentItems([], words)).toEqual([]);
    const [heading, linked, quiet] = incidentItems([open, { ...incident, name: "Quiet" }], words);
    expect(text(heading)).toContain("incidents");
    expect(text(linked)).toContain("https://i.example");
    expect(text(linked)).toContain(`incidentMeta|OPEN|–|t${Date.parse(updatedAt)}`);
    expect(text(linked)).toContain("Fixing");
    expect(text(quiet)).toContain("incidentMeta|OPEN|low|–");
    expect(text(quiet)).not.toContain("href");
  });

  it("draws the status body: services, incidents, and a foot with how often it is asked", () => {
    const quiet = text(statusDetail({ ...stat, incidents: [] }, words, options()));
    expect(quiet).toContain("svc-a");
    expect(quiet).toContain("footNoIncident|every 5");
    const busy = text(statusDetail(stat, words, options()));
    expect(busy).toContain("Outage");
    expect(busy).not.toContain("footNoIncident");
    expect(busy).toContain("every 5");
  });

  it("puts the status page's own time in the foot when it has one", () => {
    expect(text(statusDetail({ ...stat, updatedAt }, words, options()))).toContain(`statusFoot|t${Date.parse(updatedAt)}|every 5`);
  });
});

describe("page pieces", () => {
  it("draws a section with its heading, what stands beside it and its body", () => {
    const body = el("ui-text", {}, ["body"]);
    const node = section("Label", [el("ui-link", { href: "https://x.example" }, ["beside"])], body);
    expect(node.props).toEqual({ label: "Label" });
    expect(text(node)).toMatch(/Label.*beside.*body/);
  });

  it("swaps a page in, removing the one on screen when there is one", () => {
    const first = { root: el("ui-stack", {}, []) };
    expect(swapPage(null, first)).toHaveLength(1);
    expect(swapPage(first, { root: el("ui-stack", {}, []) })).toHaveLength(2);
  });
});
