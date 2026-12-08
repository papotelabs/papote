import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { afterEach, describe, expect, it, vi } from "vitest";
import { marketItems } from "../src/state/marketplace";
import { cantStartText } from "../src/state/pluginCountStrings";
import {
  NO_HOME_TEXT,
  blockingRoots,
  hostOsOf,
  needsFolder,
  pluginLine,
  unmatched,
  unusableList,
  rootNote,
  unusableText,
} from "../src/state/unusable";

describe("the OS a root cannot be used on", () => {
  it("is read from the user agent", () => {
    expect(hostOsOf("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0")).toBe("Windows");
    expect(hostOsOf("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15")).toBe("macOS");
    expect(hostOsOf("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36")).toBe("Linux");
    expect(hostOsOf("")).toBeNull();
  });

  it("names the reason, with this system when the OS is unknown", () => {
    expect(unusableText("os", "Windows")).toBe("Can't be used on Windows");
    expect(unusableText("os", "Linux")).toBe("Can't be used on Linux");
    expect(unusableText("os", null)).toBe("Can't be used on this system");
    expect(unusableText("appData", "Windows")).toBe("Refused: it would reach Papote's own data");
  });
});

describe("the shell's OS read where navigator is Node's own", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  it("is unknown for Node's user agent, not taken for any OS", async () => {
    vi.stubGlobal("navigator", { userAgent: "Node.js/22" });
    vi.resetModules();
    const { HOST_OS } = await import("../src/state/unusable");
    expect(HOST_OS).toBeNull();
    expect(hostOsOf("Node.js/22")).toBeNull();
  });

  it("is unknown when there is no navigator at all", async () => {
    vi.stubGlobal("navigator", undefined);
    vi.resetModules();
    const { HOST_OS } = await import("../src/state/unusable");
    expect(HOST_OS).toBeNull();
  });
});

describe("a root on a machine with no home folder (noHome)", () => {
  const home = { root: "${home}/.cargo", reason: "noHome" as const };

  it("is named as the other unusable notes are, with no folder link", () => {
    expect(unusableText("noHome", "Linux")).toBe("Can't be used: this machine has no home folder");
    expect(NO_HOME_TEXT).toBe("Can't be used: this machine has no home folder");
    expect(rootNote([home], "${home}/.cargo", "Linux")).toEqual({ kind: "unusable", text: NO_HOME_TEXT });
  });

  it("is read from the wire", () => {
    expect(unusableList([{ root: "${home}", reason: "noHome" }])).toEqual([{ root: "${home}", reason: "noHome" }]);
  });

  it("counts in the can't-start line, as os and appData do, and noFolder does not", () => {
    const roots = [
      { root: "/opt/tool", reason: "os" as const },
      home,
      { root: "${workspace}", reason: "noFolder" as const },
    ];
    expect(blockingRoots(roots)).toEqual([{ root: "/opt/tool", reason: "os" }, home]);
    expect(cantStartText("Tool", blockingRoots(roots).length)).toBe("Tool can't start while it asks for these folders.");
    expect(needsFolder([home])).toBe(false);
    expect(pluginLine([home], true, "Linux")).toBe(
      "Won't start: it asks for ${home}/.cargo, which needs a home folder this machine doesn't have.",
    );
  });

  it("takes the one reason the core gives a root: the shell ranks none (os > appData > noHome > noFolder is the core's)", () => {
    // A root reported twice (never by the core) keeps its first reason: the shell does not re-rank.
    expect(unusableList([{ root: "${home}", reason: "noHome" }, { root: "${home}", reason: "appData" }])).toEqual([
      { root: "${home}", reason: "noHome" },
    ]);
    expect(rootNote([{ root: "${home}", reason: "appData" }], "${home}", "Linux")?.text).toBe(
      "Refused: it would reach Papote's own data",
    );
  });
});

describe("unusableHere as received", () => {
  it("is empty when absent, as on a card written before the field", () => {
    expect(unusableList(undefined)).toEqual([]);
    expect(unusableList(null)).toEqual([]);
    expect(unusableList("nope")).toEqual([]);
  });

  it("keeps well-formed entries, drops the rest and repeated roots", () => {
    expect(
      unusableList([
        { root: "/opt/tool", reason: "os" },
        { root: "${home}", reason: "appData" },
        { root: "/opt/tool", reason: "appData" },
        { root: 3, reason: "os" },
        { root: "/x", reason: "nope" },
        null,
        "/y",
      ]),
    ).toEqual([
      { root: "/opt/tool", reason: "os" },
      { root: "${home}", reason: "appData" },
    ]);
  });
});

describe("a warning beside its root", () => {
  const roots = [
    { root: "/opt/tool", reason: "os" as const },
    { root: "${home}", reason: "appData" as const },
  ];

  it("matches the root by its exact text only", () => {
    expect(rootNote(roots, "/opt/tool", "Windows")).toEqual({ kind: "unusable", text: "Can't be used on Windows" });
    expect(rootNote(roots, "${home}", "Windows")?.text).toBe("Refused: it would reach Papote's own data");
    expect(rootNote(roots, "/opt/tool/", "Windows")).toBeNull();
    expect(rootNote(roots, "${workspace}", "Windows")).toBeNull();
    expect(rootNote([], "/opt/tool", "Windows")).toBeNull();
  });

  it("names on a line of its own a root that no value shows", () => {
    expect(unmatched(roots, ["/opt/tool", "${workspace}"])).toEqual([{ root: "${home}", reason: "appData" }]);
    expect(unmatched(roots, ["/opt/tool", "${home}"])).toEqual([]);
  });

  it("says the plugin cannot start", () => {
    expect(cantStartText("Tool", 1)).toBe("Tool can't start while it asks for this folder.");
    expect(cantStartText("Tool", 2)).toBe("Tool can't start while it asks for these folders.");
  });
});

describe("a listed plugin", () => {
  it("says why it won't start once added, and that it would not before", () => {
    const roots = [{ root: "/opt/tool", reason: "os" as const }, { root: "${home}", reason: "appData" as const }];
    expect(pluginLine(roots, true, "Windows")).toBe(
      "Won't start: it asks for /opt/tool, which can't be used on Windows; ${home}, which would reach Papote's own data.",
    );
    expect(pluginLine(roots.slice(0, 1), false, "Windows")).toBe(
      "Would not start here: it asks for /opt/tool, which can't be used on Windows.",
    );
    expect(pluginLine([], true, "Windows")).toBeNull();
  });

  it("carries the roots into the Marketplace card, none from a server that sends none", () => {
    const view = (id: string, over: Partial<PluginView>): PluginView => ({
      id, name: id, version: "1.0.0", description: "", added: null, state: "idle", keepAlive: false, error: null,
      keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
      commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
    });
    const old = view("old", {});
    delete (old as Partial<PluginView>).unusableHere;
    const snapshot: PluginsSnapshot = {
      plugins: { tool: view("tool", { unusableHere: [{ root: "/opt/tool", reason: "os" }] }), old },
    };
    const items = marketItems(snapshot);
    expect(items.find((i) => i.id === "tool")?.unusable).toEqual([{ root: "/opt/tool", reason: "os" }]);
    expect(items.find((i) => i.id === "old")?.unusable).toEqual([]);
  });
});
