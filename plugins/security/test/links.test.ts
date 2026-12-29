// A finding's `link` comes from a scanner's output: only an https URL is drawn as a link.

import { beforeAll, describe, expect, it } from "vitest";
import type { Finding } from "../views/model.ts";
import type { Ui } from "../views/parts.ts";
import { FakeShell } from "./fakeShell.ts";

type Parts = typeof import("../views/parts.ts");
let parts: Parts;

// The view toolkit only runs in a worker: the stand-in shell makes `globalThis` one before parts.ts loads.
beforeAll(async () => {
  new FakeShell().install();
  parts = await import("../views/parts.ts");
});

const ui = { w: { t: (key: string) => key } } as unknown as Ui;
const finding = (link: string): Finding => ({ id: "1", kind: "secret", path: "/outside/the/repo", what: "x", foundBy: ["a"], link });

describe("isHttpsLink", () => {
  it("accepts https only", () => {
    expect(parts.isHttpsLink("https://example.test/advisory")).toBe(true);
    for (const bad of ["http://example.test/", "javascript:alert(1)", "file:///etc/passwd", "data:text/html,x", "//example.test", "not a url", ""]) {
      expect(parts.isHttpsLink(bad), bad).toBe(false);
    }
  });
});

describe("a finding's link", () => {
  it("is a ui-link when https", () => {
    expect(JSON.stringify(parts.findingActions(ui, finding("https://example.test/a")))).toContain("ui-link");
  });
  it("is plain text otherwise", () => {
    const actions = JSON.stringify(parts.findingActions(ui, finding("javascript:alert(1)")));
    expect(actions).not.toContain("ui-link");
    expect(actions).toContain("javascript:alert(1)");
  });
});
