import type { Adds } from "@bindings/Adds";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginView } from "@bindings/PluginView";
import type { Requirement } from "@bindings/Requirement";
import { describe, expect, it } from "vitest";
import { codes } from "../src/api/rpc";
import { filterItems, indexItems, marketItems } from "../src/state/marketplace";
import { MAX_ASSET_BASE64, imageDataUrl } from "../src/plugins/imageData";
import {
  aboutImagePath,
  addRows,
  failureOf,
  permissionRows,
  programRows,
  requirementNote,
  requirementState,
  safeHttpsUrl,
  slotTitle,
} from "../src/state/storePage";

function view(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "idle", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}

const NO_PERMS: PluginPermissions = { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [] };
const NO_ADDS: Adds = { slots: [], tools: [], agents: [], settings: 0, offers: [] };

describe("cards from the new PluginView fields", () => {
  it("carries category, publisher, logo and keywords", () => {
    const [demo, bare] = marketItems({ plugins: {
      demo: view("demo", { category: " Examples ", publisher: { name: "Papote", url: "https://papote.dev" }, logo: "logo.svg", keywords: ["dice", "sdk"] }),
      zeta: view("zeta", { category: "  ", publisher: { name: " " } }),
    } });
    expect(demo).toMatchObject({ category: "Examples", publisher: "Papote", logo: "logo.svg", keywords: ["dice", "sdk"] });
    expect(bare).toMatchObject({ category: null, publisher: null, logo: null, keywords: [] });
  });

  it("finds a plugin by keyword and by publisher", () => {
    const items = indexItems(marketItems({ plugins: {
      demo: view("demo", { name: "Demo", keywords: ["Dice", "tutorial"], publisher: { name: "Papote" } }),
      other: view("other", { name: "Other", publisher: { name: "Acme" } }),
    } }));
    const ids = (query: string) => filterItems(items, { query, category: null, source: "all", sort: "relevance" }).map((i) => i.id);
    expect(ids("dice")).toEqual(["demo"]);
    expect(ids("tuto")).toEqual(["demo"]);
    expect(ids("acme")).toEqual(["other"]);
    expect(ids("dice acme")).toEqual([]);
  });
});

describe("plugin.details failures", () => {
  it("names an unknown id and a refused manifest", () => {
    expect(failureOf(codes.notFound)).toBe("not-found");
    expect(failureOf(codes.pluginUnavailable)).toBe("refused");
    expect(failureOf(codes.invalidParams)).toBe("other");
    expect(failureOf(codes.disconnected)).toBe("other");
    expect(failureOf(null)).toBe("other");
  });
});

describe("links", () => {
  it("keeps https only", () => {
    expect(safeHttpsUrl("https://papote.dev/plugins/demo")).toBe("https://papote.dev/plugins/demo");
    expect(safeHttpsUrl("  HTTPS://Papote.dev ")).toBe("https://papote.dev/");
    for (const bad of [
      "http://papote.dev", "javascript:alert(1)", "JaVaScRiPt:alert(1)", "data:text/html,<script>", "vbscript:msgbox",
      "file:///etc/passwd", "//papote.dev", "/relative", "papote.dev", "mailto:a@b.c", "https://user:pw@papote.dev",
      "", "https://", "java\tscript:alert(1)", `https://${"a".repeat(3000)}.dev`,
    ]) {
      expect(safeHttpsUrl(bad), bad).toBeNull();
    }
    expect(safeHttpsUrl(undefined)).toBeNull();
    expect(safeHttpsUrl(null)).toBeNull();
  });
});

describe("images", () => {
  it("makes a data URL for an image type and plain base64 only", () => {
    expect(imageDataUrl({ mime: "image/png", data: "iVBORw0KGgo=" })).toBe("data:image/png;base64,iVBORw0KGgo=");
    expect(imageDataUrl({ mime: "IMAGE/SVG+XML", data: "PHN2Zz4=" })).toBe("data:image/svg+xml;base64,PHN2Zz4=");
    expect(imageDataUrl({ mime: "text/html", data: "PGI+" })).toBeNull();
    expect(imageDataUrl({ mime: "image/png;x=1", data: "AA==" })).toBeNull();
    expect(imageDataUrl({ mime: "image/png", data: "" })).toBeNull();
    // A quote or a comma could leave the URL; neither is base64.
    expect(imageDataUrl({ mime: "image/png", data: "AA\"onerror=alert(1)" })).toBeNull();
    expect(imageDataUrl({ mime: "image/png", data: "AA,<svg>" })).toBeNull();
    expect(imageDataUrl({ mime: "image/png", data: "A".repeat(MAX_ASSET_BASE64 + 4) })).toBeNull();
    // An asset may be larger than a ui-image (2.5 MiB): up to MAX_ASSET_BASE64 characters.
    expect(imageDataUrl({ mime: "image/png", data: "A".repeat(MAX_ASSET_BASE64) })).not.toBeNull();
  });

  it("lets Markdown show only the images aboutImages lists", () => {
    const listed = ["screenshots/tab.png", "./img/a.png"];
    expect(aboutImagePath("screenshots/tab.png", listed)).toBe("screenshots/tab.png");
    expect(aboutImagePath("./screenshots/tab.png", listed)).toBe("screenshots/tab.png");
    expect(aboutImagePath("img/a.png", listed)).toBe("./img/a.png");
    for (const bad of ["../secret.png", "/etc/x.png", "https://evil.dev/x.png", "screenshots/TAB.png", "", "data:image/png;base64,AA"]) {
      expect(aboutImagePath(bad, listed), bad).toBeNull();
    }
    expect(aboutImagePath("screenshots/tab.png", [])).toBeNull();
  });
});

describe("dependencies", () => {
  const req = (over: Partial<Requirement>): Requirement => ({ plugin: "dice-faces", range: ">=1.0.0 <2.0.0", installed: true, ...over });

  it("reads a requirement against the workspace: added, would be added, wrong version, missing", () => {
    expect(requirementState(req({ satisfied: true }), true)).toBe("added");
    expect(requirementState(req({}), true)).toBe("added");
    expect(requirementState(req({ satisfied: true }), false)).toBe("would-add");
    expect(requirementState(req({ satisfied: false }), true)).toBe("mismatch");
    expect(requirementState(req({ installed: false }), false)).toBe("missing");
    expect(requirementNote(req({ name: "Dice faces", version: "1.2.0", satisfied: true }), true, "Dev")).toBe("Dice faces 1.2.0 is added to Dev, which fits.");
    expect(requirementNote(req({ name: "Dice faces", version: "1.2.0", satisfied: true }), false, "Dev")).toBe(
      "Dice faces 1.2.0 is found but not added to Dev: adding this plugin adds it too.",
    );
    expect(requirementNote(req({ name: "Dice faces", version: "2.0.0", satisfied: false }), false, "Dev")).toBe("Dice faces 2.0.0 is found, but this plugin needs >=1.0.0 <2.0.0.");
    expect(requirementNote(req({ installed: false }), false, "Dev")).toBe("dice-faces is not found in this Papote, so this plugin cannot be added.");
  });

  it("splits a program from its version range", () => {
    expect(programRows({ always: ["node>=22.6", "git"], detect: ["gh"] })).toEqual([
      { program: "node", range: ">=22.6", always: true },
      { program: "git", range: null, always: true },
      { program: "gh", range: null, always: false },
    ]);
  });
});

describe("what it adds", () => {
  it("names each slot, counts, and lists tools, agents, settings and offers", () => {
    const rows = addRows({
      ...NO_ADDS,
      slots: [
        { slot: "shell.tab", count: 1, names: ["Dice"] },
        { slot: "conversation.card", count: 2, names: ["dice", "coin"] },
        { slot: "shell.status", count: 0, names: [] },
        { slot: "acme.board", count: 3, names: [] },
      ],
      tools: ["roll_dice"],
      agents: ["roller"],
      settings: 3,
      offers: [{ id: "faces", kind: "many" }],
    });
    expect(rows.map((r) => r.title)).toEqual(["A tab", "2 cards", "3 entries for another plugin", "A tool for agents", "An agent", "3 settings", "A slot for other plugins: faces"]);
    expect(rows[0]).toMatchObject({ key: "slot:shell.tab", names: ["Dice"] });
    expect(rows[2]?.icon).toBe("plug");
    expect(rows[6]?.names).toEqual(["many"]);
  });

  it("names a slot in words, never by its id, and another plugin's slot by that plugin", () => {
    const rows = addRows(
      {
        ...NO_ADDS,
        slots: [
          { slot: "dashboard.panel", count: 5, names: [] },
          { slot: "files.editor.hover", count: 1, names: [] },
          { slot: "shell.menu", count: 2, names: [] },
          { slot: "demo.face", count: 1, names: [] },
        ],
      },
      (id) => (id === "demo" ? "Demo" : null),
    );
    expect(rows.map((r) => r.title)).toEqual(["5 Dashboard panels", "A hover card for the editor", "2 menu items", "An entry for Demo"]);
    expect(slotTitle("acme.board", 1, () => null)).toBe("An entry for another plugin");
  });

  it("counts a manifest's `constructor` slot as an unknown slot, not as Object's", () => {
    const rows = addRows({ ...NO_ADDS, slots: [{ slot: "constructor", count: 2, names: [] }, { slot: "toString", count: 1, names: [] }] });
    expect(rows.map((r) => r.title)).toEqual(["2 entries for another plugin", "An entry for another plugin"]);
    expect(rows.map((r) => r.icon)).toEqual(["plug", "plug"]);
  });

  it("is empty for a plugin that adds nothing", () => {
    expect(addRows(NO_ADDS)).toEqual([]);
  });
});

describe("permissions", () => {
  it("lists what is declared, secrets last", () => {
    const rows = permissionRows({
      ...NO_PERMS,
      network: ["https://api.github.com"],
      files: { read: ["${workspace}/.git/config"], write: [], cache: [] },
      programs: { always: ["node>=22.6"], detect: [] },
      secrets: [{ id: "token", label: "GitHub token", description: "Read access." }],
    });
    expect(rows.map((r) => r.key)).toEqual(["network", "files.read", "programs.always", "secret:token"]);
    expect(rows[3]).toMatchObject({ title: "Secret: GitHub token", note: "Read access." });
    expect(permissionRows(NO_PERMS)).toEqual([]);
  });
});
