// The manifest, checked for what this plugin promises: the grant (the run capability for the
// person's tab, one folder of files), the tab acting for the person, and the settings the spec
// lists with the core's defaults (crates/papote-plugin-host/src/requests_run_start.rs reads
// maxRuns, logRingMiB and agentsMayStart).

import { describe, expect, it } from "vitest";
import manifest from "../plugin.json" with { type: "json" };
import pkg from "../package.json" with { type: "json" };

type Setting = { type: string; default?: unknown; minimum?: number; maximum?: number };
const settings = manifest.settings as Record<string, Setting>;

describe("plugin.json", () => {
  it("asks for the run grant and the scripts' folder, nothing else", () => {
    expect(manifest.id).toBe("runner");
    expect(manifest.permissions).toEqual(["capability:run", "capability:run.person", "files.write:${workspace}/.papote/runner"]);
    expect(manifest.backend).toEqual({ kind: "wasm", component: "dist/backend/runner.wasm", keepAlive: true });
  });

  it("keeps the backend running past the idle stop, so every run's log is stored as it comes", () => {
    expect(manifest.backend.keepAlive).toBe(true);
  });

  it("lists the agents' ten tools, allow_script large so the approval level judges each call", () => {
    expect(Object.keys(manifest.tools)).toEqual(["list_scripts", "save_script", "delete_script", "ask_allow", "allow_script", "start", "stop", "restart", "list_runs", "read_run"]);
    const sizes = manifest.tools as Record<string, { size?: string }>;
    expect(Object.keys(sizes).filter((t) => sizes[t]?.size === "large")).toEqual(["delete_script", "allow_script"]);
  });

  it("draws the allow card from its own view", () => {
    expect(manifest.contribute["conversation.card"]).toEqual([{ kind: "allow", view: "dist/views/allowCard.js" }]);
  });

  it("marks the tab and the Quick start panel as acting for the person, and lends a read-only Runs panel", () => {
    expect(manifest.contribute["shell.tab"]).toEqual([{ id: "runner", title: "Runner", icon: "play", view: "dist/views/tab.js", actsForPerson: true }]);
    const [runs, quick, ...others] = manifest.contribute["dashboard.panel"];
    expect(others).toEqual([]);
    expect(runs).toMatchObject({ id: "runs", title: "Runs", view: "dist/panels/runs.js", width: 2, height: 3 });
    expect(runs).not.toHaveProperty("actsForPerson");
    expect(quick).toMatchObject({ id: "quickstart", title: "Quick start", view: "dist/panels/quickstart.js", actsForPerson: true, width: 1, height: "fit" });
    // Honoured only under the family's person grant, which the tab already relies on.
    expect(manifest.permissions).toContain("capability:run.person");
    expect(Object.keys(manifest.contribute).sort()).toEqual(["conversation.card", "dashboard.panel", "qa.scripts", "shell.tab"]);
  });

  it("lends QA the scripts' names through its slot, from a handler and no view", () => {
    expect(manifest.contribute["qa.scripts"]).toEqual([{ handler: "scriptNames" }]);
  });

  it("builds every view the manifest names", () => {
    const views = Object.values(manifest.contribute).flat().flatMap((c) => ("view" in c ? [c.view] : []));
    for (const view of views) expect(pkg.scripts["build:views"]).toContain(view === "dist/views/tab.js" ? "views/tab.ts" : `--outfile=${view}`);
  });

  it("has the spec's settings, defaults and ranges", () => {
    const shape = Object.fromEntries(Object.entries(settings).map(([k, s]) => [k, [s.type, s.default, s.minimum, s.maximum]]));
    expect(shape).toEqual({
      maxRuns: ["integer", 8, 1, 32],
      historyRuns: ["integer", 50, 10, 500],
      logKeepDays: ["integer", 14, 1, 365],
      logKeepMiB: ["integer", 256, 16, 4096],
      logRingMiB: ["integer", 8, 1, 64],
      agentsMayStart: ["boolean", true, undefined, undefined],
    });
  });

  it("titles the log settings in plain words, the store text naming them so and no tool", () => {
    const titled = settings as Record<string, Setting & { title: string; unit: string }>;
    expect([titled.logKeepDays?.title, titled.logKeepDays?.unit]).toEqual(["Days logs are kept", "days"]);
    expect([titled.logKeepMiB?.title, titled.logKeepMiB?.unit]).toEqual(["Space for logs", "MiB"]);
    expect(manifest.about).toContain("*Days logs are kept* and *Space for logs*");
    expect(manifest.about).not.toMatch(/Log keep|allow_script|ask_allow|save_script/);
    expect(manifest.about).toContain("An agent may also allow a script itself, when your approval level lets it");
  });

  it("keeps the package at the manifest's version, and the release notes on it", () => {
    expect(pkg.version).toBe(manifest.version);
    expect(manifest.releaseNotes.startsWith(`${manifest.version}:`)).toBe(true);
    expect(manifest.releaseNotes.length).toBeLessThanOrEqual(5000);
    expect(manifest.about).not.toContain("It only shows");
  });
});
