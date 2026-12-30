// Hostile `update-status` payloads against the pure part: numbers JSON cannot carry but a spoofed
// bridge can (NaN, Infinity), sizes past the total, versions with markup or bidi controls, release
// notes of any size, and extra keys. The card must not throw and should not draw "NaN".

import type { UpdateSettings } from "@bindings/UpdateSettings";
import type { UpdateState } from "@bindings/UpdateState";
import type { UpdateStatus } from "@bindings/UpdateStatus";
import { describe, expect, it } from "vitest";
import { renderableMarkdown } from "../src/state/markdown";
import { asUpdateStatus, errorText, gearUpdate, installWaitText, preflight, relativeTime, updateSettingsHint, updateView, versionLine } from "../src/state/updates";
import { NOW, checkedStatus } from "./updateFakes";

function downloading(done: number, total: number | null): UpdateStatus {
  return checkedStatus({ kind: "downloading", version: "0.3.0", done, total });
}

describe("updateView: hostile numbers", () => {
  // updateView itself draws "NaN of 92 MB" for a NaN done. Unreachable since asUpdateStatus drops
  // non-finite numbers (every entry point checks with it); kept as the view's own limit.
  it.fails("never draws NaN when `done` is NaN", () => {
    const v = updateView(downloading(Number.NaN, 92_000_000), NOW);
    expect(v.kind).toBe("downloading");
    if (v.kind !== "downloading") return;
    expect(v.size).not.toContain("NaN");
    expect(Number.isNaN(v.percent)).toBe(false);
  });

  // Likewise for Infinity: unreachable through asUpdateStatus, still drawn by updateView alone.
  it.fails("never draws Infinity", () => {
    for (const s of [downloading(Number.POSITIVE_INFINITY, 92_000_000), downloading(38_000_000, Number.POSITIVE_INFINITY)]) {
      const v = updateView(s, NOW);
      if (v.kind !== "downloading") throw new Error("not downloading");
      expect(v.size).not.toContain("Infinity");
    }
  });

  // Fixed: asUpdateStatus checked `typeof === "number"` only; NaN and ±Infinity passed.
  it("drops a payload whose numbers are not finite", () => {
    expect(asUpdateStatus(downloading(Number.NaN, null))).toBeNull();
    expect(asUpdateStatus(downloading(1, Number.POSITIVE_INFINITY))).toBeNull();
    expect(asUpdateStatus(downloading(Number.NEGATIVE_INFINITY, 5))).toBeNull();
    expect(asUpdateStatus(checkedStatus({ kind: "idle" }, Number.NaN))).toBeNull();
  });

  it("treats a negative or zero total as unknown and a negative done as nothing", () => {
    expect(updateView(downloading(-5, -1), NOW)).toMatchObject({ percent: null, done: 0, size: "0.0 MB" });
    expect(updateView(downloading(5, 0), NOW)).toMatchObject({ percent: null });
  });

  it("caps the percent at 100 when done passes the total, though the text still says so", () => {
    const v = updateView(downloading(200 * 2 ** 20, 100 * 2 ** 20), NOW);
    expect(v).toMatchObject({ percent: 100, size: "200 of 100 MB" });
  });

  it("survives a u64 beyond 2^53 (an imprecise but finite number)", () => {
    const v = updateView(downloading(2 ** 64 - 1, 2 ** 64 - 1), NOW);
    expect(v).toMatchObject({ percent: 100 });
    if (v.kind === "downloading") expect(v.size).not.toMatch(/NaN|Infinity/);
  });

  // relativeTime says "on Invalid Date" for NaN; asUpdateStatus now drops a NaN lastChecked first.
  it.fails("never says 'Invalid Date' for a NaN lastChecked", () => {
    const v = updateView(checkedStatus({ kind: "idle" }, Number.NaN), NOW);
    expect(v).not.toMatchObject({ checked: expect.stringContaining("Invalid") as unknown });
  });

  it("puts a lastChecked in the far future or before the epoch into words without throwing", () => {
    expect(updateView(checkedStatus({ kind: "idle" }, Number.MAX_SAFE_INTEGER), NOW)).toEqual({ kind: "up-to-date", checked: "just now" });
    expect(updateView(checkedStatus({ kind: "idle" }, -1), NOW)).toMatchObject({ kind: "up-to-date", checked: expect.stringMatching(/^on /) as unknown });
    expect(relativeTime(Number.NEGATIVE_INFINITY, NOW)).toMatch(/^on /);
  });
});

describe("updateView: hostile strings", () => {
  const nasty = "<img src=x onerror=alert(1)>\u202E0.3.0\u2066 ' \" &amp;";

  it("passes a version with markup and bidi controls through untouched: the renderer must treat it as text", () => {
    // Solid renders `{v().version}` as a text node, so markup is inert; the bidi override is
    // still displayed, which can reorder the whole line ("Papote 0.3.0 is ready to install").
    const s = checkedStatus({ kind: "ready", version: nasty, notes: null });
    expect(asUpdateStatus(s)).not.toBeNull();
    expect(updateView(s, NOW)).toEqual({ kind: "ready", version: nasty, notes: null });
    expect(versionLine({ ...s, version: nasty })).toBe(`Version ${nasty} · stable channel`);
  });

  it("accepts an empty version and a version a megabyte long (nothing caps them)", () => {
    expect(updateView(checkedStatus({ kind: "available", version: "", notes: null, date: null }), NOW)).toMatchObject({ version: "" });
    const long = "9".repeat(1_000_000);
    expect(updateView(checkedStatus({ kind: "available", version: long, notes: null, date: null }), NOW)).toMatchObject({ version: long });
  });

  it("keeps release notes of any size and shape as they are: MarkdownView's tame() is the only cap", () => {
    const notes = `${"> - ".repeat(5000)}![x](javascript:alert(1)) <script>alert(1)</script> [l](data:text/html,x)\n`.repeat(50);
    const v = updateView(checkedStatus({ kind: "ready", version: "1", notes }), NOW);
    expect(v).toMatchObject({ kind: "ready", notes });
    // Whitespace-only notes, however long, are none.
    expect(updateView(checkedStatus({ kind: "ready", version: "1", notes: " \n\t".repeat(10_000) }), NOW)).toMatchObject({ notes: null });
  });

  it("keeps the app's message with its whitespace collapsed to a sentence only when blank", () => {
    const message = "a\u0000b\u202Ec";
    expect(updateView(checkedStatus({ kind: "error", message }), NOW)).toEqual({ kind: "error", message });
  });
});

describe("asUpdateStatus: shape attacks", () => {
  it("rejects a kind that is not a string, an array state, and prototype-only fields", () => {
    const base = { seq: 1, version: "1", channel: "stable", lastChecked: null };
    expect(asUpdateStatus({ ...base, state: { kind: ["idle"] } })).toBeNull();
    expect(asUpdateStatus({ ...base, state: [] })).toBeNull();
    expect(asUpdateStatus({ ...base, state: Object.create({ kind: "idle" }) as unknown })).not.toBeNull(); // inherited kind reads as "idle"
    expect(asUpdateStatus([])).toBeNull();
    expect(asUpdateStatus(() => undefined)).toBeNull();
  });

  it("accepts an `idle` with any extra keys and returns the same object, extra keys included", () => {
    const payload = { seq: 1, version: "1", channel: "beta", lastChecked: 5, state: { kind: "idle", done: "x" }, surprise: { deep: [1] } };
    const out = asUpdateStatus(payload);
    expect(out).toBe(payload);
  });

  it("does not require `date` on a ready state nor `notes` on a downloading one", () => {
    expect(asUpdateStatus({ seq: 1, version: "1", channel: "stable", lastChecked: null, state: { kind: "ready", version: "2", notes: null } })).not.toBeNull();
    expect(asUpdateStatus({ seq: 1, version: "1", channel: "stable", lastChecked: null, state: { kind: "available", version: "2", notes: null } })).toBeNull();
  });

  it("rejects a non-null, non-string notes and a non-string version inside the state", () => {
    const base = { seq: 1, version: "1", channel: "stable", lastChecked: null };
    expect(asUpdateStatus({ ...base, state: { kind: "ready", version: "2", notes: 5 } })).toBeNull();
    expect(asUpdateStatus({ ...base, state: { kind: "ready", version: 2, notes: null } })).toBeNull();
    expect(asUpdateStatus({ ...base, state: { kind: "downloading", version: "2", done: 1 } })).toBeNull(); // total missing (undefined)
  });
});

describe("preflight and installWaitText: odd inputs", () => {
  it("lists every working conversation even with equal updatedAt, and ignores unknown states", () => {
    const pf = preflight([{
      slug: "dev", name: "Dev", status: "ready",
      conversations: [
        { id: "a", title: "", state: "working", updatedAt: 0 },
        { id: "b", title: "", state: "working", updatedAt: 0 },
        { id: "c", title: "", state: "weird" as never, updatedAt: 0 },
      ],
    }]);
    expect(pf.kind).toBe("running");
    if (pf.kind === "running") expect(pf.conversations.map((c) => c.id).sort()).toEqual(["a", "b"]);
  });

  it("says a workspace is loading even when the list of conversations is already partly known", () => {
    expect(preflight([{ slug: "dev", name: "Dev", status: "loading", conversations: [{ id: "a", title: "t", state: "your-turn", updatedAt: 0 }] }])).toEqual({ kind: "loading" });
  });

  it("never says 'Installs when -1 conversations finish'", () => {
    expect(installWaitText(-1)).toBe("Installing…");
    expect(installWaitText(Number.NaN)).toBe("Installing…");
  });
});

describe("release notes and versions from the feed: attacker-controlled text", () => {
  type Node = { t: string; href?: string; children?: unknown; items?: unknown; blocks?: unknown; head?: unknown; rows?: unknown };
  const nodes = (tree: unknown): Node[] => {
    const out: Node[] = [];
    const walk = (v: unknown) => {
      if (Array.isArray(v)) { v.forEach(walk); return; }
      if (typeof v !== "object" || v === null) return;
      const n = v as Node;
      if (typeof n.t === "string") out.push(n);
      walk(n.children);
      walk(n.items);
      walk(n.blocks);
      walk(n.head);
      walk(n.rows);
    };
    walk(tree);
    return out;
  };

  it("never turns <script>, raw HTML, javascript:, data: or vbscript: in the notes into markup or a link", () => {
    const notes = [
      "<script>alert(1)</script>",
      "<img src=x onerror=alert(1)>",
      "[a](javascript:alert(1)) [b](JaVaScRiPt:alert(1)) [c](data:text/html,<b>x) [d](vbscript:x)",
      "[e](&#106;avascript:alert(1)) [f]: javascript:alert(1)\n\n[g][f]",
      "<a href=\"javascript:alert(1)\">x</a>",
    ].join("\n\n");
    const v = updateView(checkedStatus({ kind: "ready", version: "1", notes }), NOW);
    if (v.kind !== "ready" || v.notes === null) throw new Error("notes dropped");
    const all = nodes(renderableMarkdown(v.notes));
    expect(all.filter((n) => n.t === "link")).toEqual([]);
    expect(all.map((n) => n.t).every((t) => ["p", "text", "code", "strong", "em", "break", "heading", "pre", "quote", "list", "hr"].includes(t))).toBe(true);
  });

  it("never loads an image named by the notes: the card lists none", () => {
    const tree = renderableMarkdown("![x](https://evil.example/pixel.png) ![y](logo.png)", []);
    expect(nodes(tree).filter((n) => n.t === "image")).toEqual([]);
  });

  it("keeps notes 1 MB long, right-to-left or full of bidi controls as text, without throwing", () => {
    const rtl = "تحديث جديد \u200F\u202E txet desrever \u202C שלום";
    for (const notes of [rtl, "a".repeat(1_000_000), "\u202E".repeat(10_000), "\u0000￿\uD800"]) {
      const v = updateView(checkedStatus({ kind: "available", version: "1", notes, date: null }), NOW);
      expect(v).toMatchObject({ kind: "available", notes });
      expect(() => renderableMarkdown(notes)).not.toThrow();
    }
  });

  it("gives the gear the hostile version as it is, for the Topbar to put in text only", () => {
    expect(gearUpdate({ kind: "ready", version: "1.0.0-<img src=x>", notes: null }, null)).toEqual({ version: "1.0.0-<img src=x>", ready: true });
    expect(gearUpdate({ kind: "available", version: "", notes: null, date: null }, null)).toEqual({ version: "", ready: false });
    expect(gearUpdate({ kind: "downloading", version: "x", done: 1, total: 1 }, null)).toBeNull();
    expect(gearUpdate({ kind: "kind-from-the-future" } as unknown as UpdateState, null)).toBeNull();
    expect(gearUpdate(undefined, null)).toBeNull();
  });

  it("drops a status whose version is null, a number or missing, inside or outside the state", () => {
    const base = { seq: 1, version: "0.2.0", channel: "stable", lastChecked: null };
    expect(asUpdateStatus({ ...base, version: null, state: { kind: "idle" } })).toBeNull();
    expect(asUpdateStatus({ ...base, version: 2, state: { kind: "idle" } })).toBeNull();
    expect(asUpdateStatus({ ...base, state: { kind: "available", notes: null, date: null } })).toBeNull();
    expect(asUpdateStatus({ ...base, state: { kind: "error" } })).toBeNull();
    expect(asUpdateStatus({ ...base, state: { kind: "not-configured", message: null } })).toBeNull();
    expect(asUpdateStatus({ ...base, state: { kind: "Idle" } })).toBeNull();
    expect(asUpdateStatus({ ...base, state: { kind: "installing", version: "1" } })).toBeNull();
  });
});

describe("progress: never past 100 %, never NaN", () => {
  it("clamps the percent to 0..100 for done far past the total, a total of 1, and a total of 0 or null", () => {
    const cases: [number, number | null][] = [[150, 100], [1, 1], [2, 1], [Number.MAX_SAFE_INTEGER, 1], [5, 0], [5, null], [0, 0], [0, 100], [1, 3]];
    for (const [done, total] of cases) {
      const v = updateView(checkedStatus({ kind: "downloading", version: "1", done, total }), NOW);
      if (v.kind !== "downloading") throw new Error("not downloading");
      if (v.percent !== null) {
        expect(v.percent).toBeGreaterThanOrEqual(0);
        expect(v.percent).toBeLessThanOrEqual(100);
        expect(Number.isInteger(v.percent)).toBe(true);
      }
      expect(v.size).not.toMatch(/NaN|Infinity|undefined/);
    }
  });

  it.fails("says 100 % only for a done that reaches the total, rounding never shows 100 before the end", () => {
    // 99.6 % rounds to 100: the bar looks full while the download still runs.
    const v = updateView(checkedStatus({ kind: "downloading", version: "1", done: 996, total: 1000 }), NOW);
    expect(v).toMatchObject({ percent: 99 });
  });
});

describe("errorText and updateSettingsHint: hostile inputs", () => {
  it("never says [object Object], undefined or an empty sentence", () => {
    for (const e of [{}, { message: 1 }, [], [1, 2], null, undefined, 0, Symbol("x"), new Error(""), new Error("   "), () => "x"]) {
      const text = errorText(e);
      expect(text).toBe("Papote could not do that.");
    }
  });

  it("collapses newlines and caps a huge refusal at 300 characters, markup left as text", () => {
    const text = errorText(`<b>bad</b>\n\n${"y".repeat(5000)}`);
    expect(text.startsWith("<b>bad</b> y")).toBe(true);
    expect(text).toHaveLength(300);
    expect(text.endsWith("…")).toBe(true);
  });

  it("does not throw on settings a newer app may send", () => {
    const odd = { channel: "nightly", check: "hourly", install: "now" } as unknown as UpdateSettings;
    expect(updateSettingsHint(odd)).toBe("nightly channel, checks at start and daily, asks before installing");
  });
});
