// The manifest's Dashboard panel, the view the build makes for it, and the versions kept in step
// (plugin.json, package.json, the backend's Cargo.toml).

import { describe, expect, it } from "vitest";
import manifest from "../plugin.json" with { type: "json" };
import pkg from "../package.json" with { type: "json" };
import cargo from "../backend/Cargo.toml?raw";

describe("plugin.json", () => {
  it("lends the Dashboard its Diagnostics panel, read-only, two columns wide and fitted", () => {
    expect(manifest.contribute["dashboard.panel"]).toEqual([
      {
        id: "diagnostics",
        title: "Rust diagnostics",
        icon: "circle-alert",
        description: "rust-analyzer's state, its error and warning counts, and its first problems, each opening in Files.",
        view: "dist/panels/diagnostics.js",
        width: 2,
        height: "fit",
      },
    ]);
  });

  it("asks for no permission for it", () => {
    expect(manifest.permissions).toEqual([
      "files.read:${workspace}",
      "program:rust-analyzer",
      "program:cargo",
      { item: "program:node", optional: true },
      { item: "program:ping", optional: true },
      "network:https://index.crates.io",
      "network:https://static.crates.io",
    ]);
  });

  it("builds the panel's view where the manifest names it", () => {
    expect(pkg.scripts["build:views"]).toContain("views/diagnostics.ts");
    expect(pkg.scripts["build:views"]).toContain("--outfile=dist/panels/diagnostics.js");
  });

  it("keeps the package and the backend at the manifest's version", () => {
    expect(pkg.version).toBe(manifest.version);
    expect(cargo).toMatch(new RegExp(`^version = "${manifest.version.replaceAll(".", "\\.")}"\\r?$`, "m"));
  });
});
