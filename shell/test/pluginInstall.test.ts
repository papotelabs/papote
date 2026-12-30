// Installing a plugin from a folder or a zip: the install view's address, the wire's
// `plugin.installedChanged`, the refusals read off the wire and said in words, the button's label,
// the cards' origin, and the topics read again when an installed plugin changes.

import type { InstallRefusalData } from "@bindings/InstallRefusalData";
import { describe, expect, it } from "vitest";
import { readInstallProblem, readInstallRefusal, installRefusalOf } from "../src/api/installErrorData";
import { RpcFailure, codes } from "../src/api/rpc";
import { parseIncoming } from "../src/api/incomingWire";
import { Topics } from "../src/api/topics";
import {
  installActionLabel,
  installedText,
  installPickRule,
  isZipPath,
  permissionKey,
  permissionKeys,
  problemText,
  refusalText,
  shadowText,
  sizeWords,
  undoable,
  type RefusalContext,
} from "../src/state/installStrings";
import { sourceLine } from "../src/state/marketplace";
import { installHref, parseRoute, settingsRouteHref, storeHref } from "../src/state/routes";
import { FakeTransport, settle } from "./fakes";

const ctx = (picked: RefusalContext["picked"] = "zip"): RefusalContext => ({
  picked,
  nameOf: (id) => (id === "focus" ? "Focus timer" : id),
  workspaceName: (slug) => ({ dev: "Dev", mkt: "Marketing" })[slug] ?? slug,
});

describe("the install view's address", () => {
  const market = { name: "settings", category: "plugins", page: "marketplace" };

  it("is one segment more than a store page, so no plugin's store page can be it", () => {
    expect(parseRoute("/settings/plugins/marketplace/install/file")).toEqual({ ...market, plugin: null, install: true });
    // A plugin with the id `install` keeps its store page.
    expect(parseRoute("/settings/plugins/marketplace/install")).toEqual({ ...market, plugin: "install" });
    expect(parseRoute(storeHref("install"))).toEqual({ ...market, plugin: "install" });
    expect(parseRoute("/settings/plugins/marketplace/install/other").name).toBe("not-found");
    expect(parseRoute("/settings/plugins/install/file").name).toBe("not-found");
    // The earlier address leads to it.
    expect(parseRoute("/settings/marketplace/install/file")).toEqual({ name: "redirect", to: "/settings/plugins/marketplace/install/file", keep: true });
    expect(parseRoute("/settings/marketplace/install/other").name).toBe("not-found");
  });

  it("names no plan, carries the workspace, and stays put when the workspace switches", () => {
    expect(installHref("dev")).toBe("/settings/plugins/marketplace/install/file?ws=dev");
    expect(installHref()).toBe("/settings/plugins/marketplace/install/file");
    expect(settingsRouteHref({ category: "plugins", page: "marketplace", plugin: null, install: true }, "workspace/folder", "mkt")).toBe("/settings/plugins/marketplace/install/file?ws=mkt");
  });
});

describe("plugin.installedChanged on the wire", () => {
  const frame = (params: unknown) => JSON.stringify({ jsonrpc: "2.0", method: "plugin.installedChanged", params });

  it("reads each change, with the version or null once uninstalled", () => {
    expect(parseIncoming(frame({ plugin: "focus", change: "installed", version: "1.2.0" }))).toEqual({
      kind: "plugin-installed-changed",
      changed: { plugin: "focus", change: "installed", version: "1.2.0" },
    });
    expect(parseIncoming(frame({ plugin: "focus", change: "uninstalled", version: null }))).toEqual({
      kind: "plugin-installed-changed",
      changed: { plugin: "focus", change: "uninstalled", version: null },
    });
  });

  it("drops what is not one", () => {
    expect(parseIncoming(frame({ plugin: "", change: "installed", version: "1" }))).toBeNull();
    expect(parseIncoming(frame({ plugin: "focus", change: "exploded", version: "1" }))).toBeNull();
    expect(parseIncoming(frame("focus"))).toBeNull();
  });
});

describe("install refusals off the wire", () => {
  it("reads each package reason in full, and nothing partial", () => {
    expect(readInstallRefusal({ reason: "no-manifest" })).toEqual({ reason: "no-manifest" });
    expect(readInstallRefusal({ reason: "unsafe-entry", entry: "../x", kind: "outside" })).toEqual({ reason: "unsafe-entry", entry: "../x", kind: "outside" });
    expect(readInstallRefusal({ reason: "unsafe-entry", entry: "../x", kind: "teleport" })).toBeNull();
    expect(readInstallRefusal({ reason: "too-large", limit: 536870912 })).toEqual({ reason: "too-large", limit: 536870912 });
    expect(readInstallRefusal({ reason: "too-large", limit: "big" })).toBeNull();
    expect(readInstallRefusal({ reason: "not-built", mode: "develop" })).toEqual({ reason: "not-built", mode: "develop" });
    expect(readInstallRefusal({ reason: "bad-zip" })).toBeNull();
    expect(readInstallRefusal({ reason: "who-knows" })).toBeNull();
    expect(readInstallRefusal("no-manifest")).toBeNull();
  });

  it("reads the rule reasons, with their problems and workspaces", () => {
    expect(readInstallRefusal({ reason: "in-use", plugin: "focus", workspaces: ["dev", 3, "mkt"] })).toEqual({ reason: "in-use", plugin: "focus", workspaces: ["dev", "mkt"] });
    const problems = [{ kind: "incompatible", papote: "0.1.0", range: ">=0.2" }, { kind: "nonsense" }];
    expect(readInstallRefusal({ reason: "problems", plugin: "focus", problems })).toEqual({
      reason: "problems",
      plugin: "focus",
      problems: [{ kind: "incompatible", papote: "0.1.0", range: ">=0.2" }],
    });
    expect(readInstallProblem({ kind: "requirement", requires: { id: "calendar" }, range: ">=2", cause: { kind: "missing" } })).toEqual({
      kind: "requirement",
      requires: { id: "calendar" },
      range: ">=2",
      cause: { kind: "missing" },
    });
  });

  it("is only a -32002's", () => {
    const data = { reason: "plan-expired" };
    expect(installRefusalOf(new RpcFailure({ code: codes.conflict, message: "x", data }))).toEqual(data);
    expect(installRefusalOf(new RpcFailure({ code: codes.internal, message: "x", data }))).toBeNull();
    expect(installRefusalOf(new Error("x"))).toBeNull();
  });
});

describe("refusals in words", () => {
  it("says a zip or a folder holds no plugin", () => {
    expect(refusalText({ reason: "no-manifest" }, ctx("zip"))).toBe("This zip holds no plugin: plugin.json was not found.");
    expect(refusalText({ reason: "no-manifest" }, ctx("folder"))).toBe("This folder holds no plugin: plugin.json was not found at its root.");
  });

  it("gives every reason a sentence", () => {
    const all = [
      { reason: "bad-zip", message: "invalid central directory" },
      { reason: "not-a-package", path: "C:\\x.txt" },
      { reason: "not-found", path: "C:\\gone.zip" },
      { reason: "unsafe-entry", entry: "a/../../b", kind: "outside" },
      { reason: "too-large", limit: 536870912 },
      { reason: "too-many-entries", limit: 20000 },
      { reason: "manifest", message: "id: must be lowercase" },
      { reason: "unreadable", message: "access denied" },
      { reason: "not-built", mode: "develop" },
      { reason: "plan-expired" },
      { reason: "problems", plugin: "focus", problems: [] },
      { reason: "changed", plugin: "focus" },
      { reason: "not-installed", plugin: "focus" },
      { reason: "no-previous", plugin: "focus" },
      { reason: "undo-breaks", plugin: "focus", version: "1.0.3", problems: [] },
      { reason: "in-use", plugin: "focus", workspaces: ["dev", "mkt"] },
    ] satisfies InstallRefusalData[];
    for (const r of all) {
      const text = refusalText(r, ctx());
      expect(text.length).toBeGreaterThan(10);
      expect(text).not.toContain("undefined");
    }
    expect(refusalText({ reason: "in-use", plugin: "focus", workspaces: ["dev", "mkt"] }, ctx())).toBe(
      "Focus timer is still added to Dev and Marketing. Remove it there first.",
    );
    const src = { ...ctx(), sourceName: (id: string) => (id === "official" ? "Official" : id) };
    expect(refusalText({ reason: "source-off", source: "official" }, src)).toContain("Official is turned off");
    expect(refusalText({ reason: "source-not-configured", source: "x" }, src)).toContain("not set up");
    expect(refusalText({ reason: "source-unreachable", source: "official", message: "timeout" }, src)).toBe("The source Official could not be reached: timeout");
    expect(refusalText({ reason: "source-expired", source: "official", message: "old" }, src)).toContain("has expired: old");
    expect(refusalText({ reason: "source-untrusted", source: "official", message: "bad key" }, src)).toContain("could not be verified");
    expect(refusalText({ reason: "not-offered", source: "official", plugin: "focus", version: "1.2.0" }, src)).toBe("Official does not offer focus 1.2.0.");
    expect(refusalText({ reason: "not-offered", source: "official", plugin: "focus", version: null }, src)).toBe("Official does not offer focus.");
    expect(refusalText({ reason: "yanked", source: "official", plugin: "focus", version: "1.0.0" }, src)).toContain("was withdrawn by Official");
    expect(refusalText({ reason: "package-mismatch", expected: "focus 1.0.0", found: "focus 1.0.1" }, src)).toContain("expected focus 1.0.0, but it holds focus 1.0.1");
    expect(refusalText({ reason: "too-large", limit: 536870912 }, ctx())).toMatch(/^This plugin is too large: over 512\sMB once unpacked\.$/);
    expect(refusalText({ reason: "unsafe-entry", entry: "x", kind: "link" }, ctx())).toBe("This zip was refused: its entry “x” is a link.");
    expect(refusalText({ reason: "unsafe-entry", entry: "x", kind: "link" }, ctx("folder"))).toBe("This folder was refused: its entry “x” is a link.");
  });

  it("says each blocking problem", () => {
    expect(problemText({ kind: "incompatible", papote: "0.1.0", range: ">=0.2" })).toBe("It needs Papote >=0.2; this is Papote 0.1.0.");
    expect(problemText({ kind: "requirement", requires: { id: "calendar", name: "Calendar" }, range: ">=2", cause: { kind: "wrong-version", found: "1.4.0", wanted: ">=2" } }))
      .toBe("It requires Calendar >=2; this Papote has 1.4.0.");
    expect(problemText({ kind: "breaks-dependent", plugin: { id: "agenda" }, range: "^1.0" })).toBe("agenda requires it at ^1.0, which this version does not meet.");
  });

  it("sizes a cap", () => {
    // As every size is written: 1 KB = 1024 bytes, never KiB.
    expect(sizeWords(536870912)).toMatch(/^512\sMB$/);
    expect(sizeWords(2048)).toMatch(/^2\sKB$/);
  });
});

describe("a local folder that already holds the plugin's id", () => {
  const folder = String.raw`C:\p\dash`;
  const said = String.raw`The local folder C:\p\dash already provides it. Turn off or remove that local folder source, then try again.`;
  const localCopy = { kind: "local-copy", plugin: { id: "focus", name: "Focus timer" }, folder } as const;

  it("is read off the wire, with no range, and refused when malformed", () => {
    expect(readInstallProblem({ kind: "local-copy", plugin: { id: "focus", name: "Focus timer" }, folder })).toEqual(localCopy);
    expect(readInstallProblem({ kind: "local-copy", plugin: { id: "focus" }, folder: 3 })).toBeNull();
    expect(readInstallProblem({ kind: "local-copy", folder })).toBeNull();
    expect(readInstallProblem({ kind: "local-copy", plugin: "focus", folder })).toBeNull();
    expect(readInstallRefusal({ reason: "problems", plugin: "focus", problems: [localCopy] })).toEqual({ reason: "problems", plugin: "focus", problems: [localCopy] });
  });

  it("says which folder holds it and what to do, alone and after a refusal's lead", () => {
    expect(problemText(localCopy)).toBe(said);
    expect(refusalText({ reason: "problems", plugin: "focus", problems: [localCopy] }, ctx())).toBe(`Focus timer cannot be installed: ${said}`);
  });

  it("is not said to break other plugins when an Undo is refused for it", () => {
    expect(refusalText({ reason: "undo-breaks", plugin: "focus", version: "1.0.3", problems: [localCopy] }, ctx())).toBe(`Focus timer cannot go back to 1.0.3: ${said}`);
    const breaks = { kind: "breaks-dependent", plugin: { id: "agenda" }, range: "^1.0" } as const;
    expect(refusalText({ reason: "undo-breaks", plugin: "focus", version: "1.0.3", problems: [localCopy, breaks] }, ctx())).toBe(
      `Going back to Focus timer 1.0.3 would break other plugins: agenda requires it at ^1.0, which this version does not meet. ${said}`,
    );
  });
});

describe("the install button and the toast", () => {
  it("names what installing would do", () => {
    expect(installActionLabel("new", "1.2.0")).toBe("Install");
    expect(installActionLabel("update", "1.2.0")).toBe("Update to 1.2.0");
    expect(installActionLabel("reinstall", "1.2.0")).toBe("Reinstall");
    expect(installActionLabel("downgrade", "1.0.0")).toBe("Downgrade to 1.0.0");
  });

  it("offers Undo only when a version was replaced", () => {
    expect(undoable("new")).toBe(false);
    expect(undoable(null)).toBe(false);
    for (const k of ["update", "reinstall", "downgrade"] as const) expect(undoable(k)).toBe(true);
    expect(installedText("Focus timer", "1.2.0", "update", "1.0.3")).toBe("Focus timer was updated to 1.2.0. 1.0.3 is kept until the next update.");
    expect(installedText("Focus timer", "1.0.3", null, null)).toBe("Focus timer is back to 1.0.3.");
  });

  it("marks the permission values new in this version", () => {
    const keys = permissionKeys([{ key: "network", values: ["https://api.example.com"] }]);
    expect(keys.has(permissionKey("network", "https://api.example.com"))).toBe(true);
    expect(keys.has(permissionKey("embed", "https://api.example.com"))).toBe(false);
  });
});

describe("picking", () => {
  it("takes a folder or a .zip, nothing else", () => {
    expect(isZipPath("C:\\Downloads\\focus-1.2.0.ZIP")).toBe(true);
    expect(isZipPath("/tmp/focus.zip.txt")).toBe(false);
    expect(installPickRule("C:\\code\\focus", "folder")).toBeNull();
    expect(installPickRule("C:\\focus.zip", "file")).toBeNull();
    expect(installPickRule("C:\\focus.tar.gz", "file")).toBe("Choose a plugin folder or a .zip file.");
  });
});

describe("the cards' origin", () => {
  it("says the file an installed plugin came from, and the local copy that hides one", () => {
    expect(sourceLine(undefined)).toBe("Local folder");
    expect(sourceLine({ kind: "local", shadows: null })).toBe("Local folder");
    expect(sourceLine({ kind: "installed", origin: { kind: "file", path: "C:\\Users\\ben\\Downloads\\focus-1.2.0.zip" }, installedAt: 1, previous: null })).toBe("from focus-1.2.0.zip");
    expect(sourceLine({ kind: "installed", origin: { kind: "file", path: "/home/ben/code/focus/" }, installedAt: 1, previous: null })).toBe("from focus");
    expect(shadowText("1.2.0")).toBe("A local copy is running instead of the installed 1.2.0.");
  });
});

describe("Topics.refresh", () => {
  it("subscribes again to the topics that match, keeping what they show until the new snapshot", async () => {
    const transport = new FakeTransport();
    const topics = new Topics(transport, (fn) => { fn(); });
    const plugins = topics.acquire<{ n: number }>("workspace/dev/plugins");
    const other = topics.acquire<{ n: number }>("workspace/dev");
    transport.of("sub")[0]?.resolve({ topic: "workspace/dev/plugins", seq: 1, snapshot: { n: 1 } });
    transport.of("sub")[1]?.resolve({ topic: "workspace/dev", seq: 1, snapshot: { n: 1 } });
    await settle();

    topics.refresh((t) => /^workspace\/[^/]+\/plugins$/.test(t));
    expect(transport.of("sub")).toHaveLength(3);
    expect(plugins.state.data?.n).toBe(1); // still shown meanwhile
    transport.of("sub")[2]?.resolve({ topic: "workspace/dev/plugins", seq: 5, snapshot: { n: 2 } });
    await settle();
    expect(plugins.state.data?.n).toBe(2);
    expect(other.state.data?.n).toBe(1);
  });
});

describe("a plugin set to null in the snapshot", () => {
  it("is gone from the lists, as after an uninstall (the patches have no delete)", async () => {
    const { pluginViews, pluginList } = await import("../src/plugins/slots");
    const snapshot = { plugins: { a: { id: "a" }, gone: null } } as unknown as Parameters<typeof pluginViews>[0];
    expect(pluginViews(snapshot).map((p) => p.id)).toEqual(["a"]);
    expect(pluginList(snapshot).map((p) => p.id)).toEqual(["a"]);
  });
});
