// The manifest, checked for what the Dashboard reads of the panel: its title is the provider's
// name, as the seven other provider plugins' panels carry theirs, and its id stays `status`, which
// the panels already placed on a dashboard are saved with.

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

interface Manifest {
  name: string;
  about: string;
  contribute: Record<string, { id: string; title?: string; view?: string }[]>;
}

const manifest = JSON.parse(readFileSync(new URL("../plugin.json", import.meta.url), "utf8")) as Manifest;

describe("plugin.json", () => {
  it("titles the Dashboard panel as the provider, under the id placed panels are saved with", () => {
    expect(manifest.contribute["dashboard.panel"]).toEqual([
      expect.objectContaining({ id: "status", title: "Claude", view: "dist/views/panel.js" }),
    ]);
    expect(manifest.contribute["dashboard.panel"]?.[0]?.title).toBe(manifest.name);
  });

  it("hides the tab until Show the tab is on, as the Anthropic API plugin does", () => {
    const raw = manifest as unknown as { settings: Record<string, { type?: string; default?: unknown }>; contribute: Record<string, { when?: unknown }[]> };
    expect(raw.settings.showTab).toMatchObject({ type: "boolean", default: false });
    expect(raw.contribute["shell.tab"]?.[0]?.when).toEqual({ setting: { showTab: true } });
    expect(manifest.about).toContain("Settings › Agents & models › Providers");
  });

  it("names the panel by its title on the store page", () => {
    expect(manifest.about).toContain("a **Claude** panel");
    expect(manifest.about).not.toContain("**Status** panel");
  });
});
