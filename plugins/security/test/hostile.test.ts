// The Security tab given answers that are not what the backend sends: findings of any shape, kinds
// that are properties of every object, paths that leave the repository, and a huge list.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";

type Obj = Record<string, unknown>;

let answer: unknown;
let shell: FakeShell;

async function start(): Promise<void> {
  shell = new FakeShell({ findings: () => answer });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

const finding = (more: Obj): Obj => ({ id: "aaaaaaaaaaaaaaaa", kind: "token", path: "a.rs", what: "a token", foundBy: ["builtin"], ...more });
const hrefs = (): unknown[] => shell.all("ui-link").map((n) => n.props.href);

beforeEach(() => {
  answer = null;
});

describe("the Security tab given hostile answers", () => {
  it("draws what it can of an answer that is not the shape it expects", async () => {
    for (const bad of [null, 5, "x", [], {}, { findings: 5, scans: "x", notes: {} }, { findings: [null, 5, "x", {}, { id: 1 }], scans: [null, {}, { id: "a" }], notes: [1, null] }]) {
      answer = bad;
      await start();
      expect(shell.refused).toEqual([]);
      expect(shell.one("ui-page-header").props.title).toBe("Security");
    }
  });

  it("does not take a kind that is a property of every object for a leak's reach", async () => {
    answer = { findings: ["constructor", "__proto__", "toString", "hasOwnProperty"].map((kind) => finding({ kind })), scans: [], notes: [], truncated: false };
    await start();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).not.toContain("function");
    expect(shell.text()).not.toContain("[object");
  });

  it("offers Open in Files only for a path inside the repository", async () => {
    const paths = ["src/a.rs", "../../etc/passwd", "a/../../b", "a\\..\\b", "/etc/passwd", "C:\\x", "file:x", "..", "a/.../b", "...a/b"];
    answer = { findings: paths.map((path, n) => finding({ id: n.toString(16).padStart(16, "0"), path })), scans: [], notes: [], truncated: false };
    await start();
    expect(hrefs().filter((h) => String(h).startsWith("file:"))).toEqual(["file:src/a.rs", "file:a/.../b", "file:...a/b"]);
  });

  it("draws ten thousand findings of one section", async () => {
    answer = { findings: Array.from({ length: 10_000 }, (_, n) => finding({ id: n.toString(16).padStart(16, "0"), path: `f${n}.rs` })), scans: [], notes: [], checksTruncated: true };
    await start();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toContain("Some findings past a check's limit were left out.");
  });

  it("keeps markup, bidi marks and control characters in a finding as text", async () => {
    answer = { findings: [finding({ what: "<img src=x onerror=alert(1)>\u202e\u0000\n", path: "a\u202e.rs" })], scans: [], notes: ["<script>x</script>"], truncated: false };
    await start();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toContain("<img src=x onerror=alert(1)>");
  });
});
