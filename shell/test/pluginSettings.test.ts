import type { SettingSchema } from "@bindings/SettingSchema";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { browseErrorOf, fsErrorDataOf } from "../src/state/fs";
import {
  FORM_CHECKS,
  draftOf,
  fieldKindOf,
  globEntryOf,
  optionsOf,
  parseDraft,
  pathValueOf,
  sameValue,
  withEntry,
} from "../src/state/pluginSettings";
import { parseRoute, pluginSettingsHref, redirectTarget, settingsRouteHref } from "../src/state/routes";

const s = (schema: SettingSchema) => schema;
const EXCLUDE = s({ type: "array", items: { type: "string" }, format: "glob", title: "Excluded files" });

describe("how a setting is drawn", () => {
  it("follows the manifest's table", () => {
    expect(fieldKindOf(s({ type: "boolean" }))).toBe("switch");
    expect(fieldKindOf(s({ type: "integer", unit: "MB" }))).toBe("number");
    expect(fieldKindOf(s({ type: "string" }))).toBe("text");
    expect(fieldKindOf(s({ type: "string", enum: ["a", "b"] }))).toBe("select");
    expect(fieldKindOf(s({ type: "string", format: "path", pathMode: "folder" }))).toBe("path");
    expect(fieldKindOf(EXCLUDE)).toBe("glob-list");
    expect(fieldKindOf(s({ type: "array", items: { type: "string" }, format: "path" }))).toBe("path-list");
    expect(fieldKindOf(s({ type: "array", items: { type: "string" } }))).toBe("text-list");
    expect(fieldKindOf(s({ type: "array", items: { type: "integer" } }))).toBe("unsupported");
    expect(fieldKindOf(s({ type: "secret" }))).toBe("secret");
  });

  it("labels a select's choices, their values as JSON", () => {
    expect(optionsOf(s({ type: "integer", oneOf: [{ const: 1, title: "One" }] }))).toEqual([{ value: "1", label: "One" }]);
    expect(optionsOf(s({ type: "string", enum: ["merge"] }))).toEqual([{ value: '"merge"', label: "merge" }]);
  });
});

describe("drafts", () => {
  it("show a value and read it back", () => {
    expect(draftOf("number", 10)).toBe("10");
    expect(parseDraft("number", s({ type: "integer" }), "12")).toEqual({ ok: true, value: 12 });
    expect(draftOf("glob-list", ["target/", 3])).toEqual(["target/"]);
    expect(parseDraft("glob-list", EXCLUDE, [" target/ ", ""])).toEqual({ ok: true, value: ["target/"] });
    expect(parseDraft("select", s({ type: "string", enum: ["a"] }), '"a"')).toEqual({ ok: true, value: "a" });
    expect(draftOf("switch", "yes")).toBe(false);
  });

  it("catch only what the form can tell; the rest is the core's", () => {
    expect(parseDraft("number", s({ type: "integer" }), "1.5")).toEqual({ ok: false, error: FORM_CHECKS.integer });
    expect(parseDraft("number", s({ type: "number" }), "ten")).toEqual({ ok: false, error: FORM_CHECKS.number });
    expect(parseDraft("number", s({ type: "number" }), "")).toEqual({ ok: false, error: FORM_CHECKS.number });
    // Out of range is the core's refusal, shown on the field after Save.
    expect(parseDraft("number", s({ type: "integer", maximum: 5 }), "50")).toEqual({ ok: true, value: 50 });
  });

  it("compare values whatever their keys' order", () => {
    expect(sameValue({ a: 1, b: [1, 2] }, { b: [1, 2], a: 1 })).toBe(true);
    expect(sameValue(["a"], ["a", "b"])).toBe(false);
    expect(sameValue(undefined, null)).toBe(true);
  });
});

describe("a pick added to a glob list", () => {
  it("is relative to the workspace folder, a folder ending in /", () => {
    expect(globEntryOf("C:\\work\\papote", "C:\\work\\papote\\target", "folder")).toBe("target/");
    expect(globEntryOf("C:\\work\\papote", "C:\\work\\papote\\crates\\core\\Cargo.lock", "file")).toBe("crates/core/Cargo.lock");
    expect(globEntryOf("/srv/app", "/srv/app/node_modules", "folder")).toBe("node_modules/");
  });

  it("is refused outside the folder, or for the folder itself", () => {
    expect(globEntryOf("C:\\work\\papote", "C:\\work\\other\\x", "file")).toBeNull();
    expect(globEntryOf("C:\\work\\papote", "C:\\work\\papote", "folder")).toBeNull();
    expect(pathValueOf("/srv/app", "/etc")).toBeNull();
    expect(pathValueOf("/srv/app", "/srv/app/.cache")).toBe(".cache");
  });

  it("is added once: a duplicate marks the row that has it", () => {
    expect(withEntry(["a/", "b/"], "target/")).toEqual({ list: ["a/", "b/", "target/"], at: 2, added: true });
    expect(withEntry(["a/", "target/"], "target/")).toEqual({ list: ["a/", "target/"], at: 1, added: false });
  });
});

describe("the file system's refusal", () => {
  it("reads -32007's data, and nothing else as one", () => {
    expect(fsErrorDataOf({ reason: "outside-grant" })).toEqual({ reason: "outside-grant" });
    expect(fsErrorDataOf({ reason: "unreadable", message: "I/O error" })).toEqual({ reason: "unreadable", message: "I/O error" });
    expect(fsErrorDataOf({ reason: "everything" })).toBeNull();
    expect(fsErrorDataOf("denied")).toBeNull();
    const refused = browseErrorOf(new RpcFailure({ code: codes.fsRefused, message: "refused", data: { reason: "denied" } }));
    expect(refused.reason).toBe("denied");
    const other = browseErrorOf(new RpcFailure({ code: codes.invalidParams, message: "path must be absolute" }));
    expect(other.reason).toBeNull();
    expect(other.message).toBe("path must be absolute");
  });
});

describe("the plugin settings address", () => {
  const page = (plugin: string) => ({ name: "settings", category: "plugins", page: null, plugin });

  it("reads and writes /settings/plugins/plugin/<id>?ws=<ws>", () => {
    expect(parseRoute("/settings/plugins/plugin/files")).toEqual(page("files"));
    expect(parseRoute("/settings/plugins/plugin/folder%3Abroken")).toEqual(page("folder:broken"));
    expect(parseRoute("/settings/plugins/plugin/..")).toEqual({ name: "not-found", path: "/settings/plugins/plugin/.." });
    expect(parseRoute("/settings/plugins/plugin/files/more").name).toBe("not-found");
    expect(pluginSettingsHref("files", "dev")).toBe("/settings/plugins/plugin/files?ws=dev");
    expect(pluginSettingsHref("a b")).toBe("/settings/plugins/plugin/a%20b");
    expect(settingsRouteHref({ category: "plugins", page: null, plugin: "files" }, "workspace/folder", "ops")).toBe("/settings/plugins/plugin/files?ws=ops");
  });

  it("gives a plugin of any id a page, `marketplace` and `plugin` too, and keeps the Marketplace", () => {
    expect(parseRoute(pluginSettingsHref("marketplace", "dev").split("?")[0] ?? "")).toEqual(page("marketplace"));
    expect(parseRoute(pluginSettingsHref("plugin").split("?")[0] ?? "")).toEqual(page("plugin"));
    expect(parseRoute(pluginSettingsHref("install").split("?")[0] ?? "")).toEqual(page("install"));
    expect(parseRoute("/settings/plugins/marketplace")).toEqual({ name: "settings", category: "plugins", page: "marketplace", plugin: null });
  });

  it("leads the earlier /settings/plugins/<id> to the new address, its query and fragment kept", () => {
    const old = parseRoute("/settings/plugins/files");
    expect(old).toEqual({ name: "redirect", to: "/settings/plugins/plugin/files", keep: true });
    expect(old.name === "redirect" ? redirectTarget(old, "?ws=dev", "#setting-max") : null).toBe("/settings/plugins/plugin/files?ws=dev#setting-max");
    expect(parseRoute("/settings/plugins/folder%3Ax")).toEqual({ name: "redirect", to: "/settings/plugins/plugin/folder%3Ax", keep: true });
    // `/settings/plugins/plugin` alone was the page of a plugin named `plugin`.
    expect(parseRoute("/settings/plugins/plugin")).toEqual({ name: "redirect", to: "/settings/plugins/plugin/plugin", keep: true });
    expect(parseRoute("/settings/plugins/..")).toEqual({ name: "not-found", path: "/settings/plugins/.." });
  });
});
