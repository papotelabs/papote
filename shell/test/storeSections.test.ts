// @vitest-environment jsdom
// The parts of a plugin's store page under its header (ui/settings/StoreSections.tsx), drawn: About
// with its screenshots and keywords, Dependencies, What it adds and Permissions, each with the
// states it can be in and what its links do.

import type { PluginDetails } from "@bindings/PluginDetails";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const plugins = vi.hoisted(() => { const s: { data: unknown } = { data: undefined }; return s; });
vi.mock("../src/state/plugins", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/plugins")>();
  return { ...real, usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: plugins.data }) };
});

type Asset = { status: "none" } | { status: "loading" } | { status: "ready"; url: string } | { status: "failed" };
const assets = vi.hoisted(() => ({ byPath: new Map<string, unknown>() }));
vi.mock("../src/state/pluginDetails", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/pluginDetails")>();
  return { ...real, usePluginAsset: (_p: () => string, path: () => string) => () => assets.byPath.get(path()) ?? { status: "loading" } };
});

vi.mock("../src/ui/settings/MarkdownView", () => ({
  MarkdownView: (p: { text: string; plugin: string }) => {
    const el = document.createElement("div");
    el.dataset.part = "markdown";
    el.dataset.plugin = p.plugin;
    el.textContent = p.text;
    return el;
  },
}));

import { mp as sx } from "../src/ui/settings/storeStrings";
import { AboutSection, AddsSection, DependenciesSection, PermissionsSection } from "../src/ui/settings/StoreSections";
import { details, grantOf, pluginView, snapshotOf } from "./storeFixtures";

let dispose: (() => void) | undefined;
beforeEach(() => {
  plugins.data = undefined;
  assets.byPath.clear();
  history.replaceState(null, "", "/");
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(draw: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
const all = (host: ParentNode, sel: string) => [...host.querySelectorAll<HTMLElement>(sel)];
const text = (host: ParentNode, sel: string) => q(host, sel).textContent;

const frame = { workspace: "acme", workspaceName: "Acme" };
const about = (d: PluginDetails) => mount(() => createComponent(AboutSection, { details: d, ...frame }));
const deps = (d: PluginDetails) => mount(() => createComponent(DependenciesSection, { details: d, ...frame }));
const adds = (d: PluginDetails) => mount(() => createComponent(AddsSection, { details: d, ...frame }));
const perms = (d: PluginDetails, unusable: UnusableRoot[] = [], children?: JSX.Element) =>
  mount(() => createComponent(PermissionsSection, { details: d, ...frame, unusable, children }));
const here = () => location.pathname + location.search;

describe("About", () => {
  it("shows the long text through the Markdown view, under the plugin's id", () => {
    const host = about(details({ about: "# Long text" }));
    expect(text(host, "h2")).toBe(sx("about.title"));
    expect(text(host, '[data-part="markdown"]')).toBe("# Long text");
    expect(q(host, '[data-part="markdown"]').dataset.plugin).toBe("demo");
  });

  it("stands the one-line description in for a missing long text", () => {
    const host = about(details({ description: "Only a line." }));
    expect(text(host, '[data-part="markdown"]')).toBe("Only a line.");
  });

  it("says there is no description when both texts are blank", () => {
    const host = about(details({ about: "   ", description: "" }));
    expect(host.querySelector('[data-part="markdown"]')).toBeNull();
    expect(host.textContent).toContain(sx("about.none"));
  });

  it("draws no screenshot list and no keywords when there are none", () => {
    const host = about(details());
    expect(host.querySelector("ul")).toBeNull();
    expect(host.textContent).not.toContain(sx("keywords"));
  });

  it("shows a screenshot that is loading, with its caption", () => {
    const host = about(details({ screenshots: [{ path: "shots/a.png", caption: "The main view" }] }));
    const shot = q(host, '[data-screenshot="shots/a.png"]');
    expect(shot.querySelector('[aria-busy="true"]')).not.toBeNull();
    expect(text(shot, "figcaption")).toBe("The main view");
  });

  it("shows a screenshot once it is read, as an image with its caption as text", () => {
    assets.byPath.set("shots/a.png", { status: "ready", url: "data:image/png;base64,AAAA" } satisfies Asset);
    const host = about(details({ screenshots: [{ path: "shots/a.png", caption: "The main view" }] }));
    const img = q<HTMLImageElement>(host, '[data-screenshot="shots/a.png"] img');
    expect(img.getAttribute("src")).toBe("data:image/png;base64,AAAA");
    expect(img.alt).toBe("The main view");
  });

  it("says a screenshot is not available when it failed, naming its caption", () => {
    assets.byPath.set("shots/a.png", { status: "failed" } satisfies Asset);
    const host = about(details({ screenshots: [{ path: "shots/a.png", caption: "The main view" }] }));
    const missing = q(host, '[data-screenshot="shots/a.png"] [role="img"]');
    expect(missing.textContent).toBe(sx("shots.missing"));
    expect(missing.getAttribute("aria-label")).toBe(sx("shots.missingLabel", { caption: "The main view" }));
  });

  it("draws no caption for a screenshot that has none", () => {
    assets.byPath.set("shots/a.png", { status: "failed" } satisfies Asset);
    const host = about(details({ screenshots: [{ path: "shots/a.png", caption: "" }] }));
    expect(host.querySelector("figcaption")).toBeNull();
  });

  it("lists each keyword as a link to the Marketplace searching for it", () => {
    const host = about(details({ keywords: ["dice", "sdk"] }));
    const links = all(host, "a[data-keyword]");
    expect(links.map((a) => a.dataset.keyword)).toEqual(["dice", "sdk"]);
    expect(links[0]?.getAttribute("aria-label")).toBe(sx("keyword.search", { keyword: "dice" }));
    expect(links[0]?.getAttribute("href")).toContain("q=dice");
    expect(links[0]?.getAttribute("href")).toContain("acme");
  });

  it("follows a keyword in place on a plain click and leaves a modified click to the browser", () => {
    const host = about(details({ keywords: ["dice"] }));
    const link = q<HTMLAnchorElement>(host, "a[data-keyword]");
    // The browser's own handling of a modified click is a navigation jsdom does not do: see whether the page took it, then stop it.
    let taken: boolean | undefined;
    const watch = (e: Event) => { taken = e.defaultPrevented; e.preventDefault(); };
    document.addEventListener("click", watch);
    link.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: true }));
    document.removeEventListener("click", watch);
    expect(taken).toBe(false);
    expect(here()).toBe("/");

    const plain = new MouseEvent("click", { bubbles: true, cancelable: true });
    link.dispatchEvent(plain);
    expect(plain.defaultPrevented).toBe(true);
    expect(here()).toContain("q=dice");
  });

  it("keeps a keyword with nothing left once cleaned as plain text", () => {
    const host = about(details({ keywords: ["   "] }));
    expect(host.querySelector("a[data-keyword]")).toBeNull();
    expect(all(host, "ul li")).toHaveLength(1);
  });
});

describe("Dependencies", () => {
  it("draws nothing when the plugin needs nothing and nothing needs it", () => {
    expect(deps(details()).querySelector("section")).toBeNull();
  });

  it("names the workspace the requirements are checked against", () => {
    const host = deps(details({ requires: [{ plugin: "git", range: ">=1", installed: true, satisfied: true }] }));
    expect(text(host, "h2")).toContain(sx("deps.note", { workspace: "Acme" }));
  });

  const required = (over: Partial<PluginDetails["requires"][number]>) =>
    deps(details({ requires: [{ plugin: "git", range: ">=1.0.0", installed: true, satisfied: true, name: "Git", version: "1.4.0", ...over }] }));

  it("says a requirement already added to the workspace is added", () => {
    plugins.data = snapshotOf(pluginView("git", { added: grantOf("git") }));
    const host = required({});
    const row = q(host, '[data-requires="git"]');
    expect(row.dataset.state).toBe("added");
    expect(row.textContent).toContain(sx("dep.added"));
  });

  it("says a found requirement not yet added would be added with this plugin", () => {
    plugins.data = snapshotOf(pluginView("git"));
    const host = required({});
    const row = q(host, '[data-requires="git"]');
    expect(row.dataset.state).toBe("would-add");
    expect(row.textContent).toContain(sx("dep.wouldAdd"));
  });

  it("treats a requirement as not added while the workspace's plugins are unknown", () => {
    plugins.data = undefined;
    expect(q(required({}), '[data-requires="git"]').dataset.state).toBe("would-add");
  });

  it("flags a requirement found at a version outside its range", () => {
    const row = q(required({ satisfied: false }), '[data-requires="git"]');
    expect(row.dataset.state).toBe("mismatch");
    expect(row.textContent).toContain(sx("dep.mismatch"));
  });

  it("flags a requirement that was not found, with its id as the name", () => {
    const host = required({ installed: false, name: undefined, version: undefined });
    const row = q(host, '[data-requires="git"]');
    expect(row.dataset.state).toBe("missing");
    expect(row.textContent).toContain(sx("dep.missing"));
    expect(row.querySelector("a")).toBeNull();
  });

  it("links a found requirement to its own store page", () => {
    const host = required({});
    const link = q<HTMLAnchorElement>(host, '[data-requires="git"] a');
    expect(link.textContent).toBe("Git");
    expect(link.getAttribute("href")).toContain("git");
    link.click();
    expect(here()).toContain("git");
  });

  it("lists the plugins that require this one, each with a View button to its page", () => {
    const host = deps(details({ requiredBy: [{ plugin: "board", name: "Board", range: "^1" }] }));
    const row = q(host, '[data-required-by="board"]');
    expect(row.textContent).toContain("Board");
    expect(row.textContent).toContain("requires");
    const view = q<HTMLAnchorElement>(row, "a");
    expect(view.getAttribute("aria-label")).toBe(sx("dep.viewLabel", { name: "Board" }));
    view.click();
    expect(here()).toContain("board");
  });

  it("lists the order and conflicts of a contribution with its priority and entry", () => {
    const host = deps(details({
      ordering: [{ slot: "files.save", entry: "fmt", priority: 5, before: ["a"], after: ["b", "c"], conflicts: ["d"] }],
    }));
    const group = q(host, '[data-group="ordering"]');
    expect(group.textContent).toContain("files.save");
    expect(group.textContent).toContain("fmt");
    expect(group.textContent).toContain(sx("order.priority", { priority: 5 }));
    expect(group.textContent).toContain("before a");
    expect(group.textContent).toContain("after b, c");
    expect(group.textContent).toContain("conflicts with d");
  });

  it("leaves out a contribution that orders nothing", () => {
    const host = deps(details({ ordering: [{ slot: "files.save", before: [], after: [], conflicts: [] }] }));
    expect(host.querySelector("section")).toBeNull();
  });

  it("lists the programs it needs, with their version range and whether each is required", () => {
    const host = deps(details({ permissions: { ...details().permissions, programs: { always: ["git>=2.40"], detect: ["node"] } } }));
    const rows = all(q(host, '[data-group="programs"]'), "li");
    expect(rows).toHaveLength(2);
    expect(rows[0]?.textContent).toContain("git");
    expect(rows[0]?.textContent).toContain(">=2.40");
    expect(rows[0]?.textContent).toContain(sx("program.required"));
    expect(rows[1]?.textContent).toContain("node");
    expect(rows[1]?.textContent).toContain(sx("program.optionalTag"));
  });
});

describe("What it adds", () => {
  it("draws nothing when it adds nothing", () => {
    expect(adds(details()).querySelector("section")).toBeNull();
  });

  it("draws a tile for what it adds, with the names it lends", () => {
    const host = adds(details({ adds: { slots: [{ slot: "tabs", count: 1, names: ["Board"] }], tools: ["a", "b"], agents: ["bot"], settings: 3, offers: [] } }));
    expect(all(host, "[data-adds]").map((e) => e.dataset.adds)).toEqual(["slot:tabs", "tools", "agents", "settings"]);
    expect(text(host, '[data-adds="slot:tabs"]')).toContain("Board");
    expect(text(host, '[data-adds="tools"]')).toContain("a");
  });

  it("lists the first names of a tile and counts the rest", () => {
    const tools = ["t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8"];
    const host = adds(details({ adds: { slots: [], tools, agents: [], settings: 0, offers: [] } }));
    const tile = q(host, '[data-adds="tools"]');
    expect(tile.textContent).toContain("t6");
    expect(tile.textContent).not.toContain("t7");
    expect(tile.textContent).toContain(sx("adds.more", { count: 2 }));
  });

  it("draws a tile with no names for a count alone", () => {
    const host = adds(details({ adds: { slots: [], tools: [], agents: [], settings: 2, offers: [] } }));
    const tile = q(host, '[data-adds="settings"]');
    expect(tile.querySelector("b")?.textContent).toBe("2 settings");
    expect(tile.querySelector("b + span")).toBeNull();
  });
});

describe("Permissions", () => {
  it("says it asks for nothing when it has no permission", () => {
    const host = perms(details());
    expect(text(host, "h2")).toBe(sx("perms.title"));
    expect(host.textContent).toContain(sx("perms.none"));
    expect(host.querySelector("ul")).toBeNull();
  });

  it("lists what it is granted, under the line saying it is granted when it is added", () => {
    const host = perms(details({ permissions: { ...details().permissions, network: ["api.example.com"], files: { read: ["${workspace}"], write: [], cache: [] } } }));
    expect(host.textContent).toContain(sx("perms.lead"));
    expect(host.textContent).toContain("api.example.com");
    expect(host.textContent).toContain("${workspace}");
    expect(host.textContent).not.toContain(sx("perms.none"));
  });

  it("draws the children it is given last in the section", () => {
    const child = document.createElement("div");
    child.dataset.part = "child";
    const host = perms(details(), [], child);
    expect(q(host, "section").lastElementChild).toBe(child);
  });

  it("says a root the plugin cannot start with is unusable here", () => {
    const d = details({ backend: "wasm", unusableHere: [{ root: "/opt/tool", reason: "os" }], permissions: { ...details().permissions, files: { read: ["/opt/tool"], write: [], cache: [] } } });
    const host = perms(d, d.unusableHere);
    expect(host.textContent).toContain("/opt/tool");
    expect(host.querySelector("[data-sandbox]")).not.toBeNull();
  });

  it("names a root no files line shows under the list", () => {
    const d = details({ permissions: { ...details().permissions, network: ["api.example.com"] } });
    const host = perms(d, [{ root: "/elsewhere", reason: "os" }]);
    expect(host.textContent).toContain("/elsewhere");
  });

  it("draws the sandbox line for a sandboxed backend and none for a native one", () => {
    const withNetwork = { ...details().permissions, network: ["api.example.com"] };
    expect(perms(details({ backend: "wasm", permissions: withNetwork })).querySelector('[data-sandbox="wasm"]')).not.toBeNull();
    dispose?.();
    document.body.innerHTML = "";
    expect(perms(details({ backend: "native", permissions: withNetwork })).querySelector('[data-sandbox="wasm"]')).toBeNull();
  });

  it("still shows the grant line for a native backend that lists no permission", () => {
    const host = perms(details({ backend: "native" }));
    expect(host.textContent).toContain(sx("perms.lead"));
    expect(host.textContent).not.toContain(sx("perms.none"));
  });
});
