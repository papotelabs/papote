// Add a source: the address rules, when the root is read and whether a reading is still the
// form's, what Add sends and where a refusal is shown (state/sourceAdd.ts).

import type { PluginSourceProbeResult } from "@bindings/PluginSourceProbeResult";
import { describe, expect, it } from "vitest";
import {
  ADD_KINDS,
  type AddForm,
  type Probe,
  addBlocked,
  addParams,
  addressProblem,
  folderName,
  hasRoot,
  isAddKind,
  nameAfterSuggestion,
  needsProbe,
  placeAddRefusal,
  probeFor,
  probeKeyOf,
  probeParams,
  sameProbeKey,
} from "../src/state/sourceAdd";
import { isOnThisComputer } from "../src/state/sourceRows";

const FP = "9d42 e1b7 0c55 31fa 6e08 1111 2222 e0b8";

function form(over: Partial<AddForm> = {}): AddForm {
  return {
    kind: "company-copy",
    address: "https://plugins.globex.example/papote",
    rootFrom: "fetch",
    rootFile: null,
    name: "Globex plugins",
    badge: "",
    channel: "stable",
    ...over,
  };
}

function probed(over: Partial<PluginSourceProbeResult> = {}): PluginSourceProbeResult {
  return {
    fingerprint: FP,
    rootVersion: 3,
    rootExpires: 1_800_000_000_000,
    fetched: true,
    suggestedName: "plugins.globex.example",
    badge: null,
    problem: null,
    message: null,
    pluginCount: 12,
    ...over,
  };
}

const names = (id: string) => (id === "acme" ? "Acme internal" : id);

describe("sourceAdd kinds and addresses", () => {
  it("offers every kind but the Papote catalogue, company copy first", () => {
    expect(ADD_KINDS[0]).toBe("company-copy");
    expect(ADD_KINDS).not.toContain("papote-catalogue");
    expect(isAddKind("offline-export")).toBe(true);
    expect(isAddKind("papote-catalogue")).toBe(false);
    expect(isAddKind("mirror")).toBe(false);
  });

  it("takes a folder for an offline export and a local folder, a URL otherwise; a local folder has no root", () => {
    expect(isOnThisComputer("offline-export")).toBe(true);
    expect(isOnThisComputer("local-folder")).toBe(true);
    expect(isOnThisComputer("company-copy")).toBe(false);
    expect(hasRoot("local-folder")).toBe(false);
    expect(hasRoot("offline-export")).toBe(true);
  });

  it("refuses an empty address, plain http and a non-https URL; leaves a folder to the server", () => {
    expect(addressProblem("company-copy", "  ")).not.toBeNull();
    expect(addressProblem("company-copy", "http://plugins.example")).toMatch(/http/);
    expect(addressProblem("community-registry", "ftp://x")).not.toBeNull();
    expect(addressProblem("company-copy", "https://")).not.toBeNull();
    expect(addressProblem("company-copy", " HTTPS://plugins.example ")).toBeNull();
    expect(addressProblem("offline-export", "")).not.toBeNull();
    expect(addressProblem("offline-export", "D:\\exports\\plugins")).toBeNull();
  });

  it("names a folder by its last part, either separator", () => {
    expect(folderName("D:\\code\\papote-plugins\\")).toBe("papote-plugins");
    expect(folderName("/home/me/exports/acme")).toBe("acme");
    expect(folderName("  ")).toBe("");
  });
});

describe("sourceAdd reading the root", () => {
  it("reads nothing for a local folder, a bad address or a root file not chosen", () => {
    expect(probeKeyOf(form({ kind: "local-folder", address: "D:\\x" }))).toBeNull();
    expect(probeKeyOf(form({ address: "http://x.example" }))).toBeNull();
    expect(probeKeyOf(form({ rootFrom: "file" }))).toBeNull();
  });

  it("reads for the trimmed address, with the file's text when the root is a file", () => {
    const fetched = probeKeyOf(form({ address: " https://a.example " }));
    expect(fetched).toEqual({ kind: "company-copy", address: "https://a.example", root: null });
    expect(fetched && probeParams(fetched)).toEqual({ kind: "company-copy", address: "https://a.example" });
    const file = probeKeyOf(form({ rootFrom: "file", rootFile: { name: "root.json", text: "{}" } }));
    expect(file && probeParams(file)).toEqual({ kind: "company-copy", address: form().address, root: "{}" });
    // A file picked, then Fetch chosen again: the file is not sent.
    expect(probeKeyOf(form({ rootFrom: "fetch", rootFile: { name: "root.json", text: "{}" } }))?.root).toBeNull();
  });

  it("drops a reading once the kind, address or root changed, and reads again only then", () => {
    const key = probeKeyOf(form());
    expect(key).not.toBeNull();
    if (key === null) return;
    const read: Probe = { status: "read", key, result: probed() };
    expect(probeFor(read, key)).toBe(read);
    expect(needsProbe(read, key)).toBe(false);
    const other = probeKeyOf(form({ address: "https://b.example" }));
    expect(probeFor(read, other)).toEqual({ status: "idle" });
    expect(needsProbe(read, other)).toBe(true);
    expect(sameProbeKey(key, probeKeyOf(form({ kind: "community-registry" })))).toBe(false);
    expect(needsProbe({ status: "reading", key }, key)).toBe(false);
    expect(needsProbe({ status: "idle" }, null)).toBe(false);
  });

  it("fills the name with the suggestion until the person types one", () => {
    expect(nameAfterSuggestion("", false, "plugins.globex.example")).toBe("plugins.globex.example");
    expect(nameAfterSuggestion("old.example", false, "new.example")).toBe("new.example");
    expect(nameAfterSuggestion("Globex", true, "plugins.globex.example")).toBe("Globex");
    expect(nameAfterSuggestion("Globex", false, null)).toBe("Globex");
  });
});

describe("sourceAdd adding", () => {
  it("keeps Add off until the root is read, and while a field is wrong", () => {
    expect(addBlocked(form(), null)).not.toBeNull();
    expect(addBlocked(form(), probed())).toBeNull();
    expect(addBlocked(form({ name: " " }), probed())).not.toBeNull();
    expect(addBlocked(form({ badge: "x".repeat(31) }), probed())).not.toBeNull();
    // A root that grants its badge ignores the field.
    expect(addBlocked(form({ badge: "x".repeat(31) }), probed({ badge: "Papote" }))).toBeNull();
    // A reading with a problem can still be added.
    expect(addBlocked(form(), probed({ problem: "unreachable", message: "timed out", pluginCount: null }))).toBeNull();
    // A local folder needs no reading.
    expect(addBlocked(form({ kind: "local-folder", address: "D:\\code\\mine", name: "mine" }), null)).toBeNull();
  });

  it("sends the fingerprint shown, the channel and the badge typed", () => {
    expect(addParams(form({ badge: " Globex ", channel: "beta" }), probed(), false)).toEqual({
      kind: "company-copy",
      name: "Globex plugins",
      address: "https://plugins.globex.example/papote",
      rootFingerprint: FP,
      channel: "beta",
      badge: "Globex",
    });
  });

  it("sends no badge when empty or granted by the root, the root file's text, and confirmBadge when confirmed", () => {
    const sent = addParams(form({ rootFrom: "file", rootFile: { name: "root.json", text: "{\"signed\":{}}" } }), probed(), true);
    expect(sent.badge).toBeUndefined();
    expect(sent.root).toBe("{\"signed\":{}}");
    expect(sent.confirmBadge).toBe(true);
    expect(addParams(form({ badge: "Globex" }), probed({ badge: "Papote" }), true).badge).toBeUndefined();
  });

  it("adds a local folder with its name and address alone, never a badge (D17)", () => {
    expect(addParams(form({ kind: "local-folder", address: " D:\\code\\mine ", name: " mine ", badge: "Mine" }), null, false)).toEqual({
      kind: "local-folder",
      name: "mine",
      address: "D:\\code\\mine",
    });
  });
});

describe("sourceAdd refusals", () => {
  const sent = addParams(form({ badge: "Globex" }), probed(), false);

  it("opens the confirmation for a badge, and reads the root again when it changed", () => {
    expect(placeAddRefusal({ reason: "badge-needs-confirmation", badge: "Globex" }, sent, names)).toEqual({ at: "confirm", badge: "Globex" });
    expect(placeAddRefusal({ reason: "root-changed", fingerprint: "aaaa" }, sent, names)).toEqual({ at: "root-changed", fingerprint: "aaaa" });
  });

  it("puts a reserved name under the field that holds it", () => {
    expect(placeAddRefusal({ reason: "name-reserved", name: "Globex plugins" }, sent, names).at).toBe("name");
    expect(placeAddRefusal({ reason: "name-reserved", name: "Globex" }, sent, names).at).toBe("badge");
    expect(placeAddRefusal({ reason: "bad-name", message: "too long" }, sent, names)).toEqual({ at: "form", text: "too long" });
    const noBadge = addParams(form(), probed(), false);
    expect(placeAddRefusal({ reason: "bad-name", message: "too long" }, noBadge, names)).toEqual({ at: "name", text: "too long" });
  });

  it("puts an address's refusal and a duplicate under the address, naming the source that has it", () => {
    expect(placeAddRefusal({ reason: "bad-address", message: "no folder" }, sent, names)).toEqual({ at: "address", text: "no folder" });
    expect(placeAddRefusal({ reason: "source-unreachable", message: "timed out" }, sent, names).at).toBe("address");
    const dup = placeAddRefusal({ reason: "duplicate", id: "acme" }, sent, names);
    expect(dup.at).toBe("address");
    expect(dup.at !== "confirm" && dup.at !== "root-changed" ? dup.text : "").toContain("Acme internal");
  });
});
