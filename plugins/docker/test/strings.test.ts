// The Docker tab's words (views/strings.ts): plurals by the locale's rules, placeholders filled, a
// language without its own words reading English, and the tab following the shell's locale.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";

describe("the catalogue", () => {
  const w = strings("en");

  it("picks the plural form of a count and fills its placeholders", () => {
    expect(w.plural("scan.passes", 1)).toBe("1 pass");
    expect(w.plural("scan.passes", 3)).toBe("3 passes");
    expect(w.plural("service.shared", 1)).toBe("shared · 1 caller");
    expect(w.plural("service.shared", 6)).toBe("shared · 6 callers");
    expect(w.t("scan.badge", { state: "done", passes: w.plural("scan.passes", 2) })).toBe("scan done · 2 passes");
    expect(w.t("read.failed", { what: w.t("read.files"), reason: "no" })).toBe("Could not read the Docker files: no");
  });

  it("reads English for a language it has no words for, and for a locale Intl does not know", () => {
    expect(strings("fr-FR").t("retry")).toBe("Retry");
    expect(strings("not a locale!").locale).toBe("en");
    expect(strings("de").plural("containers.startStopped", 2)).toBe("Start the 2 stopped");
  });

  it("formats numbers in the locale's digits", () => {
    expect(strings("en").plural("containers.stopRunning", 1234)).toBe("Stop the 1,234 running");
  });
});

describe("the tab", () => {
  let shell: FakeShell;

  beforeEach(() => {
    vi.useRealTimers();
  });

  it("draws in English with the locale's numbers, and again when the shell's environment changes", async () => {
    const running = Array.from({ length: 1000 }, (_, i) => ({ id: `c${i}`, name: `web-${i}`, image: "web", state: "running", status: "Up", ports: "", composeProject: "shop", service: "web", health: null, inProject: true }));
    shell = new FakeShell({
      settings: () => ({ refreshSeconds: 300, scanSeconds: 20, sharedCallers: 6, logLines: 200 }),
      files: () => ({ dockerfiles: [], composeFiles: [], problems: [] }),
      containers: () => ({ state: "available", containers: running }),
      upRuns: () => [],
      actions: () => [],
      scanState: () => [],
    });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init();
    await shell.settle();
    expect(shell.all("ui-tab").map((t) => t.props.label)).toEqual(["Files", "Containers", "Connections"]);
    const labels = () => (shell.one("ui-page-toolbar", { label: "Containers" }).props.items as { label: string }[]).map((i) => i.label);
    expect(labels()).toEqual(["Stop the 1,000 running"]);
    // A repeated `init` is the environment's change: the numbers follow the locale, the words stay English.
    shell.post({ t: "init", api: 1, slot: "shell.tab", context: { tab: "docker", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "de", size: "wide" });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(labels()).toEqual(["Stop the 1.000 running"]);
  });
});
